# Original Draftnote visual assets

## Provenance

Source repository revision inspected: `3d8ca9e02c4f49616363bced6749dc8052fb9295`.
Last source-changing commit for the files below:
`2a8d029400b61738c47544e0b592fff56e231f91`.

| Original source | SHA-256 of original file |
| --- | --- |
| `draftnote/rust-tauri/frontend/index.html` | `2a69d8b35ce009ccacdcb9c2d317c51173d6e532452815a32c7971241b5bed5e` |
| `draftnote/rust-tauri/src-tauri/icons/icon.icns` | `170a453f435a622350542478641f8a6a94a836e9f825dd96ae79b4348ef632a7` |
| `draftnote/rust-tauri/src-tauri/icons/appicon.svg` | `373f4311c715a0963356d16f998112319b309943726512ea398a62ee21a4f6fc` |

`appicon.icns` and `appicon.svg` are byte-for-byte copies of their respective
original sources. The macOS packager copies `appicon.icns` to
`Contents/Resources/Draftnote.icns` and sets `CFBundleIconFile` to `Draftnote.icns`.
The product name is `draftnote`; the bundle ID is `com.draftnote.gpui`.

`appicon.ico` is a byte-for-byte copy of
`draftnote/rust-tauri/src-tauri/icons/icon.ico`, under the same GPL-3.0 artwork
scope. The Windows build embeds it as icon resource 1 in the executable.

## Inline SVG extraction

Each icon is the corresponding complete inline SVG from the original HTML.
Only `xmlns="http://www.w3.org/2000/svg"` was added to the root and per-line
indentation was trimmed, with a final newline. Original geometry, paths,
viewBox, dimensions, circles, fill, stroke width, caps and joins are unchanged.
Classes and accessibility attributes are retained. No SVG optimizer was used.

| File in `icons/` | Original HTML lines | Native default size |
| --- | --- | --- |
| `all-notes.svg` | 25–27 | 16 |
| `trash.svg` | 31–33 | 16 |
| `untagged.svg` | 39–41 | 16 |
| `import.svg` | 46–48 | 16 |
| `settings.svg` | 52–55 | 16 |
| `search.svg` | 65–67 | 14 (12 for find-in-note) |
| `new-note.svg` | 72–75 | 18 |
| `tag.svg` | 98–100 | 14 |
| `preview.svg` | 108–111 | 16 |

Search intentionally retains its filled 16×16 geometry. The other icons retain
their 24×24 geometry with stroke width 2. New note retains both original paths.
The search glyph at HTML lines 88–90 has identical geometry at a 12-pixel size.

## Native integration

Declare `mod icons;` in `src/ui.rs`, use `icons::{Icon, icon}`, and replace the
application asset source with `icons::Assets`. `icon(kind, color, size)` returns
`gpui_kit::AnyElement`, using GPUI's SVG element and native text-color tint.
Original assets are embedded with `include_bytes!` under `draftnote/icons/` and
`draftnote/appicon.{svg,icns}`. Other paths delegate to `gpui_kit::assets::Assets`
so Kit controls keep their own icons. No runtime access to the old app is needed.

The API was checked against installed `gpui-kit 0.9.0`,
`gpui-kit-assets 0.9.0` and `gpui-pre 0.3.11` sources (`AssetSource::load/list`,
`Svg::path`, `Styled::text_color`, and `IntoElement::into_any_element`).
Native compilation/rendering must be verified on the target platform; the
project's native GPUI dependency supports macOS and Windows.

## OriginalGPL scope

The `OriginalGPL` scope of this extraction is precisely the nine SVG glyphs and
the three app-icon files described above, copied or extracted from the original
Draftnote application. They remain part of the GPL-3.0 application;
see `../LICENSE`. This is not a relicensing of original artwork, a claim of new
authorship, or a claim that embedded third-party Kit assets have the same license.
The original application files were read only and are not changed by this work.
