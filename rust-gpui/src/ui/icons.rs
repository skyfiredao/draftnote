use std::borrow::Cow;

use gpui_kit::{AnyElement, AssetSource, Hsla, IntoElement, SharedString, Styled, px, svg};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Icon {
    AllNotes,
    Trash,
    Untagged,
    Import,
    Settings,
    Search,
    NewNote,
    Tag,
    Preview,
}

impl Icon {
    fn path(self) -> &'static str {
        match self {
            Self::AllNotes => "draftnote/icons/all-notes.svg",
            Self::Trash => "draftnote/icons/trash.svg",
            Self::Untagged => "draftnote/icons/untagged.svg",
            Self::Import => "draftnote/icons/import.svg",
            Self::Settings => "draftnote/icons/settings.svg",
            Self::Search => "draftnote/icons/search.svg",
            Self::NewNote => "draftnote/icons/new-note.svg",
            Self::Tag => "draftnote/icons/tag.svg",
            Self::Preview => "draftnote/icons/preview.svg",
        }
    }
}

pub(super) fn icon(kind: Icon, color: Hsla, size: f32) -> AnyElement {
    svg()
        .path(kind.path())
        .w(px(size))
        .h(px(size))
        .flex_shrink_0()
        .text_color(color)
        .into_any_element()
}

const ORIGINAL_ASSETS: &[(&str, &[u8])] = &[
    (
        "draftnote/icons/all-notes.svg",
        include_bytes!("../../assets/icons/all-notes.svg"),
    ),
    (
        "draftnote/icons/trash.svg",
        include_bytes!("../../assets/icons/trash.svg"),
    ),
    (
        "draftnote/icons/untagged.svg",
        include_bytes!("../../assets/icons/untagged.svg"),
    ),
    (
        "draftnote/icons/import.svg",
        include_bytes!("../../assets/icons/import.svg"),
    ),
    (
        "draftnote/icons/settings.svg",
        include_bytes!("../../assets/icons/settings.svg"),
    ),
    (
        "draftnote/icons/search.svg",
        include_bytes!("../../assets/icons/search.svg"),
    ),
    (
        "draftnote/icons/new-note.svg",
        include_bytes!("../../assets/icons/new-note.svg"),
    ),
    (
        "draftnote/icons/tag.svg",
        include_bytes!("../../assets/icons/tag.svg"),
    ),
    (
        "draftnote/icons/preview.svg",
        include_bytes!("../../assets/icons/preview.svg"),
    ),
    (
        "draftnote/appicon.svg",
        include_bytes!("../../assets/appicon.svg"),
    ),
    (
        "draftnote/appicon.icns",
        include_bytes!("../../assets/appicon.icns"),
    ),
];

pub(super) struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> gpui_kit::Result<Option<Cow<'static, [u8]>>> {
        if let Some((_, bytes)) = ORIGINAL_ASSETS.iter().find(|(name, _)| *name == path) {
            return Ok(Some(Cow::Borrowed(bytes)));
        }
        gpui_kit::assets::Assets.load(path)
    }

    fn list(&self, path: &str) -> gpui_kit::Result<Vec<SharedString>> {
        let mut paths = gpui_kit::assets::Assets.list(path)?;
        paths.extend(
            ORIGINAL_ASSETS
                .iter()
                .filter(|(name, _)| name.starts_with(path))
                .map(|(name, _)| SharedString::from(*name)),
        );
        Ok(paths)
    }
}
