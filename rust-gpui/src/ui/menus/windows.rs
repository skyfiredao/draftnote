use gpui_kit::component::input;
use gpui_kit::{App, KeyBinding, Menu, MenuItem, PromptLevel, Window};

use super::super::{
    ExportMarkdown, ExportText, Find, FontDown, FontUp, ImportFiles, ImportFolder, NewNote, Quit,
    ToggleNavigation, TogglePreview, ToggleTheme,
};

gpui_kit::actions!(draftnote, [About, CloseWindow, Fullscreen, Minimize, Zoom]);

fn build() -> Vec<Menu> {
    vec![
        Menu::new("File").items([
            MenuItem::action("New Note", NewNote),
            MenuItem::separator(),
            MenuItem::action("Import Files…", ImportFiles),
            MenuItem::action("Import Directory…", ImportFolder),
            MenuItem::action("Export as Markdown…", ExportMarkdown),
            MenuItem::action("Export as Text…", ExportText),
            MenuItem::separator(),
            MenuItem::action("Close Window", CloseWindow),
            MenuItem::action("Exit", Quit),
        ]),
        Menu::new("Edit").items([
            MenuItem::action("Undo", input::Undo),
            MenuItem::action("Redo", input::Redo),
            MenuItem::separator(),
            MenuItem::action("Cut", input::Cut),
            MenuItem::action("Copy", input::Copy),
            MenuItem::action("Paste", input::Paste),
            MenuItem::action("Select All", input::SelectAll),
            MenuItem::separator(),
            MenuItem::action("Find in Note", Find),
        ]),
        Menu::new("View").items([
            MenuItem::action("Toggle Sidebar", ToggleNavigation),
            MenuItem::action("Toggle Preview", TogglePreview),
            MenuItem::action("Toggle Theme", ToggleTheme),
            MenuItem::separator(),
            MenuItem::action("Larger Text", FontUp),
            MenuItem::action("Smaller Text", FontDown),
            MenuItem::separator(),
            MenuItem::action("Toggle Full Screen", Fullscreen),
        ]),
        Menu::new("Window").items([
            MenuItem::action("Minimize", Minimize),
            MenuItem::action("Maximize / Restore", Zoom),
        ]),
        Menu::new("Help").items([MenuItem::action("About draftnote", About)]),
    ]
}

pub fn install(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("ctrl-q", Quit, None),
        KeyBinding::new("ctrl-n", NewNote, None),
        KeyBinding::new("ctrl-f", Find, None),
        KeyBinding::new("ctrl-f", Find, Some("Input && mode == editor")),
        KeyBinding::new("ctrl-w", CloseWindow, None),
        KeyBinding::new("f11", Fullscreen, None),
    ]);
    let menus = build();
    gpui_kit::component::GlobalState::global_mut(cx)
        .set_app_menus(build().into_iter().map(Menu::owned).collect());
    cx.set_menus(menus);
}

pub fn about_panel(window: &mut Window, cx: &mut App) {
    let title = format!("draftnote {}", env!("CARGO_PKG_VERSION"));
    let response = window.prompt(
        PromptLevel::Info,
        &title,
        Some(super::about_credits()),
        &["OK"],
        cx,
    );
    cx.spawn(async move |_| {
        if let Err(error) = response.await {
            eprintln!("About draftnote: {error}");
        }
    })
    .detach();
}
