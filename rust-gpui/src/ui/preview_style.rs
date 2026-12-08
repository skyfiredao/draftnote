use gpui_kit::base::text::{CodeHighlightRefinement, LinkDecoration, TextBlockKind, TextViewStyle};
use gpui_kit::{FontWeight, HighlightStyle, StyleRefinement, Styled, px, relative};
use std::sync::{Arc, OnceLock};

use crate::appearance::{Color, Palette};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PreviewMode {
    Markdown,
    CodeNote,
}

impl PreviewMode {
    pub(crate) fn for_filetype(filetype: &str) -> Self {
        if matches!(filetype, "json" | "sh") {
            Self::CodeNote
        } else {
            Self::Markdown
        }
    }
}

fn color(value: Color) -> gpui_kit::Hsla {
    let mut result: gpui_kit::Hsla = gpui_kit::rgb(value.rgb).into();
    result.a = value.alpha;
    result
}

fn css(value: f32) -> gpui_kit::Pixels {
    px((value * 64.).floor() / 64.)
}

fn code_highlight_refinement(dark: bool) -> Arc<CodeHighlightRefinement> {
    static DARK: OnceLock<Arc<CodeHighlightRefinement>> = OnceLock::new();
    static LIGHT: OnceLock<Arc<CodeHighlightRefinement>> = OnceLock::new();
    let slot = if dark { &DARK } else { &LIGHT };
    slot.get_or_init(|| {
        let palette = Palette::for_dark(dark);
        Arc::new(
            move |language: Option<&str>, token: &str, style: &mut HighlightStyle| {
                if language == Some("bash") && token.starts_with("#!") {
                    style.color = Some(color(palette.syntax_var));
                    style.font_style = Some(gpui_kit::FontStyle::Normal);
                    style.font_weight = Some(FontWeight::NORMAL);
                    return;
                }
                if language != Some("json") {
                    return;
                }
                let (ink, weight) = match token {
                    ":" => (palette.syntax_op, FontWeight::NORMAL),
                    "null" => (palette.syntax_key, FontWeight::SEMIBOLD),
                    _ => return,
                };
                style.color = Some(color(ink));
                style.font_weight = Some(weight);
                style.font_style = Some(gpui_kit::FontStyle::Normal);
            },
        )
    })
    .clone()
}

pub(crate) fn preview_style(font_size: f32, dark: bool) -> TextViewStyle {
    preview_style_for_mode(font_size, dark, PreviewMode::Markdown)
}

pub(crate) fn preview_style_for_mode(
    font_size: f32,
    dark: bool,
    mode: PreviewMode,
) -> TextViewStyle {
    let palette = Palette::for_dark(dark);
    let code_frame = StyleRefinement::default()
        .text_size(px(font_size))
        .line_height(relative(1.65))
        .border(px(0.));
    let code_frame = match mode {
        PreviewMode::Markdown => {
            let mut style = code_frame
                .font_family(super::fonts::MONO)
                .py(px(12.))
                .px(px(14.))
                .rounded(px(6.))
                .bg(color(palette.hover))
                .whitespace_nowrap();
            style.overflow.x = Some(gpui_kit::Overflow::Scroll);
            style
        }
        PreviewMode::CodeNote => code_frame
            .font_family(super::fonts::CODE_MONO)
            .pt(px(48.))
            .px(px(32.))
            .pb(px(32.))
            .rounded(px(0.))
            .bg(gpui_kit::transparent_black())
            .whitespace_normal(),
    };
    let style = TextViewStyle::default()
        .with_dark(dark)
        .with_foreground(color(palette.text))
        .with_muted_foreground(color(palette.text_muted))
        .with_link(color(palette.link))
        .with_link_decoration(LinkDecoration::OnHover)
        .with_selection(color(palette.sel_bg))
        .with_border(color(palette.hover))
        .with_code_background(color(palette.hover))
        .with_inline_code(HighlightStyle {
            color: Some(color(palette.text)),
            background_color: Some(color(palette.hover)),
            ..Default::default()
        })
        .with_inline_code_style(
            StyleRefinement::default()
                .font_family(super::fonts::CODE_MONO)
                .text_size(px(font_size * 0.92))
                .px(px(5.))
                .py(px(1.))
                .rounded(px(4.)),
        )
        .with_list_style(StyleRefinement::default().text_color(color(palette.text)))
        .with_code_block(code_frame)
        .with_code_block_highlighting(mode == PreviewMode::CodeNote)
        .with_code_block_language_label(false)
        .with_code_block_content_style(
            StyleRefinement::default()
                .text_size(px(font_size * 0.92))
                .line_height(relative(1.65))
                .font_family(super::fonts::CODE_MONO)
                .p(px(0.))
                .border(px(0.)),
        )
        .with_table(
            StyleRefinement::default()
                .rounded(px(0.))
                .border_color(color(palette.border))
                .bg(gpui_kit::transparent_black()),
        )
        .with_table_cell(
            StyleRefinement::default()
                .px(px(10.))
                .py(px(6.))
                .border_color(color(palette.border)),
        )
        .with_table_head(
            StyleRefinement::default()
                .font_weight(FontWeight::BOLD)
                .bg(gpui_kit::transparent_black()),
        )
        .with_css_block_style(move |kind| {
            let style = StyleRefinement::default();
            match kind {
                TextBlockKind::Heading(level) => {
                    let scale = match level {
                        1 => 1.9,
                        2 => 1.55,
                        3 => 1.3,
                        4 => 1.,
                        5 => 0.83,
                        _ => 0.67,
                    };
                    let size = font_size * scale;
                    style
                        .text_size(px(size))
                        .line_height(css(size * 1.3))
                        .font_weight(FontWeight::BOLD)
                        .mt(css(size * 1.4))
                        .mb(css(size * 0.6))
                }
                TextBlockKind::Paragraph => style.my(css(font_size * 0.6)),
                TextBlockKind::List => style.my(css(font_size)).pl(css(font_size * 1.6)),
                TextBlockKind::Blockquote => style
                    .my(css(font_size * 0.8))
                    .py(css(font_size * 0.2))
                    .pl(css(font_size))
                    .border_l(px(3.))
                    .border_color(color(palette.hover))
                    .text_color(color(palette.text_muted)),
                TextBlockKind::Table => style.my(css(font_size * 0.8)),
                TextBlockKind::HorizontalRule => style.my(css(font_size * 1.4)),
                TextBlockKind::CodeBlock => style.my(if mode == PreviewMode::CodeNote {
                    px(0.)
                } else {
                    css(font_size)
                }),
                TextBlockKind::Custom => style.my(css(font_size)),
            }
        });
    if mode == PreviewMode::CodeNote {
        style.with_code_highlight_refinement(code_highlight_refinement(dark))
    } else {
        style
    }
}
