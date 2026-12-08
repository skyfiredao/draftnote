pub mod appearance;
pub mod controller;
pub mod core;
pub mod editor_marks;
pub mod history;
pub mod json_folding;
pub mod layout;
pub mod paths;
#[cfg(any(target_os = "macos", target_os = "windows"))]
pub mod preferences;
#[cfg(feature = "diagrams")]
pub mod preview;

#[cfg(all(any(target_os = "macos", target_os = "windows"), feature = "native-ui"))]
pub mod ui;

pub use core::{app, config, conflict, local, note, secret, sync, syncclient};
