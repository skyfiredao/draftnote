# Local dependency patch

`gpui-base/` is the published `gpui-base 0.9.0` source, including its original
license. It is local to this independent application; no global Cargo cache is
modified.

The legacy fold entry points in `src/input/base/state.rs` remain available.

- `EditorState::set_folded_line` exposes the existing display-map fold operation
  and notifies the view, gated by the editor's folding setting. Legacy row-fold
  callers can use it without changing the editable buffer.
- `EditorState::display_row_for_offset` clips a UTF-8 byte offset and resolves
  its row through the existing wrapping/folding projection. It positions the
  clickable find ruler by visual rows rather than byte proportions.

The application ruler now uses pixel overview ratios for nonuniform row heights.
An explicit zero `set_gutter_layout` also removes the default code-editor margin
when line numbers are disabled, allowing history diff rows to reach the border.
Owner search boxes use ascent plus the absolute descent; the Apple font metrics
API reports descent as a negative value. GPU comparisons against the original
find scene cover the resulting 26.499px heading match box and overview tick.

Upstream 0.9.0 exposes candidate injection and unfolding but no public fold
setter or byte-offset-to-visual-row query. Remove these extensions when the
operations are available upstream.

## Source-byte folding and native preview

- Byte-fold candidates and folded ranges are opt-in. Projection keeps the source rope and editing history unchanged, supports inline folds and multiline boundary joins, and maps selection, hit testing, UTF-16 input and IME through source offsets. Existing row-fold APIs retain their defaults.
- Source edits that only shift an existing visible projection retain incremental wrapping. An empty closed-fold set shares the source rope. Projection text and inline metrics are installed in one update when visibility changes.
- `TextViewStyle::with_css_block_style` enables fractional native block flow. `with_css_block_width` supplies the actual owner content track so native tables, images and custom blocks are measured at the correct width before document height is published. Callers omitting it retain correction-frame fallback behavior.
- Code frame/content typography, syntax enablement, language labels, resting/hover link decoration and stable-Arc highlight refinement are independently configurable. Defaults are unchanged. CSS-style tables use intrinsic width; inline alignment and task-list first-line spacing preserve source selection.
- `draftnote-test-metrics` exposes deterministic wrapping-work measurements only for the application's `ui-tests`; release dependency verification rejects it.

## Apple system-UI text fallback

`gpui-pre-apple/` is the published `gpui-pre-apple 0.3.11` source with a default-off `system-ui-text-fallback` feature enabled by this application's native build. It substitutes automatically selected Simplified Chinese system-UI display fallback runs with their CGFont-backed text face and reshapes once at the requested size. Explicitly configured font families/fallback lists are not targeted. Metal, shaders, scene ABI and opacity rendering are unchanged. Upstream license and modification notice are retained in that package.

## Native first-line typography and content geometry

The input engine now supports a larger **first logical line**, including every
soft-wrapped continuation. It does not insert tokens, change source bytes, or
paint a second title over the editor. Existing callers retain uniform typography
and projected frame padding unless they opt in.

Persistent `EditorState` APIs (also inherited by the other concrete input states):

- `set_content_padding(Edges<Pixels>, &mut Context<Self>)`: scrollable top/bottom
  insets and text-only left/right insets. Unlike projected `set_editor_paddings`,
  these survive Component's render-time projection and do not inset the gutter.
- `set_body_line_height(Pixels, &mut Context<Self>)`: exact row height, bypassing
  GPUI TextStyle's whole-pixel rounding. Use `px(24.75)` for a 15 px body at 1.65.
- `set_first_line_typography(f32, FontWeight, &mut Context<Self>)`: font-size and
  row-height multiplier plus weight for a nonempty first line. `1.5` and
  `FontWeight::BOLD` yield 22.5 px text / 37.125 px rows at that body size.
- `clear_first_line_typography(&mut Context<Self>)`: restore ordinary first-line
  typography. The caller must clear the override for JSON/Shell/non-Markdown;
  language semantics are intentionally not hard-coded into Base.
- `set_gutter_font_size(Pixels, &mut Context<Self>)`: independent number sizing;
  number glyphs retain the body line box while title rows advance by their full
  larger height. This does not claim measured parity for gutter width/insets.

Read-only seams, available after layout:

- `display_y_for_offset(usize) -> Option<Pixels>`: unscrolled row top including
  the top content inset, with soft wrapping and folding applied.
- `display_row_height(usize) -> Option<Pixels>`.
- `scrollable_content_height() -> Option<Pixels>`: includes insets, configured
  scroll-beyond-last-line space, and the viewport-height floor.
- `overview_ratio_for_offset(usize) -> Option<f32>`: logical wrapped line-block
  midpoint divided by actual scrollable height, matching CodeMirror's
  `lineBlockAt` rather than a row-count fraction (important for short notes).
- `DisplayMap::{display_row_top, display_row_height, display_row_at_y,
  content_height}` accept the resolved body row height and exclude content insets.

The display projection uses a special title prefix followed by ordinary body
rows, so pixel tops/heights and inverse-y remain exact through wrapping/folds
without introducing a general block renderer. Wrapping and painting share the
font/size/weight resolver; title and body native-width caches are separate.
Carets, range/selection/search paths, gutter advances, fold positions, scroll
extents, IME bounds, touch handles, indent guides and page navigation consume
that geometry. Offscreen vertical navigation shapes its target row to retain
preferred pixel x across typography boundaries.

`tests/typography.rs` is a macOS `ui-tests` public-seam suite. It covers exact
sizes/heights, wrapped Unicode point/range roundtrips, resizing, folds including
a wrapped title header, short-document ruler ratios, insets scrolling away,
ordinary Unicode editing/undo, and pixel-based page navigation. Both arbitrary
48/32 px parameter values and the measured original 4 px vertical / 6 px left /
2 px right insets are exercised. These are native engine tests, not Metal image
comparison or a claim that the application's visual parity work is complete.

Limitations: inline-token rows use a separate uniform renderer, so title
typography is safely suspended while tokens are visible (the override is
retained for ordinary text). Mixed title typography with LSP multiline ghost
completions and masked/password input is not covered by this suite. Draftnote's
ordinary Markdown editor does not use either presentation.

## Inactive gutter color and whole-line backgrounds

- `EditorState::set_gutter_foreground(Hsla, &mut Context<Self>)` stores a
  persistent inactive-number override, defaulting to `None`. Active numbers
  still use the projected normal foreground. This does not change the global
  muted foreground used by placeholders and other editor presentations.
- Explicit gutter font sizing enables the available OpenType `tnum` feature,
  preserving other font features and the body font family. Both gutter width
  measurement and number shaping use that same font. Number line boxes remain
  body-height while subsequent logical lines advance past the full title height.
- `RangeDecorationStyle::LineFill` fills every visible logical line touched by
  a nonempty half-open range, including all wrapped continuations. Empty anchors
  color their owning line, including blank lines and EOF; anchors outside the
  document and reversed ranges are still rejected. Ending exactly at the next
  line start does not color that line. Hidden folded lines contribute no quad.
  Unlike glyph-range `Fill`, this also colors the full width of an unterminated
  last line. Existing `Fill`/`Frame` painting and empty-range removal are retained.
- `LineFill` spans from the fixed text origin (after gutter and left content
  inset) to the text viewport's right edge. Quads are vertically clipped to the
  viewport and painted below glyph-specific backgrounds and selections. They
  do not shift horizontally with the glyphs during horizontal scrolling.

Read-only last-paint inspection seams, using existing public GPUI types:

- `gutter_number_layout(buffer_line: usize) -> Option<(Bounds<Pixels>, Hsla)>`
  returns the actual number line box and shaped color; hidden/unlaid-out lines
  return `None`.
- `line_fill_layout() -> &[(Bounds<Pixels>, Hsla)]` returns the visible quads
  actually supplied to the paint pass, in owner/decoration/line order.

The macOS public-seam typography suite tests both extensions through those
last-paint snapshots, including persistence across Component re-projection,
active/inactive color changes, wrapped title geometry, fold exclusion, viewport
clipping, blank/EOF anchors, unterminated last lines, half-open endpoints, and
style-specific edit tracking. Gutter width/inset policy is unchanged: Base still
reserves at least three digits, uses its existing right margin, and adds a fold
slot when folding is enabled. No claim is made that this matches the measured
33.234375 px original gutter; GPU comparison must settle that separate policy.

## Opt-in measured gutter column, border, and active-number color

`EditorState::set_gutter_layout(min_number_width: Pixels, left_padding: Pixels,
right_padding: Pixels, trailing_padding: Pixels, border_width: Pixels,
cx: &mut Context<Self>)` adds a persistent optional layout override. No new type
needs to be re-exported by Component. The default remains `None`, retaining the
legacy three-digit reserve, six-pixel right margin, no border, and separate fold
slot. Non-finite or negative layout values leave the override unchanged.

With an override, the number column uses the actual logical line-count digit
count and measures that many tabular `9` glyphs in the resolved gutter font:

```
column = max(min_number_width, measured_digits + left_padding + right_padding)
gutter = decoration_strip + column + fold_slot + trailing_padding + border_width
```

The minimum includes the number column's left/right padding. Numbers are shaped
without leading spaces, using their actual byte lengths, and right-aligned to
`column_right - right_padding`. Configured numbering does not inherit the legacy
seven-digit display cap. Folding retains a separate 18 px slot after the number
column; the existing decoration strip remains before it. Scrollbar placement and
fold-icon positions account for the configured tail/border rather than assuming
the legacy six-pixel margin.

The reference values are `set_gutter_layout(px(20.), px(5.), px(3.), px(8.),
px(1.), cx)`. For twelve lines this yields `max(20, width("99") + 8) + 9`, without
a fold slot. The native font measurement is authoritative; the implementation
does not hard-code the browser's 16.234375 px glyph width or 33.234375 px total.
The gutter background remains the projected gutter background, while its outer
border uses `InputEditorStyle.border`. Border edges snap to the window's device
pixel grid and span the gutter viewport rather than just its content rows.

`EditorState::set_gutter_active_foreground(Hsla, &mut Context<Self>)` independently
overrides the active number color, defaulting to `None` (normal foreground).
Applications without an active-number highlight plugin can set this and
`set_gutter_foreground` to the same gutter-text color. Neither changes global
normal/muted foregrounds. `gutter_border_layout() -> Option<(Bounds<Pixels>,
Hsla)>` reports the border actually submitted by the last paint; it returns
`None` for legacy layout, hidden numbers, or a zero/device-subpixel border that
snaps away.

The typography suite now has fourteen macOS public-seam tests: the prior twelve
regressions plus measured column/minimum sizing, number right alignment,
projection persistence, border bounds/color, independent fold-slot width, legacy
default width, and independent/equalized active/inactive number colors.

## Persistent owner highlight-style resolver

`EditorState::set_highlight_style_resolver(Arc<dyn HighlightStyleResolver>,
&mut Context<Self>)` installs a separate optional owner override, defaulting to
`None`. `clear_highlight_style_resolver(&mut Context<Self>)` restores the latest
projected resolver. The existing public resolver trait is already re-exported
by Component, so no additional dependency or public wrapper type is needed.

The override is reapplied after `set_editor_style` and after render-time palette
resolution. The projected style is retained independently, never overwritten by
the owner resolver, so clearing cannot accidentally restore an older owner
override. Only `highlight_styles` is replaced: normal/muted foregrounds,
selection, gutter colors, and other projected fields are unchanged. No required
fields are added to `InputEditorStyle`.

These setters notify for repaint without replacing the highlighter, setting its
pending-update flag, reparsing an AST, changing TreeSitter queries/captures, or
modifying a global registry/cache. The current incremental highlighter consumes
the owner resolver through its existing semantic-name-to-`HighlightStyle` seam.
An application resolver can therefore return a real GPUI `underline` while
continuing to use Component's parser and captures.

The fifteenth macOS public-seam typography test uses the real Markdown
highlighter and an underline-producing owner resolver. It verifies repeated
explicit/default style projection plus Component redraws continue to use that
resolver, clearing stops its use on subsequent redraws, and the normal gutter
foreground remains unchanged. Application query augmentation and final GPU
underline/span parity are deliberately left to the application.
