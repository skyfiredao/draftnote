#![cfg_attr(
    all(target_os = "windows", not(debug_assertions)),
    windows_subsystem = "windows"
)]

use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

pub fn parse_data_dir(
    args: impl IntoIterator<Item = OsString>,
    home: &Path,
) -> io::Result<PathBuf> {
    let mut args = args.into_iter();
    let Some(option) = args.next() else {
        return Ok(home.join(".draftnote"));
    };
    if option == "--data-dir"
        && let Some(path) = args.next().filter(|path| !path.is_empty())
        && args.next().is_none()
    {
        return Ok(PathBuf::from(path));
    }
    Err(io::Error::new(
        io::ErrorKind::InvalidInput,
        "usage: draftnote-gpui [--data-dir PATH]",
    ))
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("draftnote: {error}");
            #[cfg(target_os = "windows")]
            report_windows_error(&error.to_string());
            ExitCode::FAILURE
        }
    }
}

#[cfg(target_os = "macos")]
fn run() -> Result<(), Box<dyn std::error::Error>> {
    let home = std::env::var_os("HOME")
        .filter(|home| !home.is_empty())
        .map(PathBuf::from)
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "HOME is not set"))?;
    let path = parse_data_dir(std::env::args_os().skip(1), &home)?;
    let root = draftnote_gpui::paths::DataRoot::open(&path)?;
    draftnote_gpui::ui::run(root)
}

#[cfg(target_os = "windows")]
fn run() -> Result<(), Box<dyn std::error::Error>> {
    let home = std::env::var_os("USERPROFILE")
        .filter(|home| !home.is_empty())
        .or_else(|| std::env::var_os("HOME").filter(|home| !home.is_empty()))
        .map(PathBuf::from)
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "USERPROFILE is not set"))?;
    let path = parse_data_dir(std::env::args_os().skip(1), &home)?;
    let root = draftnote_gpui::paths::DataRoot::open(&path)?;
    draftnote_gpui::ui::run(root)
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn run() -> Result<(), Box<dyn std::error::Error>> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "native UI requires macOS or Windows",
    )
    .into())
}

#[cfg(target_os = "windows")]
fn report_windows_error(message: &str) {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn MessageBoxW(
            owner: *mut std::ffi::c_void,
            text: *const u16,
            caption: *const u16,
            kind: u32,
        ) -> i32;
    }
    let text: Vec<u16> = message.encode_utf16().chain(Some(0)).collect();
    let caption: Vec<u16> = "DraftNote".encode_utf16().chain(Some(0)).collect();
    if unsafe { MessageBoxW(std::ptr::null_mut(), text.as_ptr(), caption.as_ptr(), 0x10) } == 0 {
        eprintln!(
            "Could not display startup error: {}",
            io::Error::last_os_error()
        );
    }
}
