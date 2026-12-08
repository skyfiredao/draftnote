#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Command {
    About,
    Hide,
    HideOthers,
    Quit,
    Close,
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    SelectAll,
    Fullscreen,
    Minimize,
    Zoom,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Item {
    Separator,
    Services,
    Action(&'static str, Command),
}

impl Item {
    pub fn label(self) -> &'static str {
        match self {
            Self::Separator => "-",
            Self::Services => "Services",
            Self::Action(label, _) => label,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MenuDescriptor {
    pub name: &'static str,
    pub items: Vec<Item>,
}

pub fn about_credits() -> &'static str {
    "Implementation: rust-gpui\nLicense: GPL-3.0"
}

pub fn descriptors() -> Vec<MenuDescriptor> {
    use Command::*;
    use Item::{Action, Separator, Services};
    vec![
        MenuDescriptor {
            name: "draftnote",
            items: vec![
                Action("About draftnote", About),
                Separator,
                Services,
                Separator,
                Action("Hide draftnote", Hide),
                Action("Hide Others", HideOthers),
                Separator,
                Action("Quit draftnote", Quit),
            ],
        },
        MenuDescriptor {
            name: "File",
            items: vec![Action("Close Window", Close)],
        },
        MenuDescriptor {
            name: "Edit",
            items: vec![
                Action("Undo", Undo),
                Action("Redo", Redo),
                Separator,
                Action("Cut", Cut),
                Action("Copy", Copy),
                Action("Paste", Paste),
                Action("Select All", SelectAll),
            ],
        },
        MenuDescriptor {
            name: "View",
            items: vec![Action("Toggle Full Screen", Fullscreen)],
        },
        MenuDescriptor {
            name: "Window",
            items: vec![
                Action("Minimize", Minimize),
                Action("Zoom", Zoom),
                Separator,
                Action("Close Window", Close),
            ],
        },
        MenuDescriptor {
            name: "Help",
            items: vec![],
        },
    ]
}

#[cfg(all(target_os = "macos", feature = "native-ui"))]
pub use native::{CloseWindow, Fullscreen, Minimize, Zoom, build, install};

#[cfg(all(target_os = "windows", feature = "native-ui"))]
mod windows;
#[cfg(all(target_os = "windows", feature = "native-ui"))]
pub use windows::{About, CloseWindow, Fullscreen, Minimize, Zoom, about_panel, install};

#[cfg(all(target_os = "macos", feature = "native-ui"))]
mod native {
    use super::{Command, Item, descriptors};
    use gpui_kit::component::input;
    use gpui_kit::{App, KeyBinding, Menu, MenuItem, OsAction, SystemMenuType};

    gpui_kit::actions!(
        draftnote,
        [
            About,
            Hide,
            HideOthers,
            CloseWindow,
            Fullscreen,
            Minimize,
            Zoom
        ]
    );

    pub fn build() -> Vec<Menu> {
        descriptors()
            .into_iter()
            .map(|menu| {
                Menu::new(menu.name).items(menu.items.into_iter().map(|item| match item {
                    Item::Separator => MenuItem::separator(),
                    Item::Services => MenuItem::os_submenu("Services", SystemMenuType::Services),
                    Item::Action(label, command) => match command {
                        Command::About => MenuItem::action(label, About),
                        Command::Hide => MenuItem::action(label, Hide),
                        Command::HideOthers => MenuItem::action(label, HideOthers),
                        Command::Quit => MenuItem::action(label, super::super::Quit),
                        Command::Close => MenuItem::action(label, CloseWindow),
                        Command::Undo => MenuItem::os_action(label, input::Undo, OsAction::Undo),
                        Command::Redo => MenuItem::os_action(label, input::Redo, OsAction::Redo),
                        Command::Cut => MenuItem::os_action(label, input::Cut, OsAction::Cut),
                        Command::Copy => MenuItem::os_action(label, input::Copy, OsAction::Copy),
                        Command::Paste => MenuItem::os_action(label, input::Paste, OsAction::Paste),
                        Command::SelectAll => {
                            MenuItem::os_action(label, input::SelectAll, OsAction::SelectAll)
                        }
                        Command::Fullscreen => MenuItem::action(label, Fullscreen),
                        Command::Minimize => MenuItem::action(label, Minimize),
                        Command::Zoom => MenuItem::action(label, Zoom),
                    },
                }))
            })
            .collect()
    }

    pub fn install(cx: &mut App) {
        cx.bind_keys([
            KeyBinding::new("cmd-q", super::super::Quit, None),
            KeyBinding::new("cmd-n", super::super::NewNote, None),
            KeyBinding::new("cmd-f", super::super::Find, None),
            KeyBinding::new("cmd-f", super::super::Find, Some("Input && mode == editor")),
            KeyBinding::new("cmd-w", CloseWindow, None),
            KeyBinding::new("cmd-h", Hide, None),
            KeyBinding::new("cmd-alt-h", HideOthers, None),
            KeyBinding::new("cmd-m", Minimize, None),
            KeyBinding::new("ctrl-cmd-f", Fullscreen, None),
        ]);
        cx.on_action(|_: &About, _| {
            if let Err(error) = about_panel() {
                eprintln!("About draftnote: {error}");
            }
        });
        cx.on_action(|_: &Hide, cx| cx.hide());
        cx.on_action(|_: &HideOthers, cx| cx.hide_other_apps());
        cx.set_menus(build());
    }

    #[repr(C)]
    struct NSApplication {
        opaque: [u8; 0],
    }

    #[repr(C)]
    struct AnyObject {
        opaque: [u8; 0],
    }

    #[repr(C)]
    struct Selector {
        opaque: [u8; 0],
    }

    #[link(name = "AppKit", kind = "framework")]
    unsafe extern "C" {
        static NSApp: *mut NSApplication;
        static NSAboutPanelOptionCredits: *const std::ffi::c_void;
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFStringCreateWithBytes(
            allocator: *const std::ffi::c_void,
            bytes: *const u8,
            length: isize,
            encoding: u32,
            external_representation: u8,
        ) -> *mut std::ffi::c_void;
        fn CFAttributedStringCreate(
            allocator: *const std::ffi::c_void,
            string: *const std::ffi::c_void,
            attributes: *const std::ffi::c_void,
        ) -> *mut std::ffi::c_void;
        fn CFDictionaryCreate(
            allocator: *const std::ffi::c_void,
            keys: *const *const std::ffi::c_void,
            values: *const *const std::ffi::c_void,
            count: isize,
            key_callbacks: *const std::ffi::c_void,
            value_callbacks: *const std::ffi::c_void,
        ) -> *mut std::ffi::c_void;
        fn CFRelease(value: *const std::ffi::c_void);
        static kCFTypeDictionaryKeyCallBacks: std::ffi::c_void;
        static kCFTypeDictionaryValueCallBacks: std::ffi::c_void;
    }

    struct OwnedCf(std::ptr::NonNull<std::ffi::c_void>);

    impl OwnedCf {
        fn new(value: *mut std::ffi::c_void) -> Result<Self, &'static str> {
            std::ptr::NonNull::new(value)
                .map(Self)
                .ok_or("could not allocate About panel metadata")
        }
    }

    impl Drop for OwnedCf {
        fn drop(&mut self) {
            unsafe { CFRelease(self.0.as_ptr()) }
        }
    }

    fn about_options() -> Result<OwnedCf, &'static str> {
        let credits = super::about_credits();
        let length = isize::try_from(credits.len()).map_err(|_| "About credits are too long")?;

        unsafe {
            let string = OwnedCf::new(CFStringCreateWithBytes(
                std::ptr::null(),
                credits.as_ptr(),
                length,
                0x0800_0100,
                0,
            ))?;
            let attributed = OwnedCf::new(CFAttributedStringCreate(
                std::ptr::null(),
                string.0.as_ptr(),
                std::ptr::null(),
            ))?;
            let key = NSAboutPanelOptionCredits;
            if key.is_null() {
                return Err("the standard About credits option is unavailable");
            }
            let value = attributed.0.as_ptr().cast_const();
            OwnedCf::new(CFDictionaryCreate(
                std::ptr::null(),
                &key,
                &value,
                1,
                &raw const kCFTypeDictionaryKeyCallBacks,
                &raw const kCFTypeDictionaryValueCallBacks,
            ))
        }
    }

    #[link(name = "objc")]
    unsafe extern "C" {
        fn sel_registerName(name: *const std::ffi::c_char) -> *const Selector;
        fn objc_msgSend(
            receiver: *mut NSApplication,
            selector: *const Selector,
            sender: *mut AnyObject,
        );
    }

    unsafe extern "C" {
        fn pthread_main_np() -> std::ffi::c_int;
    }

    fn about_panel() -> Result<(), &'static str> {
        unsafe {
            if pthread_main_np() != 1 {
                return Err("the standard About panel requires the main thread");
            }
            let application = NSApp;
            if application.is_null() {
                return Err("NSApplication is not initialized");
            }
            let selector = sel_registerName(c"orderFrontStandardAboutPanelWithOptions:".as_ptr());
            if selector.is_null() {
                return Err("the standard About panel selector is unavailable");
            }

            let options = about_options()?;
            objc_msgSend(application, selector, options.0.as_ptr().cast());
        }
        Ok(())
    }
}
