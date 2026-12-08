#[cfg(any(test, all(target_os = "macos", feature = "desktop")))]
mod about;

pub mod app;
pub mod config;
pub mod conflict;
pub mod local;
pub mod note;
pub mod secret;
pub mod sync;
pub mod syncclient;

#[cfg(target_os = "android")]
pub mod android_storage;

#[cfg(any(feature = "desktop", target_os = "ios", target_os = "android"))]
pub mod commands;

#[cfg(any(feature = "desktop", target_os = "ios", target_os = "android"))]
pub use commands::run;
