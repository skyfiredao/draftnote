pub fn credits() -> &'static str {
    "Implementation: rust-tauri\nLicense: GPL-3.0"
}

#[cfg(all(target_os = "macos", feature = "desktop"))]
pub fn metadata(
    package: &tauri::PackageInfo,
    config: &tauri::Config,
) -> tauri::menu::AboutMetadata<'static> {
    tauri::menu::AboutMetadata {
        name: Some(package.name.clone()),
        version: Some(package.version.to_string()),
        copyright: config.bundle.copyright.clone(),
        authors: config
            .bundle
            .publisher
            .clone()
            .map(|publisher| vec![publisher]),
        license: config.bundle.license.clone(),
        credits: Some(match &config.bundle.license {
            Some(license) => format!("Implementation: rust-tauri\nLicense: {license}"),
            None => credits().to_owned(),
        }),
        ..Default::default()
    }
}

#[cfg(all(target_os = "macos", feature = "desktop"))]
pub fn menu<R: tauri::Runtime>(
    handle: &tauri::AppHandle<R>,
) -> tauri::Result<tauri::menu::Menu<R>> {
    use tauri::menu::{Menu, MenuItemKind, PredefinedMenuItem};

    let menu = Menu::default(handle)?;
    let Some(MenuItemKind::Submenu(application)) = menu.items()?.into_iter().next() else {
        return Err(std::io::Error::other("the default application menu is missing").into());
    };
    let about = PredefinedMenuItem::about(
        handle,
        None,
        Some(metadata(handle.package_info(), handle.config())),
    )?;
    application.remove_at(0)?;
    application.insert(&about, 0)?;
    Ok(menu)
}

#[test]
fn credits_identify_the_implementation_and_keep_the_license() {
    assert_eq!(
        credits(),
        "Implementation: rust-tauri\nLicense: GPL-3.0"
    );
}

#[cfg(all(test, target_os = "macos", feature = "desktop"))]
#[test]
fn native_metadata_preserves_package_version_copyright_and_configured_license() {
    let package = tauri::PackageInfo {
        name: "draftnote".into(),
        version: "2.3.4".parse().expect("fixture version"),
        authors: "Fixture Author",
        description: "Fixture description",
        crate_name: "draftnote-core",
    };
    let mut config = tauri::Config::default();
    config.bundle.copyright = Some("Fixture copyright".into());
    config.bundle.publisher = Some("Fixture Publisher".into());
    for license in [None, Some("Fixture license".to_owned())] {
        config.bundle.license = license.clone();
        let actual = metadata(&package, &config);
        assert_eq!(actual.name.as_deref(), Some("draftnote"));
        assert_eq!(actual.version.as_deref(), Some("2.3.4"));
        assert_eq!(actual.copyright.as_deref(), Some("Fixture copyright"));
        assert_eq!(actual.authors, Some(vec!["Fixture Publisher".to_owned()]));
        assert_eq!(actual.license, license);
        assert_eq!(
            actual.credits.as_deref(),
            Some(if config.bundle.license.is_some() {
                "Implementation: rust-tauri\nLicense: Fixture license"
            } else {
                "Implementation: rust-tauri\nLicense: GPL-3.0"
            })
        );
    }
}
