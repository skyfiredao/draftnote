use gpui::{App, Pixels, Point, ShapedLine, SharedString, TextAlign, Window, point, px};
use std::ops::Range;

pub(crate) struct InlineFragment {
    pub(crate) range: Range<usize>,
    pub(crate) x: Pixels,
    pub(crate) width: Pixels,
    pub(crate) text: Option<ShapedLine>,
    pub(crate) folded: bool,
}

pub(crate) struct InputLine {
    pub(crate) len: usize,
    pub(crate) width: Pixels,
    pub(crate) text: SharedString,
    content: Content,
    precise_indices: bool,
}

#[allow(clippy::large_enum_variant)]
enum Content {
    Text(ShapedLine),
    Inline(Vec<InlineFragment>),
}
impl From<ShapedLine> for InputLine {
    fn from(line: ShapedLine) -> Self {
        Self {
            len: line.len,
            width: line.width,
            text: line.text.clone(),
            content: Content::Text(line),
            precise_indices: false,
        }
    }
}
impl InputLine {
    pub(crate) fn font_id_for_index(&self, index: usize) -> Option<gpui::FontId> {
        match &self.content {
            Content::Text(line) => line.font_id_for_index(index),
            Content::Inline(fragments) => fragments
                .iter()
                .find(|fragment| fragment.range.contains(&index))
                .filter(|fragment| !fragment.folded)
                .and_then(|fragment| {
                    fragment
                        .text
                        .as_ref()
                        .and_then(|line| line.font_id_for_index(index - fragment.range.start))
                }),
        }
    }

    pub(crate) fn inline(text: SharedString, fragments: Vec<InlineFragment>) -> Self {
        let width = fragments.last().map_or(px(0.), |f| f.x + f.width);
        Self {
            len: text.len(),
            text,
            width,
            content: Content::Inline(fragments),
            precise_indices: false,
        }
    }

    pub(crate) fn projected(text: SharedString, fragments: Vec<InlineFragment>) -> Self {
        let mut line = Self::inline(text, fragments);
        line.precise_indices = true;
        line
    }
    pub(crate) fn x_for_index(&self, ix: usize) -> Pixels {
        match &self.content {
            Content::Text(line) => line.x_for_index(ix),
            Content::Inline(fragments) => {
                for f in fragments {
                    if ix < f.range.end {
                        if f.folded {
                            return f.x + if ix <= f.range.start { px(0.) } else { f.width };
                        }
                        return f.x
                            + f.text.as_ref().map_or(
                                if ix <= f.range.start { px(0.) } else { f.width },
                                |line| line.x_for_index(ix.saturating_sub(f.range.start)),
                            );
                    }
                }
                self.width
            }
        }
    }
    pub(crate) fn closest_index_for_x(&self, x: Pixels) -> usize {
        match &self.content {
            Content::Text(line) => {
                let mut closest = 0;
                let mut distance = x.abs();
                for run in line.runs.iter() {
                    for glyph in &run.glyphs {
                        let delta = (glyph.position.x - x).abs();
                        if delta < distance {
                            closest = glyph.index;
                            distance = delta;
                        }
                    }
                }
                if (line.width - x).abs() < distance {
                    line.len
                } else {
                    closest
                }
            }
            Content::Inline(fragments) => {
                for f in fragments {
                    if x <= f.x + f.width {
                        if f.folded {
                            return if x - f.x < f.width / 2. {
                                f.range.start
                            } else {
                                f.range.end
                            };
                        }
                        return f.text.as_ref().map_or(
                            if x - f.x < f.width / 2. {
                                f.range.start
                            } else {
                                f.range.end
                            },
                            |line| {
                                f.range.start
                                    + if self.precise_indices {
                                        Self::from(line.clone()).closest_index_for_x(x - f.x)
                                    } else {
                                        line.closest_index_for_x(x - f.x)
                                    }
                            },
                        );
                    }
                }
                self.len
            }
        }
    }
    pub(crate) fn index_for_x(&self, x: Pixels) -> Option<usize> {
        match &self.content {
            Content::Text(line) => line.index_for_x(x),
            Content::Inline(_) => {
                (x >= px(0.) && x <= self.width).then(|| self.closest_index_for_x(x))
            }
        }
    }
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn paint(
        &self,
        pos: Point<Pixels>,
        height: Pixels,
        align: TextAlign,
        width: Option<Pixels>,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.paint_pass(pos, height, align, width, false, window, cx);
    }
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn paint_background(
        &self,
        pos: Point<Pixels>,
        height: Pixels,
        align: TextAlign,
        width: Option<Pixels>,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.paint_pass(pos, height, align, width, true, window, cx);
    }
    #[allow(clippy::too_many_arguments)]
    fn paint_pass(
        &self,
        pos: Point<Pixels>,
        height: Pixels,
        align: TextAlign,
        width: Option<Pixels>,
        background: bool,
        window: &mut Window,
        cx: &mut App,
    ) {
        let paint = |line: &ShapedLine, pos, align, width, window: &mut Window, cx: &mut App| {
            if background {
                let _ = line.paint_background(pos, height, align, width, window, cx);
            } else {
                let _ = line.paint(pos, height, align, width, window, cx);
            }
        };
        match &self.content {
            Content::Text(line) => paint(line, pos, align, width, window, cx),
            Content::Inline(fragments) => {
                let remaining = (width.unwrap_or(self.width) - self.width).max(px(0.));
                let offset = match align {
                    TextAlign::Right => remaining,
                    TextAlign::Center => remaining / 2.,
                    _ => px(0.),
                };
                for f in fragments {
                    if let Some(line) = &f.text {
                        if f.folded {
                            let id = line.font_id_for_index(0);
                            let size = line.font_size;
                            let text_height = id.map_or(size, |id| {
                                window.text_system().ascent(id, size)
                                    + window.text_system().descent(id, size).abs()
                            });
                            let top = (height - text_height - px(2.)) / 2.;
                            let origin = pos + point(offset + f.x + px(1.), top);
                            if background {
                                let outer = gpui::Bounds::new(
                                    origin,
                                    gpui::size(f.width - px(2.), text_height + px(2.)),
                                );
                                window.paint_quad(
                                    gpui::fill(outer, gpui::rgb(0xdddddd)).corner_radii(px(3.)),
                                );
                                window.paint_quad(
                                    gpui::fill(
                                        gpui::Bounds::new(
                                            origin + point(px(1.), px(1.)),
                                            gpui::size(f.width - px(4.), text_height),
                                        ),
                                        gpui::rgb(0xeeeeee),
                                    )
                                    .corner_radii(px(2.)),
                                );
                            } else {
                                let _ = line.paint(
                                    origin + point(px(2.), px(1.)),
                                    text_height,
                                    TextAlign::Left,
                                    None,
                                    window,
                                    cx,
                                );
                            }
                            continue;
                        }
                        paint(
                            line,
                            pos + point(offset + f.x, px(0.)),
                            TextAlign::Left,
                            None,
                            window,
                            cx,
                        );
                    }
                }
            }
        }
    }
}
