use std::sync::{Arc, OnceLock};
use std::time::Duration;

use gpui_kit::component::highlighter::{LanguageRegistry, SyntaxColors};
use gpui_kit::component::input::CursorBlink;
use gpui_kit::component::input::HighlightStyleResolver;
use gpui_kit::component::{Theme, ThemeMode};
use gpui_kit::{App, Hsla, Window, px};
use serde_json::json;

use crate::appearance::{Color, Palette, metrics};

static MARKDOWN_QUERIES: OnceLock<Result<(), String>> = OnceLock::new();
static SHELL_QUERIES: OnceLock<Result<(), String>> = OnceLock::new();
static SHELL_PREVIEW_QUERIES: OnceLock<Result<(), String>> = OnceLock::new();

pub(super) const SHELL_EDITOR_LANGUAGE: &str = "draftnote-shell-editor";

struct ShellStyles {
    palette: Palette,
}

impl HighlightStyleResolver for ShellStyles {
    fn style(&self, name: &str) -> Option<gpui_kit::HighlightStyle> {
        let p = self.palette;
        let mut style = gpui_kit::HighlightStyle {
            font_style: Some(gpui_kit::FontStyle::Normal),
            font_weight: Some(gpui_kit::FontWeight::NORMAL),
            ..Default::default()
        };
        let ink = match name {
            "shebang"
            | "command"
            | "operator"
            | "function"
            | "embedded"
            | "punctuation"
            | "punctuation.bracket"
            | "punctuation.delimiter" => p.text,
            "legacy_operator" => p.syntax_op,
            "constant" | "attribute" => p.syntax_prop,
            "variable" | "property" => p.syntax_var,
            "number" => p.syntax_number,
            "keyword" => {
                style.font_weight = Some(gpui_kit::FontWeight::SEMIBOLD);
                p.syntax_key
            }
            "string" | "string.escape" => p.syntax_string,
            "comment" => {
                style.font_style = Some(gpui_kit::FontStyle::Italic);
                p.syntax_comment
            }
            _ => return None,
        };
        style.color = Some(color(ink));
        Some(style)
    }
}

pub(super) fn shell_styles(dark: bool) -> Result<Arc<dyn HighlightStyleResolver>, String> {
    SHELL_QUERIES
        .get_or_init(|| {
            let registry = LanguageRegistry::singleton();
            let mut shell = registry
                .language("bash")
                .ok_or_else(|| "Shell grammar is unavailable".to_string())?;
            shell.highlights = super::shell_syntax::editor_queries(&shell.highlights).into();
            shell.name = SHELL_EDITOR_LANGUAGE.into();
            registry.register(SHELL_EDITOR_LANGUAGE, &shell);
            Ok(())
        })
        .clone()?;
    Ok(Arc::new(ShellStyles {
        palette: Palette::for_dark(dark),
    }))
}

fn install_markdown_queries() -> Result<(), String> {
    MARKDOWN_QUERIES.get_or_init(|| {
        let registry=LanguageRegistry::singleton();
        let mut block=registry.language("markdown").ok_or_else(||"Markdown grammar is unavailable".to_string())?;
        let mut inline=registry.language("markdown_inline").ok_or_else(||"Inline Markdown grammar is unavailable".to_string())?;
        block.highlights=format!("{}\n(atx_heading) @title\n(setext_heading) @title\n",block.highlights).into();
        inline.highlights=format!("((inline_link) @link_text (#set! highlight.allow-overlap))\n((full_reference_link) @link_text (#set! highlight.allow-overlap))\n((collapsed_reference_link) @link_text (#set! highlight.allow-overlap))\n((shortcut_link) @link_text (#set! highlight.allow-overlap))\n{}\n((inline_link [\"[\" \"]\" \"(\" \")\"] @punctuation.bracket) (#set! highlight.allow-overlap))\n((full_reference_link [\"[\" \"]\"] @punctuation.bracket) (#set! highlight.allow-overlap))\n((collapsed_reference_link [\"[\" \"]\"] @punctuation.bracket) (#set! highlight.allow-overlap))\n",inline.highlights).into();
        registry.register("markdown",&block);
        registry.register("markdown_inline",&inline);
        Ok(())
    }).clone()
}

struct MarkdownStyles {
    palette: Palette,
}

impl HighlightStyleResolver for MarkdownStyles {
    fn style(&self, name: &str) -> Option<gpui_kit::HighlightStyle> {
        let p = self.palette;
        let marker = Color::rgb(0x404740);
        let mut style = gpui_kit::HighlightStyle::default();
        match name {
            "title" => {
                style.color = Some(color(p.text));
                style.font_weight = Some(gpui_kit::FontWeight::BOLD);
                style.underline = Some(gpui_kit::UnderlineStyle {
                    thickness: px(1.),
                    color: None,
                    wavy: false,
                });
            }
            "link_text" => {
                style.color = Some(color(p.text));
                style.underline = Some(gpui_kit::UnderlineStyle {
                    thickness: px(1.),
                    color: None,
                    wavy: false,
                });
            }
            "link_uri" => {
                style.color = Some(color(Color::rgb(0x221199)));
                style.underline = Some(gpui_kit::UnderlineStyle {
                    thickness: px(1.),
                    color: None,
                    wavy: false,
                });
            }
            "emphasis" => {
                style.color = Some(color(p.text));
                style.font_style = Some(gpui_kit::FontStyle::Italic);
            }
            "emphasis.strong" => {
                style.color = Some(color(p.text));
                style.font_weight = Some(gpui_kit::FontWeight::BOLD);
            }
            "punctuation"
            | "punctuation.bracket"
            | "punctuation.delimiter"
            | "punctuation.list_marker"
            | "punctuation.special" => style.color = Some(color(marker)),
            "text.code.span" | "text.literal" | "string" | "string.escape" => {
                style.color = Some(color(p.text))
            }
            _ => return None,
        }
        Some(style)
    }
}

pub(super) fn markdown_styles(dark: bool) -> Result<Arc<dyn HighlightStyleResolver>, String> {
    install_markdown_queries()?;
    Ok(Arc::new(MarkdownStyles {
        palette: Palette::for_dark(dark),
    }))
}

pub(super) fn color(value: Color) -> Hsla {
    let mut result: Hsla = gpui_kit::rgb(value.rgb).into();
    result.a = value.alpha;
    result
}

pub(super) fn apply_theme(
    dark: bool,
    window: Option<&mut Window>,
    cx: &mut App,
) -> Result<(), String> {
    drop(shell_styles(dark)?);
    SHELL_PREVIEW_QUERIES
        .get_or_init(|| {
            let registry = LanguageRegistry::singleton();
            let mut shell = registry
                .language("bash")
                .ok_or_else(|| "Shell grammar is unavailable".to_string())?;
            shell.highlights = super::shell_syntax::preview_queries(&shell.highlights).into();
            registry.register("bash", &shell);
            Ok(())
        })
        .clone()?;
    let p = Palette::for_dark(dark);
    Theme::change(
        if dark {
            ThemeMode::Dark
        } else {
            ThemeMode::Light
        },
        window,
        cx,
    );
    Theme::update(cx, |theme| {
        theme.font_family = super::fonts::UI.into();
        theme.font_size = px(metrics::UI_FONT_SIZE);
        theme.mono_font_family = super::fonts::MONO.into();
        theme.mono_font_size = px(13.);
        theme.radius = px(6.);
        theme.radius_lg = px(10.);
        theme.focus_ring = false;
        theme.cursor_blink = CursorBlink::blinking(Duration::from_millis(530));
        let c = &mut theme.colors;
        c.background = color(p.bg);
        c.foreground = color(p.text);
        c.border = color(p.border);
        c.input = color(p.border);
        c.muted = color(p.hover);
        c.muted_foreground = color(p.text_muted);
        c.accent = color(p.hover);
        c.accent_foreground = color(p.text);
        c.primary = color(p.nav_icon_accent);
        c.primary_foreground = color(p.list_selected_text);
        c.primary_active = color(p.nav_icon_accent);
        c.primary_hover = color(p.nav_icon_accent);
        c.button = color(Color::rgba(0, 0.));
        c.button_foreground = color(p.text);
        c.button_hover = color(p.hover);
        c.button_active = color(p.hover);
        c.button_primary = color(p.sel_bg);
        c.button_primary_foreground = color(p.sel_text);
        c.button_primary_hover = color(p.sel_bg);
        c.button_primary_active = color(p.sel_bg);
        c.caret = color(p.caret);
        c.selection = color(p.sel_bg);
        c.danger = color(p.danger);
        c.danger_foreground = color(p.list_selected_text);
        c.link = color(p.link);
        c.link_hover = color(p.link);
        c.link_active = color(p.link);
        c.list = color(p.list_bg);
        c.list_active = color(p.list_selected);
        c.list_active_border = color(Color::rgba(0, 0.));
        c.list_even = color(p.list_stripe_b);
        c.list_head = color(p.list_bg);
        c.list_hover = color(p.hover);
        c.popover = color(p.menu_bg);
        c.popover_foreground = color(p.menu_fg);
        c.sidebar = color(p.nav_bg);
        c.sidebar_foreground = color(p.text);
        c.sidebar_border = color(p.border);
        c.sidebar_accent = color(p.hover);
        c.sidebar_accent_foreground = color(p.text);
        c.sidebar_primary = color(p.nav_icon_accent);
        c.sidebar_primary_foreground = color(p.list_selected_text);
        c.ring = color(p.icon);
        c.scrollbar = color(p.editor_bg);
        c.scrollbar_thumb = color(Color::rgb(if dark { 0x8a8a8a } else { 0x6a6a6a }));
        c.scrollbar_thumb_hover = color(Color::rgb(if dark { 0xa8a8a8 } else { 0x4a4a4a }));
        let mut highlight = theme.highlight_theme.as_ref().clone();
        highlight.name = format!("DraftNote desktop {}", if dark { "dark" } else { "light" });
        highlight.style.editor_background = Some(color(p.editor_bg));
        highlight.style.editor_foreground = Some(color(p.text));
        highlight.style.editor_gutter_background = Some(color(p.gutter_bg));
        highlight.style.editor_line_number = Some(color(p.gutter_text));
        highlight.style.editor_active_line_number = Some(color(p.text));
        highlight.style.editor_active_line = None;
        highlight.style.editor_invisible = None;
        theme.highlight_theme = Arc::new(highlight);
    });
    apply_editor_syntax(dark, "md", cx)
}

pub(super) fn apply_editor_syntax(dark: bool, mode: &str, cx: &mut App) -> Result<(), String> {
    let p = Palette::for_dark(dark);
    let ink = |value: Color| json!({"color":color(value)});
    let syntax = if ["", "md", "markdown"].contains(&mode) {
        let marker = ink(Color::rgb(0x404740));
        json!({
            "title":{"color":color(p.text),"font_weight":700},
            "emphasis":{"color":color(p.text),"font_style":"italic"},
            "emphasis.strong":{"color":color(p.text),"font_weight":700},
            "punctuation":marker,"punctuation.special":marker,
            "punctuation.delimiter":marker,"punctuation.list_marker":marker,
            "punctuation.bracket":marker,
            "link_text":ink(p.text),"link_uri":ink(Color::rgb(0x221199)),
            "text.code.span":ink(p.text),"text.literal":ink(p.text),
            "string":ink(p.text),"string.escape":ink(p.text),
            "comment":ink(p.text_muted)
        })
    } else {
        let comment = json!({"color":color(p.syntax_comment),"font_style":"italic"});
        json!({
            "attribute":ink(p.syntax_prop),"boolean":ink(p.syntax_number),
            "comment":comment,"comment.doc":comment,"constant":ink(if mode == "json" { p.syntax_number } else { p.syntax_prop }),
            "constructor":ink(p.syntax_func),"function":ink(p.syntax_func),
            "keyword":{"color":color(p.syntax_key),"font_weight":600},
            "number":ink(p.syntax_number),"operator":ink(p.syntax_op),
            "property":ink(p.syntax_prop),"punctuation":ink(p.syntax_punct),
            "punctuation.bracket":ink(p.syntax_punct),"punctuation.delimiter":ink(p.syntax_punct),
            "punctuation.special":ink(p.syntax_punct),"string":ink(p.syntax_string),
            "string.escape":ink(p.syntax_string),"string.regex":ink(p.syntax_string),
            "string.special":ink(p.syntax_string),"string.special.symbol":ink(p.syntax_string),
            "tag":ink(p.syntax_prop),"type":ink(p.syntax_func),
            "variable":ink(p.syntax_var),"variable.special":ink(p.syntax_var)
        })
    };
    let syntax: SyntaxColors =
        serde_json::from_value(syntax).map_err(|error| format!("Native syntax theme: {error}"))?;
    Theme::update(cx, move |theme| {
        let mut highlight = theme.highlight_theme.as_ref().clone();
        highlight.style.syntax = syntax;
        theme.highlight_theme = Arc::new(highlight);
    });
    Ok(())
}
