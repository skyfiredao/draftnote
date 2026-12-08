use crate::conflict;
use crate::local::{Store, StoreError, validate_id};
use crate::note;
use crate::syncclient::{SyncClient, SyncError};
use sha1::{Digest, Sha1};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, RwLock};

const NOTES_DIR: &str = "notes";
const HEAD_KEY: &str = "__head__";

#[derive(Debug)]
pub enum EngineError {
    Store(StoreError),
    Client(SyncError),
}

impl std::fmt::Display for EngineError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            EngineError::Store(e) => write!(f, "{e}"),
            EngineError::Client(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for EngineError {}

impl From<StoreError> for EngineError {
    fn from(e: StoreError) -> Self {
        EngineError::Store(e)
    }
}

impl From<SyncError> for EngineError {
    fn from(e: SyncError) -> Self {
        EngineError::Client(e)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct SyncResult {
    #[serde(rename = "ID")]
    pub id: String,
    #[serde(rename = "Conflicted")]
    pub conflicted: bool,
}

impl SyncResult {
    fn plain(id: &str) -> SyncResult {
        SyncResult {
            id: id.to_string(),
            conflicted: false,
        }
    }
}

type Callback = Box<dyn Fn(&str) + Send + Sync>;

pub struct Syncer {
    pub store: Store,
    pub client: SyncClient,
    encryption_key: RwLock<Option<[u8; 32]>>,
    pub on_note_changed: Option<Callback>,
    op_mu: tokio::sync::Mutex<()>,
    failed: Mutex<HashSet<String>>,
    pub(crate) on_sync_error: Option<Arc<dyn Fn(String) + Send + Sync>>,
    reported_decrypt_errors: Mutex<HashSet<String>>,
}

fn note_path(id: &str) -> String {
    format!("{NOTES_DIR}/{id}.json")
}

fn git_blob_sha(content: &[u8]) -> String {
    let mut h = Sha1::new();
    h.update(format!("blob {}\0", content.len()).as_bytes());
    h.update(content);
    hex::encode(h.finalize())
}

fn trim_json(name: &str) -> String {
    name.strip_suffix(".json").unwrap_or(name).to_string()
}

fn id_from_path(p: &str) -> String {
    let prefix = format!("{NOTES_DIR}/");
    let name = match p.strip_prefix(&prefix) {
        Some(n) => n,
        None => return String::new(),
    };
    let id = match name.strip_suffix(".json") {
        Some(i) => i,
        None => return String::new(),
    };
    if validate_id(id).is_err() {
        return String::new();
    }
    id.to_string()
}

fn is_not_found(e: &StoreError) -> bool {
    matches!(e, StoreError::Io(io) if io.kind() == std::io::ErrorKind::NotFound)
}

impl Syncer {
    pub fn new(store: Store, client: SyncClient) -> Syncer {
        Self::new_with_key(store, client, None)
    }

    pub fn new_with_key(
        store: Store,
        client: SyncClient,
        encryption_key: Option<[u8; 32]>,
    ) -> Syncer {
        Syncer {
            store,
            client,
            encryption_key: RwLock::new(encryption_key),
            on_note_changed: None,
            op_mu: tokio::sync::Mutex::new(()),
            failed: Mutex::new(HashSet::new()),
            on_sync_error: None,
            reported_decrypt_errors: Mutex::new(HashSet::new()),
        }
    }

    pub(crate) fn encryption_key(&self) -> Option<[u8; 32]> {
        self.encryption_key.read().unwrap().clone()
    }

    pub(crate) fn set_encryption_key(&self, key: Option<[u8; 32]>) {
        *self.encryption_key.write().unwrap() = key;
    }

    fn notify(&self, id: &str) {
        if let Some(cb) = &self.on_note_changed {
            cb(id);
        }
    }

    fn mark_failed(&self, id: &str) {
        self.failed.lock().unwrap().insert(id.to_string());
        let _ = self.store.set_failed(id);
    }

    pub(crate) fn report_sync_error(&self, error: &str) {
        if let Some(callback) = &self.on_sync_error {
            callback(error.to_string());
        }
    }

    fn report_decrypt_error(&self, id: &str, error: &str) {
        if !self
            .reported_decrypt_errors
            .lock()
            .unwrap()
            .insert(id.to_string())
        {
            return;
        }
        self.report_sync_error(error);
    }

    fn clear_decrypt_error(&self, id: &str) {
        self.reported_decrypt_errors.lock().unwrap().remove(id);
    }

    pub fn mark_unsynced(&self, id: &str) {
        self.mark_failed(id);
    }

    fn clear_failed(&self, id: &str) {
        self.failed.lock().unwrap().remove(id);
        let _ = self.store.clear_failed(id);
    }

    pub fn load_failed(&self) -> Result<(), EngineError> {
        let ids = self.store.load_failed()?;
        let mut set = self.failed.lock().unwrap();
        for id in ids {
            set.insert(id);
        }
        Ok(())
    }

    pub(crate) fn failed_ids(&self) -> HashSet<String> {
        self.failed.lock().unwrap().clone()
    }

    fn is_failed(&self, id: &str) -> bool {
        self.failed.lock().unwrap().contains(id)
    }

    async fn ensure(&self) -> Result<(), SyncError> {
        self.client.ensure_branch().await
    }

    fn local_blob_sha(&self, id: &str) -> Result<(Vec<u8>, String, bool), EngineError> {
        match self.store.load(id) {
            Ok(n) => {
                let enc = note::encode_remote(&n, self.encryption_key().as_ref()).map_err(|e| {
                    EngineError::Store(StoreError::Json(serde_json::Error::io(
                        std::io::Error::new(std::io::ErrorKind::InvalidData, e),
                    )))
                })?;
                let sha = git_blob_sha(&enc);
                Ok((enc, sha, true))
            }
            Err(e) if is_not_found(&e) => Ok((Vec::new(), String::new(), false)),
            Err(e) => Err(e.into()),
        }
    }

    pub async fn push(&self, id: &str) -> Result<SyncResult, EngineError> {
        let _g = self.op_mu.lock().await;
        if let Err(e) = self.ensure().await {
            self.mark_failed(id);
            return Err(e.into());
        }
        self.reconcile(id, "").await
    }

    pub async fn push_delete(&self, id: &str) -> Result<(), EngineError> {
        let _g = self.op_mu.lock().await;
        self.ensure().await?;
        self.reconcile(id, "").await.map(|_| ())
    }

    pub async fn pull(&self) -> Result<Vec<String>, EngineError> {
        let res = self.sync_all().await?;
        Ok(res.into_iter().map(|r| r.id).collect())
    }

    pub async fn validate(&self) -> Result<(), EngineError> {
        self.sync_all().await?;
        if !self.failed_ids().is_empty() {
            return Err(EngineError::Store(StoreError::Io(std::io::Error::other(
                "full sync has failed notes",
            ))));
        }
        Ok(())
    }

    pub(crate) async fn recover_remote_pin(&self, candidate: &str) -> Result<bool, EngineError> {
        if candidate.is_empty() {
            return Ok(false);
        }
        let candidate_key = crate::config::encryption_key(candidate);
        for entry in self.client.list(NOTES_DIR).await? {
            let id = id_from_path(&entry.path);
            if id.is_empty() {
                continue;
            }
            let (content, _) = self.client.get(&note_path(&id)).await?;
            let value: serde_json::Value = match serde_json::from_str(&content) {
                Ok(value) => value,
                Err(_) => continue,
            };
            if value.get("body_encryption_version").is_some() {
                return Ok(note::decode_remote(content.as_bytes(), Some(&candidate_key)).is_ok());
            }
        }
        Ok(true)
    }

    pub async fn sync_all(&self) -> Result<Vec<SyncResult>, EngineError> {
        let _g = self.op_mu.lock().await;
        self.ensure().await?;
        let remote_head = self.client.head("").await?;
        let local_head = self.store.sha(HEAD_KEY)?.unwrap_or_default();

        let mut remote_hint: HashMap<String, String> = HashMap::new();
        let mut use_bootstrap = false;
        if local_head.is_empty() {
            use_bootstrap = true;
        } else if !remote_head.is_empty() && local_head != remote_head {
            match self.client.compare(&local_head, &remote_head).await {
                Err(_) => use_bootstrap = true,
                Ok(changes) => {
                    for c in changes {
                        let id = id_from_path(&c.path);
                        if id.is_empty() {
                            continue;
                        }
                        remote_hint.insert(id, c.status);
                    }
                }
            }
        }

        if use_bootstrap {
            let entries = self.client.list(NOTES_DIR).await?;
            for e in entries {
                if e.kind != "file" {
                    continue;
                }
                let id = trim_json(&e.name);
                if validate_id(&id).is_err() {
                    continue;
                }
                remote_hint.insert(id, "modified".to_string());
            }
            let metas = self.store.list_meta()?;
            for m in metas {
                self.mark_failed(&m.id);
            }
        }

        let mut ids: HashSet<String> = HashSet::new();
        for id in remote_hint.keys() {
            ids.insert(id.clone());
        }
        for id in self.failed_ids() {
            ids.insert(id);
        }

        let mut results = Vec::new();
        let mut any_failed = false;
        for id in ids {
            let hint = remote_hint.get(&id).cloned().unwrap_or_default();
            match self.reconcile(&id, &hint).await {
                Err(_) => any_failed = true,
                Ok(r) => results.push(r),
            }
        }

        if !any_failed && self.failed_ids().is_empty() && !remote_head.is_empty() {
            self.store.set_sha(HEAD_KEY, &remote_head)?;
        }
        Ok(results)
    }

    pub async fn rewrite_all(&self) -> Result<usize, EngineError> {
        let _guard = self.op_mu.lock().await;
        self.rewrite_all_locked().await
    }

    pub async fn change_encryption_and_rewrite(
        &self,
        encryption_key: Option<[u8; 32]>,
    ) -> Result<usize, EngineError> {
        let _guard = self.op_mu.lock().await;
        *self.encryption_key.write().unwrap() = encryption_key;
        self.rewrite_all_with_key(encryption_key.as_ref()).await
    }

    async fn rewrite_all_locked(&self) -> Result<usize, EngineError> {
        self.rewrite_all_with_key(self.encryption_key().as_ref())
            .await
    }

    async fn rewrite_all_with_key(
        &self,
        encryption_key: Option<&[u8; 32]>,
    ) -> Result<usize, EngineError> {
        self.ensure().await?;
        let notes = self.store.list()?;
        let total = notes.len();
        let remote_entries = self.client.list(NOTES_DIR).await?;
        let mut remote_shas = HashMap::new();
        for entry in remote_entries
            .into_iter()
            .filter(|entry| entry.kind == "file")
        {
            let id = trim_json(&entry.name);
            if validate_id(&id).is_ok() {
                remote_shas.insert(id.clone(), entry.sha);
            }
        }
        for n in notes {
            let encoded = note::encode_remote(&n, encryption_key).map_err(|e| {
                EngineError::Store(StoreError::Json(serde_json::Error::io(
                    std::io::Error::new(std::io::ErrorKind::InvalidData, e),
                )))
            })?;
            let remote_sha = match remote_shas.get(&n.id) {
                Some(sha) => sha.clone(),
                None => String::new(),
            };
            let mut sha = remote_sha;
            let mut put_result = self
                .client
                .put(
                    &note_path(&n.id),
                    &to_str(&encoded),
                    &sha,
                    &format!("rewrite {}", n.id),
                )
                .await;
            if matches!(&put_result, Err(SyncError::Conflict)) {
                let (_, fresh_sha) = self.client.get(&note_path(&n.id)).await?;
                sha = fresh_sha;
                put_result = self
                    .client
                    .put(
                        &note_path(&n.id),
                        &to_str(&encoded),
                        &sha,
                        &format!("rewrite {}", n.id),
                    )
                    .await;
            }
            let sha = put_result?;
            self.store.set_sha(&n.id, &sha)?;
            self.clear_failed(&n.id);
        }
        self.store.del_sha(HEAD_KEY)?;
        let head = self.client.head("").await?;
        if !head.is_empty() {
            self.store.set_sha(HEAD_KEY, &head)?;
        }
        Ok(total)
    }

    async fn reconcile(&self, id: &str, remote_hint: &str) -> Result<SyncResult, EngineError> {
        validate_id(id)?;
        let base_sha = self.store.sha(id)?.unwrap_or_default();
        let dirty = self.is_failed(id);
        let (encoded, local_sha, local_exists) = self.local_blob_sha(id)?;

        if !local_exists {
            return self
                .reconcile_local_missing(id, &base_sha, dirty, remote_hint)
                .await;
        }
        self.reconcile_local_present(id, &base_sha, dirty, remote_hint, &encoded, &local_sha)
            .await
    }

    async fn reconcile_local_missing(
        &self,
        id: &str,
        base_sha: &str,
        dirty: bool,
        remote_hint: &str,
    ) -> Result<SyncResult, EngineError> {
        if dirty {
            if base_sha.is_empty() || remote_hint == "removed" {
                self.clear_failed(id);
                let _ = self.store.del_sha(id);
                return Ok(SyncResult::plain(id));
            }
            if remote_hint == "added" || remote_hint == "modified" {
                return self.pull_down(id).await;
            }
            match self
                .client
                .delete(&note_path(id), base_sha, &format!("delete {id}"))
                .await
            {
                Ok(()) => {
                    self.clear_failed(id);
                    let _ = self.store.del_sha(id);
                    Ok(SyncResult::plain(id))
                }
                Err(SyncError::Conflict) => self.pull_down(id).await,
                Err(e) => {
                    self.mark_failed(id);
                    self.report_sync_error(&e.to_string());
                    Err(e.into())
                }
            }
        } else if remote_hint == "added" || remote_hint == "modified" {
            self.pull_down(id).await
        } else if remote_hint == "removed" {
            let _ = self.store.del_sha(id);
            Ok(SyncResult::plain(id))
        } else {
            Ok(SyncResult::plain(id))
        }
    }

    async fn reconcile_local_present(
        &self,
        id: &str,
        base_sha: &str,
        dirty: bool,
        remote_hint: &str,
        encoded: &[u8],
        local_sha: &str,
    ) -> Result<SyncResult, EngineError> {
        let effective_dirty = dirty || base_sha.is_empty() || local_sha != base_sha;

        if remote_hint == "removed" {
            if !effective_dirty {
                self.store.delete(id)?;
                self.notify(id);
                return Ok(SyncResult::plain(id));
            }
            let new_sha = match self
                .client
                .put(
                    &note_path(id),
                    &to_str(encoded),
                    "",
                    &format!("recreate {id}"),
                )
                .await
            {
                Ok(s) => s,
                Err(e) => {
                    self.mark_failed(id);
                    self.report_sync_error(&e.to_string());
                    return Err(e.into());
                }
            };
            self.store.set_sha(id, &new_sha)?;
            self.clear_failed(id);
            return Ok(SyncResult {
                id: id.to_string(),
                conflicted: conflict::has_markers(&self.load_body(id)),
            });
        }

        if remote_hint == "added" || remote_hint == "modified" {
            return self
                .merge_with_remote(id, base_sha, effective_dirty, encoded, local_sha)
                .await;
        }

        if !effective_dirty {
            if dirty {
                self.clear_failed(id);
            }
            return Ok(SyncResult::plain(id));
        }
        if conflict::has_markers(&self.load_body(id)) {
            return Ok(SyncResult {
                id: id.to_string(),
                conflicted: true,
            });
        }
        match self
            .client
            .put(
                &note_path(id),
                &to_str(encoded),
                base_sha,
                &format!("update {id}"),
            )
            .await
        {
            Ok(new_sha) => {
                self.store.set_sha(id, &new_sha)?;
                self.clear_failed(id);
                Ok(SyncResult::plain(id))
            }
            Err(SyncError::Conflict) => {
                self.merge_with_remote(id, base_sha, effective_dirty, encoded, local_sha)
                    .await
            }
            Err(e) => {
                self.mark_failed(id);
                Err(e.into())
            }
        }
    }

    async fn merge_with_remote(
        &self,
        id: &str,
        base_sha: &str,
        dirty: bool,
        encoded: &[u8],
        local_sha: &str,
    ) -> Result<SyncResult, EngineError> {
        let (remote_content, remote_sha) = match self.client.get(&note_path(id)).await {
            Ok(v) => v,
            Err(e) => {
                self.mark_failed(id);
                self.report_sync_error(&e.to_string());
                return Err(e.into());
            }
        };
        if remote_content.is_empty() && remote_sha.is_empty() {
            if !dirty {
                return Ok(SyncResult::plain(id));
            }
            let new_sha = match self
                .client
                .put(
                    &note_path(id),
                    &to_str(encoded),
                    "",
                    &format!("recreate {id}"),
                )
                .await
            {
                Ok(s) => s,
                Err(e) => {
                    self.mark_failed(id);
                    self.report_sync_error(&e.to_string());
                    return Err(e.into());
                }
            };
            self.store.set_sha(id, &new_sha)?;
            self.clear_failed(id);
            return Ok(SyncResult::plain(id));
        }
        let remote_blob = remote_sha;
        if remote_blob == local_sha {
            self.store.set_sha(id, &remote_blob)?;
            self.clear_failed(id);
            return Ok(SyncResult::plain(id));
        }
        if !base_sha.is_empty() && remote_blob == base_sha {
            if !dirty {
                return Ok(SyncResult::plain(id));
            }
            match self
                .client
                .put(
                    &note_path(id),
                    &to_str(encoded),
                    base_sha,
                    &format!("update {id}"),
                )
                .await
            {
                Ok(new_sha) => {
                    self.store.set_sha(id, &new_sha)?;
                    self.clear_failed(id);
                    return Ok(SyncResult::plain(id));
                }
                Err(SyncError::Conflict) => {}
                Err(e) => {
                    self.mark_failed(id);
                    self.report_sync_error(&e.to_string());
                    return Err(e.into());
                }
            }
        }
        if !dirty && (base_sha.is_empty() || local_sha == base_sha) {
            let n = match note::decode_remote(
                remote_content.as_bytes(),
                self.encryption_key().as_ref(),
            ) {
                Ok(n) => n,
                Err(e) => {
                    self.mark_failed(id);
                    self.report_decrypt_error(id, &e);
                    return Err(EngineError::Store(StoreError::Json(serde_json::Error::io(
                        std::io::Error::new(std::io::ErrorKind::InvalidData, e),
                    ))));
                }
            };
            if let Err(e) = self.store.put(&n) {
                self.mark_failed(id);
                return Err(e.into());
            }
            self.store.set_sha(id, &remote_blob)?;
            self.notify(id);
            return Ok(SyncResult::plain(id));
        }
        let local_note = match self.store.load(id) {
            Ok(n) => n,
            Err(e) => {
                self.mark_failed(id);
                self.report_sync_error(&e.to_string());
                return Err(e.into());
            }
        };
        let remote_body =
            match note::decode_remote(remote_content.as_bytes(), self.encryption_key().as_ref()) {
                Ok(n) => n.body,
                Err(e) => {
                    self.mark_failed(id);
                    self.report_decrypt_error(id, &e);
                    return Err(EngineError::Store(StoreError::Json(serde_json::Error::io(
                        std::io::Error::new(std::io::ErrorKind::InvalidData, e),
                    ))));
                }
            };
        let merged = conflict::merge(&local_note.body, &remote_body);
        if let Err(e) = self.store.update(id, None, None, &merged) {
            self.mark_failed(id);
            return Err(e.into());
        }
        self.store.set_sha(id, &remote_blob)?;
        self.notify(id);
        let merged_note = match self.store.load(id) {
            Ok(n) => n,
            Err(e) => {
                self.mark_failed(id);
                return Err(e.into());
            }
        };
        let merged_encoded = match note::encode_remote(&merged_note, self.encryption_key().as_ref())
        {
            Ok(b) => b,
            Err(e) => {
                self.mark_failed(id);
                self.report_sync_error(&e);
                return Err(EngineError::Store(StoreError::Json(serde_json::Error::io(
                    std::io::Error::new(std::io::ErrorKind::InvalidData, e),
                ))));
            }
        };
        match self
            .client
            .put(
                &note_path(id),
                &to_str(&merged_encoded),
                &remote_blob,
                &format!("conflict {id}"),
            )
            .await
        {
            Ok(new_sha) => {
                self.store.set_sha(id, &new_sha)?;
                if conflict::has_markers(&merged) {
                    return Ok(SyncResult {
                        id: id.to_string(),
                        conflicted: true,
                    });
                }
                self.clear_failed(id);
                self.clear_decrypt_error(id);
                Ok(SyncResult::plain(id))
            }
            Err(_) => {
                self.mark_failed(id);
                Ok(SyncResult {
                    id: id.to_string(),
                    conflicted: conflict::has_markers(&merged),
                })
            }
        }
    }

    async fn pull_down(&self, id: &str) -> Result<SyncResult, EngineError> {
        let (content, sha) = match self.client.get(&note_path(id)).await {
            Ok(v) => v,
            Err(e) => {
                self.mark_failed(id);
                return Err(e.into());
            }
        };
        if content.is_empty() && sha.is_empty() {
            self.clear_failed(id);
            let _ = self.store.del_sha(id);
            return Ok(SyncResult::plain(id));
        }
        let n = match note::decode_remote(content.as_bytes(), self.encryption_key().as_ref()) {
            Ok(n) => n,
            Err(e) => {
                self.mark_failed(id);
                self.report_decrypt_error(id, &e);
                return Err(EngineError::Store(StoreError::Json(serde_json::Error::io(
                    std::io::Error::new(std::io::ErrorKind::InvalidData, e),
                ))));
            }
        };
        if let Err(e) = self.store.put(&n) {
            self.mark_failed(id);
            return Err(e.into());
        }
        self.store.set_sha(id, &sha)?;
        self.clear_failed(id);
        self.clear_decrypt_error(id);
        self.notify(id);
        Ok(SyncResult::plain(id))
    }

    fn load_body(&self, id: &str) -> String {
        match self.store.load(id) {
            Ok(n) => n.body,
            Err(_) => String::new(),
        }
    }
}

fn to_str(b: &[u8]) -> String {
    String::from_utf8_lossy(b).to_string()
}
