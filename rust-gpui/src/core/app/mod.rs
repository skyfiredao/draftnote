mod portio;

use crate::local::{Store, StoreError};
use crate::note::{self, Note, NoteMeta};
use crate::sync::{EngineError, SyncResult, Syncer};
use crate::syncclient::SyncClient;
use std::sync::Arc;

pub use portio::{ExportFormat, ExportView, ExportViewKind};

pub struct Config {
    pub root: std::path::PathBuf,
    pub base_url: String,
    pub owner: String,
    pub repo: String,
    pub username: String,
    pub token: String,
    pub use_api: bool,
    pub encryption_pin: String,
    pub on_note_changed: Option<Box<dyn Fn(&str) + Send + Sync>>,
}

pub struct App {
    syncer: Syncer,
    configured: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Revision {
    pub sha: String,
    pub author: String,
    pub date: String,
    pub subject: String,
}

fn note_path(id: &str) -> String {
    format!("notes/{id}.json")
}

impl App {
    pub(crate) fn mark_unsynced(&self, id: &str) {
        self.syncer.mark_unsynced(id);
    }

    pub fn new(cfg: Config) -> Result<App, EngineError> {
        let store = Store::open(&cfg.root)?;
        let client = SyncClient::new(
            &cfg.base_url,
            &cfg.owner,
            &cfg.repo,
            &cfg.username,
            &cfg.token,
            cfg.use_api,
        );
        let encryption_key = if cfg.encryption_pin.is_empty() {
            None
        } else {
            Some(crate::config::encryption_key(&cfg.encryption_pin))
        };
        let mut syncer = Syncer::new_with_key(store, client, encryption_key);
        syncer.on_note_changed = cfg.on_note_changed;
        let _ = syncer.load_failed();
        Ok(App {
            syncer,
            configured: !cfg.base_url.is_empty(),
        })
    }

    pub(crate) fn set_sync_error_callback(&mut self, callback: Arc<dyn Fn(String) + Send + Sync>) {
        self.syncer.on_sync_error = Some(callback);
    }

    pub fn set_encryption_pin(&self, pin: &str) {
        self.syncer.set_encryption_key(if pin.is_empty() {
            None
        } else {
            Some(crate::config::encryption_key(pin))
        });
    }

    pub(crate) fn store(&self) -> &Store {
        &self.syncer.store
    }

    pub fn list_notes(&self) -> Result<Vec<NoteMeta>, EngineError> {
        let mut metas = self.store().list_meta()?;
        self.apply_sync_failed(&mut metas);
        Ok(metas)
    }

    fn apply_sync_failed(&self, metas: &mut [NoteMeta]) {
        if !self.configured {
            return;
        }
        let failed = self.syncer.failed_ids();
        if failed.is_empty() {
            return;
        }
        for m in metas.iter_mut() {
            if failed.contains(&m.id) {
                m.sync_failed = true;
            }
        }
    }

    pub fn all_tags(&self) -> Result<Vec<String>, EngineError> {
        let metas = self.store().list_meta()?;
        Ok(note::all_meta_tags(&metas))
    }

    pub fn notes_by_tag(&self, tag: &str) -> Result<Vec<NoteMeta>, EngineError> {
        let metas = self.store().list_meta()?;
        let mut filtered: Vec<NoteMeta> = note::filter_meta(&metas, tag)
            .into_iter()
            .cloned()
            .collect();
        self.apply_sync_failed(&mut filtered);
        Ok(filtered)
    }

    pub fn search_notes(&self, query: &str) -> Result<Vec<NoteMeta>, EngineError> {
        let mut metas = self.store().search_meta(query)?;
        self.apply_sync_failed(&mut metas);
        Ok(metas)
    }

    pub fn load_note(&self, id: &str) -> Result<Note, EngineError> {
        Ok(self.store().load(id)?)
    }

    pub fn create_note(
        &self,
        title: &str,
        tags: Vec<String>,
        body: &str,
    ) -> Result<Note, EngineError> {
        let n = self.store().create(title, tags, body)?;
        self.syncer.mark_unsynced(&n.id);
        Ok(n)
    }

    pub fn update_note(
        &self,
        id: &str,
        title: &str,
        tags: Vec<String>,
        body: &str,
    ) -> Result<Note, EngineError> {
        let n = self.store().update(id, Some(title), Some(tags), body)?;
        self.syncer.mark_unsynced(id);
        Ok(n)
    }

    pub fn delete_note(&self, id: &str) -> Result<(), EngineError> {
        self.store().mark_deleted(id)?;
        self.syncer.mark_unsynced(id);
        Ok(())
    }

    pub fn duplicate_note(&self, id: &str) -> Result<Note, EngineError> {
        Ok(self.store().duplicate(id)?)
    }

    pub fn set_pinned(&self, id: &str, pinned: bool) -> Result<(), EngineError> {
        Ok(self.store().set_pinned(id, pinned)?)
    }

    pub fn set_note_file_type(&self, id: &str, ft: &str) -> Result<(), EngineError> {
        match ft {
            "" | "md" | "sh" | "json" => {}
            _ => return Ok(()),
        }
        self.store().set_file_type(id, ft)?;
        self.syncer.mark_unsynced(id);
        Ok(())
    }

    pub fn set_trashed(&self, id: &str, trashed: bool) -> Result<(), EngineError> {
        Ok(self.store().set_trashed(id, trashed)?)
    }

    pub fn purge_expired_trash(&self) -> Result<Vec<String>, EngineError> {
        Ok(self.store().purge_expired_trash()?)
    }

    pub async fn push_note(&self, id: &str) -> Result<SyncResult, EngineError> {
        self.syncer.push(id).await
    }

    pub async fn push_delete(&self, id: &str) -> Result<(), EngineError> {
        self.syncer.push_delete(id).await
    }

    pub async fn pull(&self) -> Result<Vec<String>, EngineError> {
        self.syncer.pull().await
    }

    pub async fn validate(&self) -> Result<usize, EngineError> {
        self.syncer.validate().await?;
        let metas = self.store().list_meta()?;
        Ok(metas.len())
    }

    pub async fn recover_remote_pin(&self, pin: &str) -> Result<bool, EngineError> {
        self.syncer
            .recover_remote_pin(pin)
            .await
            .map_err(Into::into)
    }

    pub async fn rewrite_all(&self, encryption_pin: &str) -> Result<usize, EngineError> {
        let key = if encryption_pin.is_empty() {
            None
        } else {
            Some(crate::config::encryption_key(encryption_pin))
        };
        self.syncer.change_encryption_and_rewrite(key).await
    }

    pub async fn get_server_remote(&self) -> Result<String, EngineError> {
        Ok(self.syncer.client.get_remote().await?)
    }

    pub async fn reclone_server(&self, new_url: &str) -> Result<(), EngineError> {
        Ok(self.syncer.client.post_reclone(new_url).await?)
    }

    pub async fn revision_list(
        &self,
        id: &str,
        page: i64,
        per_page: i64,
    ) -> Result<Vec<Revision>, EngineError> {
        let page = if page <= 0 { 1 } else { page };
        let per_page = if per_page <= 0 { 30 } else { per_page };
        let commits = self
            .syncer
            .client
            .file_history(&note_path(id), page, per_page)
            .await?;
        Ok(commits
            .into_iter()
            .map(|c| Revision {
                sha: c.sha,
                author: c.author_name,
                date: c.date,
                subject: c.subject,
            })
            .collect())
    }

    pub async fn revision_diff(&self, id: &str, sha: &str) -> Result<String, EngineError> {
        Ok(self.syncer.client.commit_patch(sha, &note_path(id)).await?)
    }

    pub async fn revision_body(&self, id: &str, sha: &str) -> Result<String, EngineError> {
        let (content, _) = self.syncer.client.get_at_ref(&note_path(id), sha).await?;
        if content.is_empty() {
            return Ok(String::new());
        }
        match note::decode_remote(content.as_bytes(), self.syncer.encryption_key().as_ref()) {
            Ok(n) => Ok(n.body),
            Err(error) => Ok(format!(
                "[Raw revision: cannot decode/decrypt body: {error}]\n{content}"
            )),
        }
    }

    pub async fn restore_revision(&self, id: &str, sha: &str) -> Result<(), EngineError> {
        let (content, _) = self.syncer.client.get_at_ref(&note_path(id), sha).await?;
        let n = note::decode_remote(content.as_bytes(), self.syncer.encryption_key().as_ref())
            .map_err(|e| {
                StoreError::Json(serde_json::Error::io(std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    e,
                )))
            })?;
        self.store()
            .update(id, Some(&n.title), Some(n.tags), &n.body)?;
        self.syncer.mark_unsynced(id);
        self.syncer.push(id).await.map(|_| ())
    }
}
