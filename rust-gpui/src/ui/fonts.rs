#[cfg(target_os = "macos")]
pub(super) const UI: &str = ".SystemUIFont";
#[cfg(target_os = "windows")]
pub(super) const UI: &str = "Segoe UI";

#[cfg(target_os = "macos")]
pub(super) const MONO: &str = "Menlo";
#[cfg(target_os = "windows")]
pub(super) const MONO: &str = "Consolas";

#[cfg(target_os = "macos")]
pub(super) const CODE_MONO: &str = ".AppleSystemUIFontMonospaced";
#[cfg(target_os = "windows")]
pub(super) const CODE_MONO: &str = "Consolas";
