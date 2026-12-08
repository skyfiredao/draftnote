fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS")? != "windows" {
        return Ok(());
    }
    println!("cargo:rerun-if-changed=assets/appicon.ico");
    let root = std::path::PathBuf::from(
        std::env::var_os("CARGO_MANIFEST_DIR").ok_or("missing manifest directory")?,
    );
    let output = std::path::PathBuf::from(
        std::env::var_os("OUT_DIR").ok_or("missing build output directory")?,
    );
    let version = std::env::var("CARGO_PKG_VERSION")?;
    let major: u16 = std::env::var("CARGO_PKG_VERSION_MAJOR")?.parse()?;
    let minor: u16 = std::env::var("CARGO_PKG_VERSION_MINOR")?.parse()?;
    let patch: u16 = std::env::var("CARGO_PKG_VERSION_PATCH")?.parse()?;
    let icon = root
        .join("assets/appicon.ico")
        .display()
        .to_string()
        .replace('\\', "/");
    let source = output.join("draftnote.rc");
    let resource = output.join("draftnote.res");
    std::fs::write(
        &source,
        format!(
            r#"
1 ICON "{icon}"
1 VERSIONINFO
FILEVERSION {major},{minor},{patch},0
PRODUCTVERSION {major},{minor},{patch},0
FILEFLAGSMASK 0x3fL
FILEFLAGS 0
FILEOS 0x40004L
FILETYPE 0x1L
BEGIN
    BLOCK "StringFileInfo"
    BEGIN
        BLOCK "040904b0"
        BEGIN
            VALUE "FileDescription", "DraftNote\0"
            VALUE "FileVersion", "{version}\0"
            VALUE "InternalName", "draftnote\0"
            VALUE "Comments", "Implementation: rust-gpui; License: GPL-3.0\0"
            VALUE "OriginalFilename", "draftnote-win-amd64.exe\0"
            VALUE "ProductName", "draftnote\0"
            VALUE "ProductVersion", "{version}\0"
        END
    END
    BLOCK "VarFileInfo"
    BEGIN
        VALUE "Translation", 0x409, 1200
    END
END
"#
        ),
    )?;
    let status = std::process::Command::new("rc.exe")
        .arg("/nologo")
        .arg("/fo")
        .arg(&resource)
        .arg(&source)
        .status()?;
    if !status.success() {
        return Err("Windows resource compilation failed".into());
    }
    println!(
        "cargo:rustc-link-arg-bin=draftnote-gpui={}",
        resource.display()
    );
    Ok(())
}
