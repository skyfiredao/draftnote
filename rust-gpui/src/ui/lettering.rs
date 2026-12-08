use std::sync::Arc;

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, FontWeight, Half, Hsla, IntoElement, LineLayout, ShapedLine, Styled, TextAlign,
    TextRun, Window, canvas, fill, font, point, px,
};

fn shape(
    text: &'static str,
    size: f32,
    weight: FontWeight,
    tracking: f32,
    foreground: Hsla,
    window: &Window,
) -> ShapedLine {
    let mut font = font(super::fonts::UI);
    font.weight = weight;
    let mut line = window.text_system().shape_line(
        text.into(),
        px(size),
        &[TextRun {
            len: text.len(),
            font,
            color: foreground,
            background_color: None,
            underline: None,
            strikethrough: None,
        }],
        None,
    );
    let mut runs = line.runs.clone();
    for run in &mut runs {
        for glyph in &mut run.glyphs {
            let preceding = text
                .char_indices()
                .take_while(|(index, _)| *index < glyph.index)
                .count();
            glyph.position.x += px(tracking * preceding as f32);
        }
    }
    *line = Arc::new(LineLayout {
        font_size: line.font_size,
        width: line.width + px(tracking * text.chars().count() as f32),
        ascent: line.ascent,
        descent: line.descent,
        len: line.len(),
        runs,
    });
    line
}

pub(super) fn label(
    text: &'static str,
    size: f32,
    tracking: f32,
    height: f32,
    foreground: Hsla,
    window: &Window,
) -> AnyElement {
    let line = shape(text, size, FontWeight::BOLD, tracking, foreground, window);
    let width = line.width;
    let content = canvas(
        |_, _, _| {},
        move |bounds, _, window, cx| {
            if let Err(error) =
                line.paint(bounds.origin, px(height), TextAlign::Left, None, window, cx)
            {
                eprintln!("Native label: {error}");
            }
        },
    )
    .w(width)
    .h(px(height))
    .flex_shrink_0();
    gpui_kit::div()
        .id(text)
        .role(gpui_kit::Role::Label)
        .aria_label(text)
        .w(width)
        .h(px(height))
        .flex_shrink_0()
        .child(content)
        .into_any_element()
}

pub(super) fn logo(background: Hsla, window: &Window) -> AnyElement {
    let line = shape(
        "DN",
        10.56,
        FontWeight::EXTRA_BOLD,
        -0.96,
        gpui_kit::white(),
        window,
    );
    canvas(
        |_, _, _| {},
        move |bounds, _, window, cx| {
            let circle = gpui_kit::Bounds::new(
                bounds.origin + point(px(0.96), px(0.96)),
                gpui_kit::size(px(22.08), px(22.08)),
            );
            window.paint_quad(fill(circle, background).corner_radii(px(11.04)));
            let origin = bounds.origin
                + point(
                    px(11.75) - (line.width + px(0.96)).half(),
                    px(17.34) - line.ascent,
                );
            if let Err(error) = line.paint(
                origin,
                line.ascent + line.descent,
                TextAlign::Left,
                None,
                window,
                cx,
            ) {
                eprintln!("Native logo: {error}");
            }
        },
    )
    .w(px(24.))
    .h(px(24.))
    .flex_shrink_0()
    .into_any_element()
}
