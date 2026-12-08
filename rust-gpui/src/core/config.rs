use crate::secret;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

static CONFIG_WRITE: Mutex<()> = Mutex::new(());

pub const DEFAULT_SYNC_INTERVAL_SECONDS: i64 = 10;

fn is_empty_string(s: &String) -> bool {
    s.is_empty()
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Config {
    #[serde(default)]
    pub repo_url: String,
    #[serde(default, skip_serializing_if = "is_empty_string")]
    pub server_url: String,
    #[serde(default)]
    pub username: String,
    #[serde(skip)]
    pub token: String,
    #[serde(default, skip_serializing_if = "is_empty_string")]
    pub token_secret: String,
    #[serde(skip)]
    pub encryption_pin: String,
    #[serde(skip)]
    pub encryption_transition_pin: String,
    #[serde(default)]
    pub use_api: bool,
    #[serde(default)]
    pub base_url: String,
    #[serde(default)]
    pub owner: String,
    #[serde(default)]
    pub repo: String,
    #[serde(default)]
    pub sync_interval_seconds: i64,
    #[serde(default, skip_serializing_if = "is_empty_string")]
    pub mismatch_ack_server_url: String,
    #[serde(default, skip_serializing_if = "is_empty_string")]
    pub encryption_pin_secret: String,
    #[serde(default)]
    pub encryption_failures: u8,
    #[serde(default)]
    pub encryption_locked_until: i64,
    #[serde(default)]
    pub encryption_transition: bool,
    #[serde(default, skip_serializing_if = "is_empty_string")]
    pub encryption_transition_pin_secret: String,
}

impl Config {
    pub fn interval_seconds(&self) -> i64 {
        if self.sync_interval_seconds <= 0 {
            DEFAULT_SYNC_INTERVAL_SECONDS
        } else {
            self.sync_interval_seconds
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct PublicConfig {
    pub repo_url: String,
    pub server_url: String,
    pub username: String,
    pub use_api: bool,
    pub has_token: bool,
    pub sync_interval_seconds: i64,
    pub encryption_enabled: bool,
    pub encryption_transition: bool,
    pub encryption_locked_until: i64,
    pub encryption_failures: u8,
}

impl Config {
    pub fn public(&self) -> PublicConfig {
        PublicConfig {
            repo_url: self.repo_url.clone(),
            server_url: self.server_url.clone(),
            username: self.username.clone(),
            use_api: self.use_api,
            has_token: !self.token.is_empty(),
            sync_interval_seconds: self.sync_interval_seconds,
            encryption_enabled: !self.encryption_pin.is_empty(),
            encryption_transition: self.encryption_transition,
            encryption_locked_until: self.encryption_locked_until,
            encryption_failures: self.encryption_failures,
        }
    }
}

impl Config {}

pub fn config_path(root: &Path) -> PathBuf {
    root.join("config.json")
}

pub fn load_config(root: &Path) -> Config {
    let b = match fs::read(config_path(root)) {
        Ok(b) => b,
        Err(_) => {
            return Config {
                sync_interval_seconds: DEFAULT_SYNC_INTERVAL_SECONDS,
                use_api: true,
                ..Config::default()
            };
        }
    };
    let mut c: Config = serde_json::from_slice(&b).unwrap_or_default();
    if c.sync_interval_seconds <= 0 {
        c.sync_interval_seconds = DEFAULT_SYNC_INTERVAL_SECONDS;
    }
    if !c.token_secret.is_empty() {
        if let Ok(tok) = secret::open_with(&key_from_username(&c.username), &c.token_secret) {
            c.token = tok;
        }
    }
    if !c.encryption_pin_secret.is_empty() {
        if let Ok(pin) =
            secret::open_with(&key_from_username(&c.username), &c.encryption_pin_secret)
        {
            c.encryption_pin = pin;
        }
    }
    if !c.encryption_transition_pin_secret.is_empty() {
        if let Ok(pin) = secret::open_with(
            &key_from_username(&c.username),
            &c.encryption_transition_pin_secret,
        ) {
            c.encryption_transition_pin = pin;
        }
    }
    c
}

fn key_from_username(username: &str) -> [u8; 32] {
    Sha256::digest(username.as_bytes()).into()
}

pub fn save_config(root: &Path, cfg: &Config) -> std::io::Result<()> {
    let mut c = cfg.clone();
    c.token_secret = secret::seal_with(&key_from_username(&cfg.username), &cfg.token)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    c.encryption_pin_secret =
        secret::seal_with(&key_from_username(&cfg.username), &cfg.encryption_pin)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    c.encryption_transition_pin_secret = secret::seal_with(
        &key_from_username(&cfg.username),
        &cfg.encryption_transition_pin,
    )
    .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    let serde_json::Value::Object(mut updated) = serde_json::to_value(&c)? else {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "invalid configuration",
        ));
    };
    update_config(root, |document| {
        for key in ["theme", "fontSize"] {
            if let Some(value) = document.remove(key) {
                updated.insert(key.into(), value);
            }
        }
        *document = updated;
        Ok(())
    })
}

pub(crate) fn update_config(
    root: &Path,
    update: impl FnOnce(&mut serde_json::Map<String, serde_json::Value>) -> std::io::Result<()>,
) -> std::io::Result<()> {
    let _guard = CONFIG_WRITE
        .lock()
        .map_err(|error| std::io::Error::other(error.to_string()))?;
    let path = config_path(root);
    let mut document = match fs::read(&path) {
        Ok(bytes) => serde_json::from_slice(&bytes)?,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => serde_json::Map::new(),
        Err(error) => return Err(error),
    };
    update(&mut document)?;
    let bytes = serde_json::to_vec_pretty(&document)?;
    fs::create_dir_all(root)?;
    let temporary = root.join(format!(".config-{:016x}.tmp", rand::random::<u64>()));
    write_private(&temporary, &bytes)?;
    fs::rename(temporary, path)
}

pub fn valid_encryption_pin(pin: &str) -> bool {
    pin.is_empty() || (pin.len() == 6 && pin.bytes().all(|b| b.is_ascii_digit()))
}

pub fn resolve_encryption_pin(current: &str, submitted: &str, keep_current: bool) -> String {
    if keep_current {
        current.to_string()
    } else {
        submitted.to_string()
    }
}

pub fn encryption_key(pin: &str) -> [u8; 32] {
    Sha256::digest(pin.as_bytes()).into()
}

pub fn check_encryption_pin(root: &Path, candidate: &str) -> Result<bool, String> {
    let cfg = load_config(root);
    check_pin_against(root, candidate, &cfg.encryption_pin, false, true)
}

pub fn check_transition_pin(root: &Path, candidate: &str) -> Result<bool, String> {
    let cfg = load_config(root);
    if !cfg.encryption_transition {
        return Err("No encryption transition is in progress".to_string());
    }
    check_pin_against(root, candidate, &cfg.encryption_transition_pin, true, true)
}

pub fn verify_transition_candidate(root: &Path, candidate: &str) -> Result<bool, String> {
    let cfg = load_config(root);
    if !cfg.encryption_transition {
        return Err("No encryption transition is in progress".to_string());
    }
    check_pin_against(
        root,
        candidate,
        &cfg.encryption_transition_pin,
        false,
        false,
    )
}

pub fn check_candidate_against_pin(
    root: &Path,
    candidate: &str,
    expected: &str,
) -> Result<bool, String> {
    check_pin_against(root, candidate, expected, false, true)
}

fn check_pin_against(
    root: &Path,
    candidate: &str,
    expected: &str,
    transition: bool,
    persist: bool,
) -> Result<bool, String> {
    if !valid_encryption_pin(candidate) || candidate.is_empty() {
        return Err("PIN must be empty or exactly 6 digits".to_string());
    }
    let mut cfg = load_config(root);
    let now = chrono::Utc::now().timestamp();
    if cfg.encryption_locked_until > now {
        return Err(format!(
            "PIN verification locked until {}",
            cfg.encryption_locked_until
        ));
    }
    let correct = !expected.is_empty() && candidate == expected;
    if persist {
        update_pin_attempt(&mut cfg, correct, transition, candidate, now);
        save_config(root, &cfg).map_err(|e| e.to_string())?;
    }
    Ok(correct)
}

fn update_pin_attempt(
    cfg: &mut Config,
    correct: bool,
    transition: bool,
    candidate: &str,
    now: i64,
) {
    if correct {
        if transition {
            cfg.encryption_transition_pin = candidate.to_string();
            cfg.encryption_failures = 0;
            cfg.encryption_locked_until = 0;
            cfg.encryption_transition = true;
        } else {
            cfg.encryption_failures = 0;
            cfg.encryption_locked_until = 0;
        }
    } else {
        cfg.encryption_failures = cfg.encryption_failures.saturating_add(1);
        if cfg.encryption_failures >= 3 {
            cfg.encryption_failures = 0;
            cfg.encryption_locked_until = now + 300;
        }
    }
}

pub fn record_candidate_failure(root: &Path) -> Result<u8, String> {
    let mut cfg = load_config(root);
    let now = chrono::Utc::now().timestamp();
    if cfg.encryption_locked_until > now {
        return Err(format!(
            "PIN verification locked until {}",
            cfg.encryption_locked_until
        ));
    }
    cfg.encryption_failures = cfg.encryption_failures.saturating_add(1);
    if cfg.encryption_failures >= 3 {
        cfg.encryption_failures = 0;
        cfg.encryption_locked_until = now + 300;
    }
    let failures = cfg.encryption_failures;
    save_config(root, &cfg).map_err(|error| error.to_string())?;
    Ok(failures)
}

pub fn clear_encryption_failures(root: &Path) -> Result<(), String> {
    let mut cfg = load_config(root);
    cfg.encryption_failures = 0;
    cfg.encryption_locked_until = 0;
    save_config(root, &cfg).map_err(|e| e.to_string())
}

pub fn record_encryption_failure(root: &Path) -> Result<u8, String> {
    let mut cfg = load_config(root);
    let now = chrono::Utc::now().timestamp();
    if cfg.encryption_locked_until > now {
        return Err(format!(
            "PIN verification locked until {}",
            cfg.encryption_locked_until
        ));
    }
    cfg.encryption_failures = cfg.encryption_failures.saturating_add(1);
    if cfg.encryption_failures >= 3 {
        cfg.encryption_failures = 0;
        cfg.encryption_locked_until = now + 300;
    }
    let failures = cfg.encryption_failures;
    save_config(root, &cfg).map_err(|e| e.to_string())?;
    Ok(failures)
}

#[cfg(unix)]
fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let mut f = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)?;
    f.write_all(bytes)
}

#[cfg(not(unix))]
fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)?
        .write_all(bytes)
}

#[derive(Debug, PartialEq, Eq)]
pub struct InvalidRepoUrl;

impl std::fmt::Display for InvalidRepoUrl {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "invalid repo URL")
    }
}

pub fn parse_repo_url(
    repo_url: &str,
    use_api: bool,
) -> Result<(String, String, String), InvalidRepoUrl> {
    let s = repo_url.trim();
    let s = s.strip_suffix(".git").unwrap_or(s);
    if s.is_empty() {
        return Err(InvalidRepoUrl);
    }
    let u = url::Url::parse(s).map_err(|_| InvalidRepoUrl)?;
    if u.scheme() != "http" && u.scheme() != "https" {
        return Err(InvalidRepoUrl);
    }
    let host = match u.host_str() {
        Some(h) if !h.is_empty() => h.to_string(),
        _ => return Err(InvalidRepoUrl),
    };
    let path = u.path().trim_matches('/');
    let parts: Vec<&str> = path.split('/').collect();
    if parts.len() < 2 || parts[0].is_empty() || parts[1].is_empty() {
        return Err(InvalidRepoUrl);
    }
    let owner = parts[0].to_string();
    let repo = parts[1].to_string();
    let host_l = host.to_lowercase();
    let base = if use_api && (host_l == "github.com" || host_l == "www.github.com") {
        "https://api.github.com".to_string()
    } else {
        let port = u.port().map(|p| format!(":{p}")).unwrap_or_default();
        format!("{}://{}{}", u.scheme(), host, port)
    };
    Ok((base, owner, repo))
}

pub fn normalize_repo_url(s: &str) -> String {
    let s = s.trim();
    let s = s.strip_suffix(".git").unwrap_or(s);
    s.trim_end_matches('/').to_lowercase()
}

pub fn preflight(cfg: &Config) -> Result<(), String> {
    if cfg.repo_url.is_empty()
        || cfg.base_url.is_empty()
        || cfg.owner.is_empty()
        || cfg.repo.is_empty()
    {
        return Err("Missing repo URL".to_string());
    }
    if cfg.token.is_empty() {
        return Err("Missing token".to_string());
    }
    if cfg.username.is_empty() {
        return Err("Missing username".to_string());
    }
    Ok(())
}

pub fn extract_status(msg: &str) -> String {
    let i = match msg.find("status ") {
        Some(i) => i,
        None => return msg.to_string(),
    };
    let rest = &msg[i + "status ".len()..];
    match rest.find([' ', ':']) {
        Some(end) => rest[..end].to_string(),
        None => rest.to_string(),
    }
}

pub fn map_validate_error(base_url: &str, msg: &str) -> String {
    let lower = msg.to_lowercase();
    if lower.contains("status 401") {
        return "Auth rejected: check username/token".to_string();
    }
    if lower.contains("status 403") {
        return "Forbidden: token lacks repo access".to_string();
    }
    if (lower.contains("create tree:") || lower.contains("create commit:"))
        && lower.contains("status 404")
    {
        return "Repo not found: check owner/repo in URL".to_string();
    }
    if lower.contains("status 5") {
        return format!("Server error: {}", extract_status(msg));
    }
    if lower.contains("create ref")
        || lower.contains("create tree")
        || lower.contains("create commit")
    {
        return format!("Cannot create draftnote branch: {msg}");
    }
    if lower.contains("no such host")
        || lower.contains("dial tcp")
        || lower.contains("connection refused")
        || lower.contains("timeout")
        || lower.contains("dns error")
        || lower.contains("error trying to connect")
    {
        let host = url::Url::parse(base_url)
            .ok()
            .and_then(|u| u.host_str().map(|h| h.to_string()))
            .filter(|h| !h.is_empty())
            .unwrap_or_else(|| base_url.to_string());
        return format!("Cannot reach server: {host}");
    }
    msg.to_string()
}
