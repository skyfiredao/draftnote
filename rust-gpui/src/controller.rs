use std::collections::{HashMap, VecDeque};
use std::future::Future;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Weak};

use crate::{
    app::Revision,
    config::{self, PublicConfig},
    note::{Note, NoteMeta},
    paths::DataRoot,
    sync::SyncResult,
};

mod port;
pub use port::MismatchInfo;

#[derive(Clone, Debug)]
pub struct BackendEvent {
    pub name: String,
    pub data: serde_json::Value,
}

struct Context {
    state: port::AppState,
    root: Arc<DataRoot>,
    runtime: tokio::runtime::Handle,
    events: Mutex<VecDeque<BackendEvent>>,
    events_invalidated: AtomicBool,
    tasks: Mutex<Vec<tokio::task::AbortHandle>>,
    closed: AtomicBool,
    revision: AtomicU64,
    saved: Mutex<HashMap<String, u64>>,
}

#[derive(Clone)]
pub struct Backend(Arc<Context>);

pub(super) struct WeakBackend(Weak<Context>);

impl WeakBackend {
    fn emit<T: serde::Serialize>(&self, name: &str, data: T) -> Result<(), String> {
        match self.0.upgrade() {
            Some(context) => Backend(context).emit(name, data),
            None => Ok(()),
        }
    }
}

#[derive(Clone, Default)]
pub struct Configure {
    pub repo_url: String,
    pub server_url: String,
    pub username: String,
    pub token: String,
    pub use_api: bool,
    pub sync_interval_seconds: i64,
    pub keep_token: bool,
    pub encryption_pin: String,
}

impl Backend {
    pub fn startup_notes(&self) -> Result<Vec<NoteMeta>, String> {
        if let Err(error) = self.purge_expired_trash() {
            eprintln!("Startup trash cleanup deferred: {error}");
        }
        self.list_notes()
    }

    pub fn push_saved(&self, id: String) {
        if !self.configured() {
            return;
        }
        let backend = self.clone();
        self.spawn(async move {
            match backend.push_note(id).await {
                Ok(_) => {
                    if let Err(error) = backend.emit("notes-changed", ()) {
                        eprintln!("Sync event: {error}");
                    }
                }
                Err(error) => {
                    if let Err(emit_error) =
                        backend.emit("sync-error", serde_json::json!({"message":error}))
                    {
                        eprintln!("Sync error event: {emit_error}");
                    }
                }
            }
        });
    }

    pub fn new(root: Arc<DataRoot>, runtime: tokio::runtime::Handle) -> Result<Self, String> {
        let cfg = config::load_config(root.path());
        let backend = Self(Arc::new(Context {
            state: port::AppState {
                inner: Mutex::new(port::Inner {
                    app: None,
                    cfg: cfg.clone(),
                    root: root.path().to_path_buf(),
                    encryption_unlocked: true,
                    encryption_busy: cfg.encryption_transition,
                    encryption_failures: cfg.encryption_failures,
                    encryption_locked_until: cfg.encryption_locked_until,
                }),
                sync_gate: port::SyncGate::new(),
            },
            root,
            runtime,
            events: Mutex::new(VecDeque::new()),
            events_invalidated: AtomicBool::new(false),
            tasks: Mutex::new(Vec::new()),
            closed: AtomicBool::new(false),
            revision: AtomicU64::new(1),
            saved: Mutex::new(HashMap::new()),
        }));
        let app = port::build_app(&backend, &cfg, backend.0.root.path())?;
        backend.state().inner.lock().map_err(|e| e.to_string())?.app = Some(app);
        Ok(backend)
    }

    fn state(&self) -> &port::AppState {
        &self.0.state
    }
    fn downgrade(&self) -> WeakBackend {
        WeakBackend(Arc::downgrade(&self.0))
    }
    fn mark_dirty(&self, id: &str) -> Result<(), String> {
        port::local_app(&self.state())
            .ok_or("Not configured")?
            .mark_unsynced(id);
        Ok(())
    }
    pub fn data_root(&self) -> &std::path::Path {
        self.0.root.path()
    }

    fn emit<T: serde::Serialize>(&self, name: &str, data: T) -> Result<(), String> {
        if self.0.closed.load(Ordering::Acquire) {
            return Ok(());
        }
        let event = BackendEvent {
            name: name.into(),
            data: serde_json::to_value(data).map_err(|e| e.to_string())?,
        };
        let mut events = self.0.events.lock().map_err(|e| e.to_string())?;
        if let Some(previous) = events
            .iter_mut()
            .find(|e| e.name == event.name && e.data == event.data)
        {
            *previous = event;
        } else {
            if events.len() == 256 {
                events.pop_front();
                self.0.events_invalidated.store(true, Ordering::Release);
            }
            events.push_back(event);
        }
        Ok(())
    }

    fn spawn(&self, future: impl Future<Output = ()> + Send + 'static) {
        let task = self.0.runtime.spawn(future);
        match self.0.tasks.lock() {
            Ok(mut tasks) => {
                tasks.retain(|t| !t.is_finished());
                tasks.push(task.abort_handle());
            }
            Err(error) => {
                task.abort();
                eprintln!("Draftnote task registry: {error}");
            }
        }
    }

    pub fn start_autosync(&self) {
        port::spawn_autosync(self.clone());
    }
    pub fn runtime(&self) -> tokio::runtime::Handle {
        self.0.runtime.clone()
    }

    pub fn events(&self) -> Result<Vec<BackendEvent>, String> {
        let mut queue = self.0.events.lock().map_err(|e| e.to_string())?;
        let mut events: Vec<_> = queue.drain(..).collect();
        if self.0.events_invalidated.swap(false, Ordering::AcqRel) {
            events.push(BackendEvent {
                name: "documents-invalidated".into(),
                data: serde_json::Value::Null,
            });
        }
        Ok(events)
    }

    pub fn configured(&self) -> bool {
        self.state()
            .inner
            .lock()
            .map(|g| !g.cfg.base_url.is_empty())
            .unwrap_or(false)
    }

    pub fn close(&self) {
        self.0.closed.store(true, Ordering::Release);
        match self.0.tasks.lock() {
            Ok(mut tasks) => {
                for task in tasks.drain(..) {
                    task.abort();
                }
            }
            Err(error) => eprintln!("Draftnote task shutdown: {error}"),
        }
    }

    pub fn reserve_edit(&self) -> u64 {
        self.0.revision.fetch_add(1, Ordering::Relaxed)
    }

    pub fn save_revision(
        &self,
        id: String,
        revision: u64,
        title: String,
        tags: Vec<String>,
        body: String,
    ) -> Result<Option<Note>, String> {
        let mut saved = self.0.saved.lock().map_err(|e| e.to_string())?;
        if saved.get(&id).is_some_and(|last| *last >= revision) {
            return Ok(None);
        }
        let note = self.update_note(id.clone(), title, tags, body)?;
        saved.insert(id, revision);
        Ok(Some(note))
    }

    pub async fn configure(&self, input: Configure) -> Result<(), String> {
        port::configure(
            self.state(),
            self.clone(),
            input.repo_url,
            input.server_url,
            input.username,
            input.token,
            input.use_api,
            input.sync_interval_seconds,
            input.keep_token,
            input.encryption_pin,
        )
        .await
    }

    pub fn import_files(&self, paths: Vec<String>) -> Result<usize, String> {
        let app = port::current_app(&self.state()).ok_or("Not configured")?;
        let ids = app.import_files(paths).map_err(|e| e.to_string())?;
        let count = ids.len();
        if self.configured() {
            port::spawn_push_imported(self.clone(), ids);
        }
        Ok(count)
    }

    pub fn import_dir(&self, path: String) -> Result<usize, String> {
        let app = port::current_app(&self.state()).ok_or("Not configured")?;
        let ids = app.import_dir(&path).map_err(|e| e.to_string())?;
        let count = ids.len();
        if self.configured() {
            port::spawn_push_imported(self.clone(), ids);
        }
        Ok(count)
    }

    pub fn export(&self, path: &str, view: &str, format: &str) -> Result<usize, String> {
        let app = port::local_app(&self.state()).ok_or("Not configured")?;
        app.export_view(
            path,
            &port::parse_export_view(view)?,
            port::parse_export_format(format)?,
        )
        .map_err(|e| e.to_string())
    }
}

impl Backend {
    pub fn get_config(&self) -> PublicConfig {
        port::get_config(self.state())
    }
    pub async fn begin_settings_validation(&self) -> Result<(), String> {
        port::begin_settings_validation(self.state()).await
    }
    pub fn settings_closed(&self) {
        port::settings_closed(self.state())
    }
    pub fn list_notes(&self) -> Result<Vec<NoteMeta>, String> {
        port::list_notes(self.state())
    }
    pub fn all_tags(&self) -> Result<Vec<String>, String> {
        port::all_tags(self.state())
    }
    pub fn notes_by_tag(&self, tag: String) -> Result<Vec<NoteMeta>, String> {
        port::notes_by_tag(self.state(), tag)
    }
    pub fn search_notes(&self, q: String) -> Result<Vec<NoteMeta>, String> {
        port::search_notes(self.state(), q)
    }
    pub fn load_note(&self, id: String) -> Result<Note, String> {
        port::load_note(self.state(), id)
    }
    pub fn create_note(
        &self,
        title: String,
        tags: Vec<String>,
        body: String,
    ) -> Result<Note, String> {
        port::create_note(self.state(), title, tags, body)
    }
    pub fn update_note(
        &self,
        id: String,
        title: String,
        tags: Vec<String>,
        body: String,
    ) -> Result<Note, String> {
        port::update_note(self.state(), id, title, tags, body)
    }
    pub fn delete_note(&self, id: String) -> Result<(), String> {
        port::delete_note(self.state(), id)
    }
    pub fn duplicate_note(&self, id: String) -> Result<Note, String> {
        let note = port::duplicate_note(self.state(), id)?;
        self.mark_dirty(&note.id)?;
        Ok(note)
    }
    pub fn set_pinned(&self, id: String, pinned: bool) -> Result<(), String> {
        port::set_pinned(self.state(), id.clone(), pinned)?;
        self.mark_dirty(&id)
    }
    pub fn set_note_file_type(&self, id: String, ft: String) -> Result<(), String> {
        port::set_note_file_type(self.state(), id, ft)
    }
    pub fn set_trashed(&self, id: String, trashed: bool) -> Result<(), String> {
        port::set_trashed(self.state(), id.clone(), trashed)?;
        self.mark_dirty(&id)
    }
    pub fn purge_expired_trash(&self) -> Result<Vec<String>, String> {
        let ids = port::purge_expired_trash(self.state())?;
        for id in &ids {
            self.mark_dirty(id)?;
        }
        Ok(ids)
    }
    pub async fn push_note(&self, id: String) -> Result<SyncResult, String> {
        port::push_note(self.state(), id).await
    }
    pub async fn push_delete(&self, id: String) -> Result<(), String> {
        port::push_delete(self.state(), id).await
    }
    pub async fn revision_list(
        &self,
        id: String,
        page: i64,
        per_page: i64,
    ) -> Result<Vec<Revision>, String> {
        port::revision_list(self.state(), id, page, per_page).await
    }
    pub async fn revision_diff(&self, id: String, sha: String) -> Result<String, String> {
        port::revision_diff(self.state(), id, sha).await
    }
    pub async fn revision_body(&self, id: String, sha: String) -> Result<String, String> {
        port::revision_body(self.state(), id, sha).await
    }
    pub async fn restore_revision(&self, id: String, sha: String) -> Result<(), String> {
        port::restore_revision(self.state(), id, sha).await
    }
    pub async fn validate_sync(&self) -> Result<String, String> {
        port::validate_sync(self.state()).await
    }
    pub async fn check_remote_mismatch(&self) -> Result<MismatchInfo, String> {
        port::check_remote_mismatch(self.state()).await
    }
    pub async fn reclone_server(&self) -> Result<(), String> {
        port::reclone_server(self.state()).await
    }
    pub fn acknowledge_remote_mismatch(&self, server_url: String) -> Result<(), String> {
        port::acknowledge_remote_mismatch(self.state(), server_url)
    }
    pub async fn verify_encryption_pin(&self, pin: String) -> Result<(), String> {
        port::verify_encryption_pin(self.state(), pin).await
    }
}
