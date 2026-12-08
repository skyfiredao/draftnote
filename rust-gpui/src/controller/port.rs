use super::Backend;
use crate::app::{self, App, Revision};
use crate::app::{ExportFormat, ExportView, ExportViewKind};
use crate::config::{self, Config, PublicConfig};
use crate::note::{Note, NoteMeta};
use crate::sync::SyncResult;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
type AppHandle = Backend;
type State<'a, T> = &'a T;

pub(super) struct Inner {
    pub(super) app: Option<Arc<App>>,
    pub(super) cfg: Config,
    pub(super) root: PathBuf,
    pub(super) encryption_unlocked: bool,
    pub(super) encryption_busy: bool,
    pub(super) encryption_failures: u8,
    pub(super) encryption_locked_until: i64,
}

pub(super) struct AppState {
    pub(super) inner: Mutex<Inner>,
    pub(super) sync_gate: SyncGate,
}

fn sync_error_event(root: &Path, error: String) -> SyncErrorEvent {
    SyncErrorEvent {
        message: error,
        lock_until: config::load_config(root).encryption_locked_until,
    }
}

pub(super) fn autosync_ready(inner: &Inner) -> bool {
    !inner.cfg.base_url.is_empty()
        && !inner.cfg.encryption_transition
        && !inner.encryption_busy
        && inner.encryption_unlocked
        && inner.encryption_locked_until <= chrono::Utc::now().timestamp()
}

#[derive(Clone, serde::Serialize)]
struct SyncErrorEvent {
    message: String,
    lock_until: i64,
}

pub(super) struct SyncGate {
    paused: AtomicBool,
    operation: tokio::sync::Mutex<()>,
}

pub(super) fn settings_transition_config(
    old: &Config,
    mut cfg: Config,
    target_pin: &str,
) -> Config {
    let changed = old.encryption_pin != target_pin;
    if changed && !old.encryption_transition {
        cfg.encryption_failures = 0;
        cfg.encryption_locked_until = 0;
        cfg.encryption_transition = true;
        cfg.encryption_transition_pin = target_pin.to_string();
    } else {
        cfg.encryption_transition = old.encryption_transition;
        cfg.encryption_transition_pin = if old.encryption_transition {
            old.encryption_transition_pin.clone()
        } else {
            String::new()
        };
        cfg.encryption_failures = old.encryption_failures;
        cfg.encryption_locked_until = old.encryption_locked_until;
    }
    cfg
}

pub(super) fn settings_target_pin(old: &Config, submitted: &str) -> String {
    if submitted == "••••••" {
        if old.encryption_transition {
            old.encryption_transition_pin.clone()
        } else {
            old.encryption_pin.clone()
        }
    } else {
        submitted.to_string()
    }
}

pub(super) fn settings_pin_valid(pin: &str, configured: bool) -> bool {
    config::valid_encryption_pin(pin) || (pin == "••••••" && configured)
}

impl SyncGate {
    pub(super) fn new() -> Self {
        Self {
            paused: AtomicBool::new(false),
            operation: tokio::sync::Mutex::new(()),
        }
    }

    fn is_paused(&self) -> bool {
        self.paused.load(Ordering::Acquire)
    }

    async fn begin_settings_validation(&self) {
        self.paused.store(true, Ordering::Release);
        let guard = self.operation.lock().await;
        drop(guard);
    }

    fn settings_closed(&self) {
        self.paused.store(false, Ordering::Release);
    }

    async fn lock_remote(&self) -> Result<tokio::sync::MutexGuard<'_, ()>, String> {
        let guard = self.operation.lock().await;
        if self.is_paused() {
            return Err("Sync paused while Settings is open".to_string());
        }
        Ok(guard)
    }
}

#[derive(serde::Serialize)]
pub struct MismatchInfo {
    pub mismatch: bool,
    pub server_url: String,
}

pub(super) fn build_app(handle: &AppHandle, cfg: &Config, root: &Path) -> Result<Arc<App>, String> {
    let h = handle.downgrade();
    let mut app = App::new(app::Config {
        root: root.to_path_buf(),
        base_url: cfg.base_url.clone(),
        owner: cfg.owner.clone(),
        repo: cfg.repo.clone(),
        username: cfg.username.clone(),
        token: cfg.token.clone(),
        use_api: cfg.use_api,
        encryption_pin: cfg.encryption_pin.clone(),
        on_note_changed: Some(Box::new(move |id| {
            let _ = h.emit("note-body-changed", id.to_string());
        })),
    })
    .map_err(|e| e.to_string())?;
    let error_handle = handle.downgrade();
    let error_root = root.to_path_buf();
    app.set_sync_error_callback(Arc::new(move |error| {
        let _ = error_handle.emit("sync-error", sync_error_event(&error_root, error));
    }));
    Ok(Arc::new(app))
}

pub(super) fn current_app(state: &State<'_, AppState>) -> Option<Arc<App>> {
    let g = state.inner.lock().unwrap();
    if !g.encryption_unlocked
        || g.encryption_busy
        || g.cfg.encryption_transition
        || g.encryption_locked_until > chrono::Utc::now().timestamp()
    {
        return None;
    }
    g.app.clone()
}

pub(super) fn local_app(state: &State<'_, AppState>) -> Option<Arc<App>> {
    state.inner.lock().unwrap().app.clone()
}

pub(super) fn remote_app(state: &State<'_, AppState>) -> Result<Arc<App>, String> {
    let inner = state.inner.lock().unwrap();
    if inner.encryption_locked_until > chrono::Utc::now().timestamp() {
        return Err(format!(
            "PIN verification locked until {}",
            inner.encryption_locked_until
        ));
    }
    if inner.encryption_busy || inner.cfg.encryption_transition {
        return Err("Encryption change is incomplete; validate settings to resume".to_string());
    }
    if !inner.encryption_unlocked {
        return Err("Encryption is locked".to_string());
    }
    inner
        .app
        .clone()
        .ok_or_else(|| "Not configured".to_string())
}

pub(super) fn spawn_push_imported(handle: AppHandle, ids: Vec<String>) {
    handle.clone().spawn(async move {
        let state = handle.state();
        let _sync_guard = match state.sync_gate.lock_remote().await {
            Ok(guard) => guard,
            Err(_) => return,
        };
        let app = match remote_app(&state) {
            Ok(app) => app,
            Err(_) => return,
        };
        for id in &ids {
            let _ = app.push_note(id).await;
        }
        if !ids.is_empty() {
            let _ = handle.emit("notes-changed", ());
        }
    });
}

pub(super) fn spawn_autosync(handle: AppHandle) {
    handle.clone().spawn(async move {
        loop {
            let interval = {
                let st = handle.state();
                let g = st.inner.lock().unwrap();
                g.cfg.interval_seconds()
            };
            tokio::time::sleep(Duration::from_secs(interval.max(1) as u64)).await;
            let state = handle.state();
            let _sync_guard = match state.sync_gate.lock_remote().await {
                Ok(guard) => guard,
                Err(_) => continue,
            };
            let app = {
                let g = state.inner.lock().unwrap();
                if !autosync_ready(&g) {
                    continue;
                }
                g.app.clone()
            };
            if let Some(app) = app {
                if let Ok(pulled) = app.pull().await {
                    if !pulled.is_empty() {
                        let _ = handle.emit("notes-changed", ());
                    }
                }
            }
        }
    });
}

pub(super) fn parse_export_view(view: &str) -> Result<ExportView, String> {
    match view {
        "all" => Ok(ExportView {
            kind: ExportViewKind::All,
            tag: String::new(),
        }),
        "trash" => Ok(ExportView {
            kind: ExportViewKind::Trash,
            tag: String::new(),
        }),
        "untagged" => Ok(ExportView {
            kind: ExportViewKind::Untagged,
            tag: String::new(),
        }),
        v if v.starts_with("tag:") => {
            let name = &v["tag:".len()..];
            if name.is_empty() {
                return Err("empty tag name".to_string());
            }
            Ok(ExportView {
                kind: ExportViewKind::Tag,
                tag: name.to_string(),
            })
        }
        _ => Err(format!("unknown view: {view:?}")),
    }
}

pub(super) fn parse_export_format(format: &str) -> Result<ExportFormat, String> {
    match format {
        "md" => Ok(ExportFormat::Md),
        "txt" => Ok(ExportFormat::Txt),
        _ => Err(format!("unknown format: {format:?}")),
    }
}

pub(super) fn get_config(state: State<'_, AppState>) -> PublicConfig {
    let inner = state.inner.lock().unwrap();
    #[cfg(target_os = "android")]
    if inner.root.as_os_str().is_empty() {
        return inner.cfg.public();
    }
    let root = inner.root.clone();
    config::load_config(&root).public()
}

pub(super) async fn begin_settings_validation(state: State<'_, AppState>) -> Result<(), String> {
    state.sync_gate.begin_settings_validation().await;
    Ok(())
}

pub(super) fn settings_closed(state: State<'_, AppState>) {
    state.sync_gate.settings_closed();
}

pub(super) async fn configure(
    state: State<'_, AppState>,
    app_handle: AppHandle,
    repo_url: String,
    server_url: String,
    username: String,
    token: String,
    use_api: bool,
    sync_interval_seconds: i64,
    keep_token: bool,
    encryption_pin: String,
) -> Result<(), String> {
    let _sync_guard = state.sync_gate.lock_remote().await?;
    let root = state.inner.lock().unwrap().root.clone();
    #[cfg(target_os = "android")]
    if root.as_os_str().is_empty() {
        return Err("Grant shared storage access first".to_string());
    }
    let old_cfg = config::load_config(&root);
    if !settings_pin_valid(
        &encryption_pin,
        !old_cfg.encryption_pin.is_empty() || old_cfg.encryption_transition,
    ) {
        return Err("PIN must be empty or exactly 6 digits".to_string());
    }
    let target_pin = settings_target_pin(&old_cfg, &encryption_pin);
    let encryption_changed = old_cfg.encryption_pin != target_pin;
    if old_cfg.encryption_locked_until > chrono::Utc::now().timestamp() {
        return Err(format!(
            "PIN verification locked until {}",
            old_cfg.encryption_locked_until
        ));
    }
    let interval = if sync_interval_seconds <= 0 {
        config::DEFAULT_SYNC_INTERVAL_SECONDS
    } else {
        sync_interval_seconds
    };
    let (mut base, owner, repo) =
        config::parse_repo_url(&repo_url, use_api).map_err(|e| format!("parse repo URL: {e}"))?;
    let mut server = server_url.trim().to_string();
    if !server.is_empty() {
        server = server.trim_end_matches('/').to_string();
        base = server.clone();
    }
    let token = if keep_token {
        old_cfg.token.clone()
    } else {
        token
    };
    let cfg = Config {
        repo_url: repo_url.trim().to_string(),
        server_url: server,
        username: username.trim().to_string(),
        token,
        token_secret: String::new(),
        use_api,
        base_url: base,
        owner,
        repo,
        sync_interval_seconds: interval,
        mismatch_ack_server_url: String::new(),
        encryption_pin: old_cfg.encryption_pin.clone(),
        encryption_transition_pin: if old_cfg.encryption_transition {
            old_cfg.encryption_transition_pin.clone()
        } else {
            String::new()
        },
        encryption_transition_pin_secret: String::new(),
        encryption_pin_secret: String::new(),
        encryption_failures: old_cfg.encryption_failures,
        encryption_locked_until: old_cfg.encryption_locked_until,
        encryption_transition: old_cfg.encryption_transition,
    };
    let cfg = settings_transition_config(&old_cfg, cfg, &target_pin);
    if old_cfg.encryption_transition && target_pin != old_cfg.encryption_transition_pin {
        if !config::check_transition_pin(&root, &target_pin)? {
            let updated = config::load_config(&root);
            let mut inner = state.inner.lock().unwrap();
            inner.encryption_failures = updated.encryption_failures;
            inner.encryption_locked_until = updated.encryption_locked_until;
            return Err(
                if updated.encryption_locked_until > chrono::Utc::now().timestamp() {
                    format!(
                        "Incorrect Encryption PIN. PIN locked until {}",
                        updated.encryption_locked_until
                    )
                } else {
                    format!(
                        "Incorrect Encryption PIN ({}/3 failed attempts)",
                        updated.encryption_failures
                    )
                },
            );
        }
    }
    config::save_config(&root, &cfg).map_err(|e| e.to_string())?;
    if cfg.encryption_transition {
        let target_pin = cfg.encryption_transition_pin.clone();
        let (app, current_pin_sync_succeeded) = if !old_cfg.encryption_transition
            && encryption_changed
            && !old_cfg.encryption_pin.is_empty()
        {
            let current = Config {
                encryption_pin: old_cfg.encryption_pin.clone(),
                ..cfg.clone()
            };
            let app = build_app(&app_handle, &current, &root)?;
            let result = app.validate().await.map_err(|error| {
                format!("Cannot change Encryption PIN before current sync succeeds: {error}")
            });
            (app, Some(result))
        } else {
            let app_cfg = Config {
                encryption_pin: old_cfg.encryption_pin.clone(),
                ..cfg.clone()
            };
            (build_app(&app_handle, &app_cfg, &root)?, None)
        };
        {
            let mut inner = state.inner.lock().unwrap();
            inner.app = Some(app.clone());
            inner.cfg = cfg.clone();
            inner.encryption_busy = true;
        }
        if !old_cfg.encryption_transition
            && old_cfg.encryption_pin.is_empty()
            && encryption_changed
            && !app
                .recover_remote_pin(&target_pin)
                .await
                .map_err(|error| error.to_string())?
        {
            return Err("Incorrect Encryption PIN".to_string());
        }
        if let Some(result) = current_pin_sync_succeeded {
            result?;
        }
        config::clear_encryption_failures(&root)?;
        app.set_encryption_pin(&target_pin);
        {
            let mut inner = state.inner.lock().unwrap();
            inner.encryption_busy = true;
        }
        if let Err(error) = app.rewrite_all(&target_pin).await {
            return Err(error.to_string());
        }
        let mut completed = cfg.clone();
        completed.encryption_pin = target_pin;
        completed.encryption_failures = 0;
        completed.encryption_locked_until = 0;
        completed.encryption_transition = false;
        completed.encryption_transition_pin.clear();
        config::save_config(&root, &completed).map_err(|e| e.to_string())?;
        let app = build_app(&app_handle, &completed, &root)?;
        let mut inner = state.inner.lock().unwrap();
        inner.app = Some(app);
        inner.cfg = completed;
        inner.encryption_unlocked = true;
        inner.encryption_busy = false;
        inner.encryption_failures = 0;
        inner.encryption_locked_until = 0;
    } else {
        let app = build_app(&app_handle, &cfg, &root)?;
        let mut inner = state.inner.lock().unwrap();
        inner.app = Some(app);
        inner.cfg = cfg;
    }
    Ok(())
}

pub(super) fn list_notes(state: State<'_, AppState>) -> Result<Vec<NoteMeta>, String> {
    let app = local_app(&state).ok_or("Not configured")?;
    app.list_notes().map_err(|e| e.to_string())
}

pub(super) fn all_tags(state: State<'_, AppState>) -> Result<Vec<String>, String> {
    let app = local_app(&state).ok_or("Not configured")?;
    app.all_tags().map_err(|e| e.to_string())
}

pub(super) fn notes_by_tag(
    state: State<'_, AppState>,
    tag: String,
) -> Result<Vec<NoteMeta>, String> {
    let app = local_app(&state).ok_or("Not configured")?;
    app.notes_by_tag(&tag).map_err(|e| e.to_string())
}

pub(super) fn search_notes(state: State<'_, AppState>, q: String) -> Result<Vec<NoteMeta>, String> {
    let app = local_app(&state).ok_or("Not configured")?;
    app.search_notes(&q).map_err(|e| e.to_string())
}

pub(super) fn load_note(state: State<'_, AppState>, id: String) -> Result<Note, String> {
    let app = local_app(&state).ok_or("Not configured")?;
    app.load_note(&id).map_err(|e| e.to_string())
}

pub(super) fn create_note(
    state: State<'_, AppState>,
    title: String,
    tags: Vec<String>,
    body: String,
) -> Result<Note, String> {
    let app = current_app(&state).ok_or("Not configured")?;
    app.create_note(&title, tags, &body)
        .map_err(|e| e.to_string())
}

pub(super) fn update_note(
    state: State<'_, AppState>,
    id: String,
    title: String,
    tags: Vec<String>,
    body: String,
) -> Result<Note, String> {
    let app = current_app(&state).ok_or("Not configured")?;
    app.update_note(&id, &title, tags, &body)
        .map_err(|e| e.to_string())
}

pub(super) fn delete_note(state: State<'_, AppState>, id: String) -> Result<(), String> {
    let app = current_app(&state).ok_or("Not configured")?;
    app.delete_note(&id).map_err(|e| e.to_string())
}

pub(super) fn duplicate_note(state: State<'_, AppState>, id: String) -> Result<Note, String> {
    let app = current_app(&state).ok_or("Not configured")?;
    app.duplicate_note(&id).map_err(|e| e.to_string())
}

pub(super) fn set_pinned(
    state: State<'_, AppState>,
    id: String,
    pinned: bool,
) -> Result<(), String> {
    let app = current_app(&state).ok_or("Not configured")?;
    app.set_pinned(&id, pinned).map_err(|e| e.to_string())
}

pub(super) fn set_note_file_type(
    state: State<'_, AppState>,
    id: String,
    ft: String,
) -> Result<(), String> {
    let app = current_app(&state).ok_or("Not configured")?;
    app.set_note_file_type(&id, &ft).map_err(|e| e.to_string())
}

pub(super) fn set_trashed(
    state: State<'_, AppState>,
    id: String,
    trashed: bool,
) -> Result<(), String> {
    let app = current_app(&state).ok_or("Not configured")?;
    app.set_trashed(&id, trashed).map_err(|e| e.to_string())
}

pub(super) fn purge_expired_trash(state: State<'_, AppState>) -> Result<Vec<String>, String> {
    let app = current_app(&state).ok_or("Not configured")?;
    app.purge_expired_trash().map_err(|e| e.to_string())
}

pub(super) async fn push_note(
    state: State<'_, AppState>,
    id: String,
) -> Result<SyncResult, String> {
    let _sync_guard = state.sync_gate.lock_remote().await?;
    let app = remote_app(&state)?;
    app.push_note(&id).await.map_err(|error| error.to_string())
}

pub(super) async fn push_delete(state: State<'_, AppState>, id: String) -> Result<(), String> {
    let _sync_guard = state.sync_gate.lock_remote().await?;
    let app = remote_app(&state)?;
    app.push_delete(&id).await.map_err(|e| e.to_string())
}

pub(super) async fn revision_list(
    state: State<'_, AppState>,
    id: String,
    page: i64,
    per_page: i64,
) -> Result<Vec<Revision>, String> {
    let _sync_guard = state.sync_gate.lock_remote().await?;
    let app = remote_app(&state)?;
    app.revision_list(&id, page, per_page)
        .await
        .map_err(|e| e.to_string())
}

pub(super) async fn revision_diff(
    state: State<'_, AppState>,
    id: String,
    sha: String,
) -> Result<String, String> {
    let _sync_guard = state.sync_gate.lock_remote().await?;
    let app = remote_app(&state)?;
    app.revision_diff(&id, &sha)
        .await
        .map_err(|e| e.to_string())
}

pub(super) async fn revision_body(
    state: State<'_, AppState>,
    id: String,
    sha: String,
) -> Result<String, String> {
    let _sync_guard = state.sync_gate.lock_remote().await?;
    let app = remote_app(&state)?;
    app.revision_body(&id, &sha)
        .await
        .map_err(|e| e.to_string())
}

pub(super) async fn restore_revision(
    state: State<'_, AppState>,
    id: String,
    sha: String,
) -> Result<(), String> {
    let _sync_guard = state.sync_gate.lock_remote().await?;
    let app = remote_app(&state)?;
    app.restore_revision(&id, &sha)
        .await
        .map_err(|e| e.to_string())
}

pub(super) async fn validate_sync(state: State<'_, AppState>) -> Result<String, String> {
    let _sync_guard = state.sync_gate.lock_remote().await?;
    let (root, app) = {
        let g = state.inner.lock().unwrap();
        if g.cfg.encryption_transition || g.encryption_busy {
            return Err(
                "Encryption change is incomplete; enter the target PIN and validate to resume"
                    .to_string(),
            );
        }
        if g.encryption_locked_until > chrono::Utc::now().timestamp() {
            return Err(format!(
                "PIN verification locked until {}",
                g.encryption_locked_until
            ));
        }
        (g.root.clone(), g.app.clone())
    };
    let cfg = config::load_config(&root);
    config::preflight(&cfg)?;
    let app = app.ok_or("Not configured")?;
    match app.validate().await {
        Ok(count) => Ok(format!("OK: aligned {count} notes")),
        Err(e) => {
            let error = e.to_string();
            let lower = error.to_ascii_lowercase();
            if lower.contains("incorrect pin") || lower.contains("no pin is configured") {
                let updated = config::load_config(&root);
                return Err(
                    if updated.encryption_locked_until > chrono::Utc::now().timestamp() {
                        format!(
                            "Incorrect Encryption PIN. PIN locked until {}",
                            updated.encryption_locked_until
                        )
                    } else {
                        format!(
                            "Incorrect Encryption PIN ({}/3 failed attempts)",
                            updated.encryption_failures
                        )
                    },
                );
            }
            Err(config::map_validate_error(&cfg.base_url, &error))
        }
    }
}

pub(super) async fn check_remote_mismatch(
    state: State<'_, AppState>,
) -> Result<MismatchInfo, String> {
    let _sync_guard = state.sync_gate.lock_remote().await?;
    let (root, app) = {
        let g = state.inner.lock().unwrap();
        if g.encryption_busy || g.cfg.encryption_transition || !g.encryption_unlocked {
            return Err("Remote operations are unavailable during encryption change".to_string());
        }
        (g.root.clone(), g.app.clone())
    };
    let cfg = config::load_config(&root);
    let app = match app {
        Some(a) if !cfg.use_api && !cfg.repo_url.is_empty() => a,
        _ => {
            return Ok(MismatchInfo {
                mismatch: false,
                server_url: String::new(),
            });
        }
    };
    let server_url = app.get_server_remote().await.map_err(|e| e.to_string())?;
    if server_url.is_empty() {
        return Ok(MismatchInfo {
            mismatch: false,
            server_url: String::new(),
        });
    }
    if config::normalize_repo_url(&server_url) == config::normalize_repo_url(&cfg.repo_url) {
        return Ok(MismatchInfo {
            mismatch: false,
            server_url,
        });
    }
    if server_url == cfg.mismatch_ack_server_url {
        return Ok(MismatchInfo {
            mismatch: false,
            server_url,
        });
    }
    Ok(MismatchInfo {
        mismatch: true,
        server_url,
    })
}

pub(super) async fn reclone_server(state: State<'_, AppState>) -> Result<(), String> {
    let _sync_guard = state.sync_gate.lock_remote().await?;
    let _ = remote_app(&state)?;
    let (root, app) = {
        let g = state.inner.lock().unwrap();
        (g.root.clone(), g.app.clone())
    };
    let app = app.ok_or("Not configured")?;
    let cfg = config::load_config(&root);
    if cfg.repo_url.is_empty() {
        return Err("Missing repo URL".to_string());
    }
    app.reclone_server(&cfg.repo_url)
        .await
        .map_err(|e| e.to_string())?;
    if !cfg.mismatch_ack_server_url.is_empty() {
        let mut c = cfg;
        c.mismatch_ack_server_url = String::new();
        config::save_config(&root, &c).map_err(|e| e.to_string())?;
        state.inner.lock().unwrap().cfg = c;
    }
    Ok(())
}

pub(super) fn acknowledge_remote_mismatch(
    state: State<'_, AppState>,
    server_url: String,
) -> Result<(), String> {
    let root = state.inner.lock().unwrap().root.clone();
    let mut cfg = config::load_config(&root);
    cfg.mismatch_ack_server_url = server_url.trim().to_string();
    config::save_config(&root, &cfg).map_err(|e| e.to_string())?;
    state.inner.lock().unwrap().cfg = cfg;
    Ok(())
}

pub(super) async fn verify_encryption_pin(
    state: State<'_, AppState>,
    pin: String,
) -> Result<(), String> {
    let root = state.inner.lock().unwrap().root.clone();
    let cfg = config::load_config(&root);
    if cfg.encryption_locked_until > chrono::Utc::now().timestamp() {
        return Err(format!(
            "PIN verification locked until {}",
            cfg.encryption_locked_until
        ));
    }
    if cfg.encryption_transition || !cfg.encryption_pin.is_empty() {
        if !config::valid_encryption_pin(&pin) || pin.is_empty() {
            return Err("PIN must be exactly 6 digits".to_string());
        }
        let valid = if cfg.encryption_transition {
            config::verify_transition_candidate(&root, &pin)?
        } else {
            config::check_candidate_against_pin(&root, &pin, &cfg.encryption_pin)?
        };
        let updated = config::load_config(&root);
        let mut inner = state.inner.lock().unwrap();
        inner.encryption_failures = updated.encryption_failures;
        inner.encryption_locked_until = updated.encryption_locked_until;
        if !valid {
            return Err(
                if updated.encryption_locked_until > chrono::Utc::now().timestamp() {
                    format!(
                        "Incorrect Encryption PIN. PIN locked until {}",
                        updated.encryption_locked_until
                    )
                } else {
                    format!(
                        "Incorrect Encryption PIN ({}/3 failed attempts)",
                        updated.encryption_failures
                    )
                },
            );
        }
        if cfg.encryption_transition {
            drop(inner);
            return Ok(());
        }
        config::clear_encryption_failures(&root)?;
        let updated = config::load_config(&root);
        inner.cfg = updated;
        inner.encryption_failures = 0;
        inner.encryption_locked_until = 0;
        inner.encryption_unlocked = true;
        inner.encryption_busy = false;
        let app = inner.app.clone();
        drop(inner);
        if let Some(app) = app {
            app.set_encryption_pin(&pin);
        }
        return Ok(());
    }
    if !config::valid_encryption_pin(&pin) || pin.is_empty() {
        return Err("PIN must be exactly 6 digits".to_string());
    }
    let app = local_app(&state).ok_or("Not configured")?;
    let _sync_guard = state.sync_gate.operation.lock().await;
    let previous_pin = cfg.encryption_pin.clone();
    app.set_encryption_pin(&pin);
    let candidate_valid = match app.recover_remote_pin(&pin).await {
        Ok(valid) => valid,
        Err(error) => {
            app.set_encryption_pin(&previous_pin);
            return Err(error.to_string());
        }
    };
    if !candidate_valid {
        app.set_encryption_pin(&previous_pin);
        let failures = config::record_candidate_failure(&root)?;
        let failed = config::load_config(&root);
        let mut inner = state.inner.lock().unwrap();
        inner.encryption_failures = failed.encryption_failures;
        inner.encryption_locked_until = failed.encryption_locked_until;
        return Err(
            if failed.encryption_locked_until > chrono::Utc::now().timestamp() {
                format!(
                    "Incorrect Encryption PIN. PIN locked until {}",
                    failed.encryption_locked_until
                )
            } else {
                format!("Incorrect Encryption PIN ({failures}/3 failed attempts)")
            },
        );
    }
    config::clear_encryption_failures(&root)?;
    let mut updated = config::load_config(&root);
    updated.encryption_pin = pin.clone();
    updated.encryption_failures = 0;
    updated.encryption_locked_until = 0;
    config::save_config(&root, &updated).map_err(|error| error.to_string())?;
    app.set_encryption_pin(&pin);
    let mut inner = state.inner.lock().unwrap();
    inner.cfg = updated;
    inner.encryption_failures = 0;
    inner.encryption_locked_until = 0;
    inner.encryption_unlocked = true;
    inner.encryption_busy = false;
    Ok(())
}
