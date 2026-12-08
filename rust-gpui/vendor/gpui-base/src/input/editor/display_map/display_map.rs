use std::ops::Range;

use gpui::{App, Font, Pixels};
use ropey::Rope;

use super::fold_map::FoldMap;
use super::folding::FoldRange;
pub use super::text_wrapper::WrappingIndent;
use super::text_wrapper::{LineItem, WrapDisplayPoint};
use super::wrap_map::WrapMap;
use super::{BufferPoint, DisplayPoint};
use crate::input::Point as TreeSitterPoint;
use crate::input::display_map::WrapPoint;
use crate::input::rope_ext::RopeExt as _;

pub struct DisplayMap {
    wrap_map: WrapMap,
    fold_map: FoldMap,
    byte_projection: Option<super::byte_projection::ByteProjection>,
    byte_fold_width: Pixels,
}

impl DisplayMap {
    pub(crate) fn set_first_line_typography(
        &mut self,
        typography: Option<(f32, gpui::FontWeight)>,
        cx: &mut App,
    ) {
        self.wrap_map.set_first_line_typography(typography, cx);
        self.rebuild_fold_projection();
    }

    pub(crate) fn line_typography(&self, buffer_line: usize) -> (Font, Pixels, f32) {
        self.wrap_map.wrapper().line_typography(buffer_line)
    }

    fn title_rows(&self) -> usize {
        if self.line_typography(0).2 == 1. {
            return 0;
        }

        self.wrap_map.buffer_line_to_wrap_row_range(0).len()
    }

    pub fn display_row_top(&self, row: usize, body_height: Pixels) -> Pixels {
        let row = row.min(self.display_row_count());
        body_height * row
            + body_height * (self.line_typography(0).2 - 1.) * row.min(self.title_rows())
    }

    pub fn display_row_height(&self, row: usize, body_height: Pixels) -> Pixels {
        if row < self.title_rows() {
            body_height * self.line_typography(0).2
        } else {
            body_height
        }
    }

    pub fn display_row_at_y(&self, y: Pixels, body_height: Pixels) -> usize {
        let title_rows = self.title_rows();
        let title_height = body_height * self.line_typography(0).2;
        let prefix = title_height * title_rows;
        let row = if y < prefix {
            (y.max(gpui::px(0.)) / title_height).floor() as usize
        } else {
            title_rows + ((y - prefix) / body_height).floor() as usize
        };
        row.min(self.display_row_count().saturating_sub(1))
    }

    pub fn content_height(&self, body_height: Pixels) -> Pixels {
        self.display_row_top(self.display_row_count(), body_height)
    }

    pub fn new(font: Font, font_size: Pixels, wrap_width: Option<Pixels>) -> Self {
        Self {
            wrap_map: WrapMap::new(font, font_size, wrap_width),
            fold_map: FoldMap::new(),
            byte_projection: None,
            byte_fold_width: gpui::px(0.),
        }
    }

    pub fn buffer_pos_to_display_pos(&self, pos: BufferPoint) -> DisplayPoint {
        if let Some(projection) = &self.byte_projection {
            let offset = projection.source.line_start_offset(pos.line) + pos.col;
            let point = self.offset_to_wrap_display_point(offset);
            return DisplayPoint::new(point.row, point.column);
        }
        let wrap_pos = self.wrap_map.buffer_pos_to_wrap_pos(pos);

        if let Some(display_row) = self.fold_map.wrap_row_to_display_row(wrap_pos.row) {
            DisplayPoint::new(display_row, wrap_pos.col)
        } else {
            let display_row = self.fold_map.nearest_visible_display_row(wrap_pos.row);
            DisplayPoint::new(display_row, 0)
        }
    }

    pub fn display_pos_to_buffer_pos(&self, pos: DisplayPoint) -> BufferPoint {
        if let Some(projection) = &self.byte_projection {
            let offset = self.display_row_column_to_offset(pos.row, pos.col);
            let point = projection.source.offset_to_point(offset);
            return BufferPoint::new(point.row, point.column);
        }
        let wrap_row = self.fold_map.display_row_to_wrap_row(pos.row).unwrap_or(0);

        let wrap_pos = WrapPoint::new(wrap_row, pos.col);
        self.wrap_map.wrap_pos_to_buffer_pos(wrap_pos)
    }

    #[inline]
    pub fn display_row_count(&self) -> usize {
        self.fold_map.display_row_count()
    }

    pub fn display_row_to_buffer_line(&self, display_row: usize) -> usize {
        let wrap_row = self
            .fold_map
            .display_row_to_wrap_row(display_row)
            .unwrap_or(0);

        let line = self.wrap_map.wrap_row_to_buffer_line(wrap_row);
        self.byte_projection
            .as_ref()
            .map_or(line, |projection| projection.source_line(line))
    }

    pub fn buffer_line_to_display_row_range(&self, line: usize) -> Option<Range<usize>> {
        let line = if let Some(projection) = &self.byte_projection {
            let projected = projection.projected_line(line);
            if projection.source_line(projected) != line {
                return None;
            }
            projected
        } else {
            line
        };
        let wrap_row_range = self.wrap_map.buffer_line_to_wrap_row_range(line);

        let mut first_display_row = None;
        let mut last_display_row = None;

        for wrap_row in wrap_row_range {
            if let Some(display_row) = self.fold_map.wrap_row_to_display_row(wrap_row) {
                if first_display_row.is_none() {
                    first_display_row = Some(display_row);
                }
                last_display_row = Some(display_row);
            }
        }

        if let (Some(start), Some(end)) = (first_display_row, last_display_row) {
            Some(start..end + 1)
        } else {
            None
        }
    }

    #[inline]
    pub fn is_buffer_line_hidden(&self, line: usize) -> bool {
        self.buffer_line_to_display_row_range(line).is_none()
    }

    pub fn buffer_line_to_display_row(&self, line: usize) -> usize {
        match self.buffer_line_to_display_row_range(line) {
            Some(range) => range.start,
            None => {
                let wrap_row = self.wrap_map.buffer_line_to_first_wrap_row(line);
                self.fold_map.nearest_visible_display_row(wrap_row)
            }
        }
    }

    pub fn set_fold_candidates(&mut self, candidates: Vec<FoldRange>) {
        self.fold_map.set_candidates(candidates);
        self.rebuild_fold_projection();
    }

    pub fn set_folded(&mut self, start_line: usize, folded: bool) {
        self.fold_map.set_folded(start_line, folded);
        self.rebuild_fold_projection();
    }

    pub fn toggle_fold(&mut self, start_line: usize) {
        self.fold_map.toggle_fold(start_line);
        self.rebuild_fold_projection();
    }

    #[inline]
    pub fn is_folded_at(&self, start_line: usize) -> bool {
        if let Some(projection) = &self.byte_projection {
            return projection
                .folded
                .iter()
                .any(|range| projection.source.offset_to_point(range.start).row == start_line);
        }
        self.fold_map.is_folded_at(start_line)
    }

    #[inline]
    pub fn is_fold_candidate(&self, start_line: usize) -> bool {
        if let Some(projection) = &self.byte_projection {
            return projection
                .candidates
                .iter()
                .any(|range| projection.source.offset_to_point(range.start).row == start_line);
        }
        self.fold_map.is_fold_candidate(start_line)
    }

    #[inline]
    pub fn folded_ranges(&self) -> &[FoldRange] {
        self.fold_map.folded_ranges()
    }

    pub fn clear_folds(&mut self) {
        self.fold_map.clear_folds();
        self.rebuild_fold_projection();
    }

    pub fn adjust_folds_for_edit(&mut self, old_text: &Rope, range: &Range<usize>, new_text: &str) {
        if let Some(projection) = &mut self.byte_projection {
            projection.adjust(range, new_text);
        }
        if self.fold_map.folded_ranges().is_empty() && self.fold_map.fold_candidates().is_empty() {
            return;
        }

        let edit_start_line = old_text.offset_to_point(range.start).row;
        let edit_end_line = old_text.offset_to_point(range.end.min(old_text.len())).row;

        let old_lines_in_range = edit_end_line.saturating_sub(edit_start_line);
        let new_lines_in_range = new_text.chars().filter(|c| *c == '\n').count();
        let line_delta = new_lines_in_range as isize - old_lines_in_range as isize;

        self.fold_map
            .adjust_folds_for_edit(edit_start_line, edit_end_line, line_delta);
    }

    pub fn update_fold_candidates_for_edit(
        &mut self,
        extract_fold_ranges: impl FnOnce(Range<usize>, &Rope) -> Vec<FoldRange>,
        edit_byte_range: Range<usize>,
        new_text: &Rope,
    ) {
        let new_start_line = new_text.offset_to_point(edit_byte_range.start).row;
        let new_end_line = new_text
            .offset_to_point(edit_byte_range.end.min(new_text.len()))
            .row;

        let new_candidates = extract_fold_ranges(edit_byte_range, new_text);
        self.fold_map
            .merge_candidates_for_edit(new_start_line, new_end_line, new_candidates);
    }

    pub fn on_text_changed(
        &mut self,
        changed_text: &Rope,
        range: &Range<usize>,
        new_text: &Rope,
        cx: &mut App,
    ) {
        if let Some(projection) = &mut self.byte_projection {
            let shift = new_text.len() as isize - range.len() as isize;
            let shifted: Option<Vec<_>> = projection
                .visible
                .iter()
                .map(|fold| {
                    if fold.start < range.end && range.start < fold.end
                        || range.is_empty() && fold.start < range.start && range.start < fold.end
                    {
                        return None;
                    }
                    if fold.start >= range.end {
                        Some(
                            fold.start.checked_add_signed(shift)?
                                ..fold.end.checked_add_signed(shift)?,
                        )
                    } else {
                        Some(fold.clone())
                    }
                })
                .collect();
            projection.set_source(changed_text);
            if shifted.as_deref() == Some(projection.visible.as_slice()) {
                self.wrap_map
                    .on_text_changed(&projection.text, range, new_text, cx);
                self.rebuild_fold_projection();
                return;
            }
            self.refresh_byte_projection(cx);
            return;
        }
        self.wrap_map
            .on_text_changed(changed_text, range, new_text, cx);
        self.rebuild_fold_projection();
    }

    pub(crate) fn set_inline_metrics(
        &mut self,
        metrics: std::rc::Rc<[(std::ops::Range<usize>, Pixels)]>,
        cx: &mut App,
    ) {
        self.wrap_map.set_inline_metrics(metrics, cx);
        self.rebuild_fold_projection();
    }

    pub fn on_layout_changed(&mut self, wrap_width: Option<Pixels>, cx: &mut App) {
        self.wrap_map.on_layout_changed(wrap_width, cx);
        self.rebuild_fold_projection();
    }

    pub fn set_wrapping_indent(&mut self, wrapping_indent: WrappingIndent, cx: &mut App) {
        self.wrap_map.set_wrapping_indent(wrapping_indent, cx);
        self.rebuild_fold_projection();
    }

    pub(crate) fn set_tab_size(&mut self, tab_size: usize, cx: &mut App) {
        if self.wrap_map.set_tab_size(tab_size, cx) {
            self.rebuild_fold_projection();
        }
    }

    pub fn set_font(&mut self, font: Font, font_size: Pixels, cx: &mut App) {
        self.wrap_map.set_font(font, font_size, cx);
        self.rebuild_fold_projection();
    }

    pub fn ensure_text_prepared(&mut self, text: &Rope, cx: &mut App) {
        let did_initialize = self.wrap_map.ensure_text_prepared(text, cx);
        if did_initialize {
            self.rebuild_fold_projection();
        }
    }

    pub fn set_text(&mut self, text: &Rope, cx: &mut App) {
        if let Some(projection) = &mut self.byte_projection {
            projection.set_candidates(Vec::new());
            projection.set_source(text);
            self.refresh_byte_projection(cx);
            return;
        }
        self.wrap_map.set_text(text, cx);
        self.rebuild_fold_projection();
    }

    fn rebuild_fold_projection(&mut self) {
        if !self.fold_map.folded_ranges().is_empty() {
            self.fold_map.rebuild(&self.wrap_map);
        } else {
            self.fold_map
                .mark_dirty_with_wrap_count(self.wrap_map.wrap_row_count());
        }
    }

    #[inline]
    pub(crate) fn offset_to_wrap_display_point(&self, offset: usize) -> WrapDisplayPoint {
        self.wrap_map.wrapper().offset_to_display_point(offset)
    }

    #[inline]
    pub(crate) fn offset_to_wrap_display_point_with_affinity(
        &self,
        offset: usize,
        line_end_affinity: bool,
    ) -> WrapDisplayPoint {
        self.wrap_map
            .wrapper()
            .offset_to_display_point_with_affinity(offset, line_end_affinity)
    }

    pub(crate) fn offset_to_display_row(&self, offset: usize, line_end_affinity: bool) -> usize {
        let point = self.offset_to_wrap_display_point_with_affinity(offset, line_end_affinity);
        self.wrap_row_to_display_row(point.row)
            .unwrap_or_else(|| self.nearest_visible_display_row(point.row))
    }

    #[inline]
    pub(crate) fn wrap_display_point_to_offset(&self, point: WrapDisplayPoint) -> usize {
        self.wrap_map.wrapper().display_point_to_offset(point)
    }

    #[inline]
    pub(crate) fn wrap_display_point_to_point(&self, point: WrapDisplayPoint) -> TreeSitterPoint {
        if let Some(projection) = &self.byte_projection {
            let offset = self.wrap_display_point_to_offset(point);
            let projected = projection.text.offset_to_point(offset);
            let line = projection.source_line(projected.row);
            return TreeSitterPoint::new(line, offset - projection.source.line_start_offset(line));
        }
        self.wrap_map.wrapper().display_point_to_point(point)
    }

    #[inline]
    pub fn wrap_row_to_display_row(&self, wrap_row: usize) -> Option<usize> {
        self.fold_map.wrap_row_to_display_row(wrap_row)
    }

    #[inline]
    pub fn nearest_visible_display_row(&self, wrap_row: usize) -> usize {
        self.fold_map.nearest_visible_display_row(wrap_row)
    }

    #[inline]
    pub fn display_row_to_wrap_row(&self, display_row: usize) -> Option<usize> {
        self.fold_map.display_row_to_wrap_row(display_row)
    }

    pub(crate) fn display_row_column_to_offset(&self, display_row: usize, column: usize) -> usize {
        let wrap_row = self
            .fold_map
            .display_row_to_wrap_row(display_row)
            .unwrap_or(0);
        self.wrap_map
            .wrapper()
            .display_point_to_offset(WrapDisplayPoint::new(wrap_row, 0, column))
    }

    #[inline]
    pub(crate) fn longest_row(&self) -> usize {
        self.wrap_map.wrapper().longest_row()
    }

    #[inline]
    pub(crate) fn line(&self, row: usize) -> Option<&LineItem> {
        self.wrap_map.line(
            self.byte_projection
                .as_ref()
                .map_or(row, |projection| projection.projected_line(row)),
        )
    }

    #[inline]
    pub fn text(&self) -> &Rope {
        self.byte_projection
            .as_ref()
            .map_or_else(|| self.wrap_map.text(), |projection| &projection.source)
    }

    #[inline]
    pub fn visible_wrap_row_count_for_buffer_line(&self, line: usize) -> usize {
        if self.byte_projection.is_some() {
            return self
                .buffer_line_to_display_row_range(line)
                .map_or(0, |range| range.len());
        }
        self.wrap_map
            .visible_wrap_row_count_for_line(line, &self.fold_map)
    }

    #[inline]
    pub fn wrap_row_count(&self) -> usize {
        self.wrap_map.wrap_row_count()
    }

    #[inline]
    pub fn buffer_line_count(&self) -> usize {
        self.byte_projection.as_ref().map_or_else(
            || self.wrap_map.buffer_line_count(),
            |projection| projection.source.lines_len(),
        )
    }

    #[cfg(feature = "draftnote-test-metrics")]
    pub fn measured_wrap_lines(&self) -> usize {
        super::text_wrapper::measured_wrap_lines()
    }

    pub fn byte_folded_ranges(&self) -> &[Range<usize>] {
        self.byte_projection
            .as_ref()
            .map_or(&[], |projection| projection.folded.as_slice())
    }

    pub fn byte_fold_candidates(&self) -> &[Range<usize>] {
        self.byte_projection
            .as_ref()
            .map_or(&[], |projection| projection.candidates.as_slice())
    }

    pub fn set_byte_fold_candidates(
        &mut self,
        ranges: Vec<Range<usize>>,
        source: &Rope,
        cx: &mut App,
    ) {
        let projection = self.byte_projection.get_or_insert_with(Default::default);
        projection.source = source.clone();
        projection.set_candidates(ranges);
        self.refresh_byte_projection(cx);
    }

    pub fn set_byte_fold_provider(
        &mut self,
        provider: impl Fn(&str) -> Vec<Range<usize>> + 'static,
        source: &Rope,
        cx: &mut App,
    ) {
        let projection = self.byte_projection.get_or_insert_with(Default::default);
        projection.provider = Some(std::rc::Rc::new(provider));
        projection.set_source(source);
        self.refresh_byte_projection(cx);
    }

    pub fn set_byte_folded(&mut self, range: Range<usize>, folded: bool, cx: &mut App) {
        if let Some(projection) = &mut self.byte_projection {
            projection.set_folded(range, folded);
            self.refresh_byte_projection(cx);
        }
    }

    pub fn set_byte_folded_ranges(&mut self, ranges: Vec<Range<usize>>, cx: &mut App) {
        if let Some(projection) = &mut self.byte_projection {
            projection.set_folded_ranges(ranges);
            self.refresh_byte_projection(cx);
        }
    }

    pub fn clear_byte_folds(&mut self, cx: &mut App) {
        if let Some(projection) = self.byte_projection.take() {
            self.wrap_map.set_inline_metrics(std::rc::Rc::from([]), cx);
            let range = 0..self.wrap_map.text().len();
            self.wrap_map
                .on_text_changed(&projection.source, &range, &projection.source, cx);
            self.rebuild_fold_projection();
        }
    }

    pub(crate) fn reveal_byte_offset(&mut self, offset: usize, cx: &mut App) -> bool {
        let Some(projection) = &mut self.byte_projection else {
            return false;
        };
        let previous = projection.folded.len();
        projection
            .folded
            .retain(|range| !(range.start < offset && offset < range.end));
        if previous == projection.folded.len() {
            return false;
        }
        projection.rebuild();
        self.refresh_byte_projection(cx);
        true
    }

    pub(crate) fn reveal_byte_range(&mut self, range: &Range<usize>, cx: &mut App) -> bool {
        let Some(projection) = &mut self.byte_projection else {
            return false;
        };
        let previous = projection.folded.len();
        projection
            .folded
            .retain(|fold| !(fold.start < range.end && range.start < fold.end));
        if previous == projection.folded.len() {
            return false;
        }
        projection.rebuild();
        self.refresh_byte_projection(cx);
        true
    }

    pub(crate) fn has_byte_projection(&self) -> bool {
        self.byte_projection.is_some()
    }

    pub(crate) fn byte_folds(&self) -> &[Range<usize>] {
        self.byte_projection
            .as_ref()
            .map_or(&[], |projection| projection.visible.as_slice())
    }

    pub(crate) fn byte_fold_at(&self, offset: usize) -> Option<&Range<usize>> {
        self.byte_projection.as_ref()?.hidden_at(offset)
    }

    pub(crate) fn layout_point(&self, offset: usize) -> TreeSitterPoint {
        if let Some(projection) = &self.byte_projection {
            let point = projection.text.offset_to_point(offset);
            let line = projection.source_line(point.row);
            TreeSitterPoint::new(line, offset - projection.source.line_start_offset(line))
        } else {
            self.text().offset_to_point(offset)
        }
    }

    pub(crate) fn layout_line_text(&self, line: usize) -> String {
        if let Some(projection) = &self.byte_projection {
            projection
                .text
                .slice_line(projection.projected_line(line))
                .to_string()
        } else {
            self.text().slice_line(line).to_string()
        }
    }

    pub(crate) fn layout_line_end(&self, line: usize) -> usize {
        if let Some(projection) = &self.byte_projection {
            projection
                .text
                .line_end_offset(projection.projected_line(line))
        } else {
            self.text().line_end_offset(line)
        }
    }

    pub(crate) fn set_byte_fold_width(&mut self, width: Pixels, cx: &mut App) {
        if self.byte_fold_width != width {
            self.byte_fold_width = width;
            self.refresh_byte_projection(cx);
        }
    }

    pub(crate) fn byte_fold_index_for_x(
        &self,
        line: usize,
        wrap_row: usize,
        x: Pixels,
        text_system: &gpui::WindowTextSystem,
    ) -> Option<(usize, bool)> {
        self.byte_projection.as_ref()?;
        let item = self.line(line)?;
        let range = item.wrapped_lines.get(wrap_row)?;
        let start = self.text().line_start_offset(line);
        let end = start + range.end;
        let (font, size, _) = self.line_typography(line);
        let stop = crate::input::tab_stops::tab_stop_width(
            text_system,
            &font,
            size,
            self.wrap_map.wrapper().tab_size(),
        );
        let shape = |source: String, origin: Pixels| {
            let run = gpui::TextRun {
                len: source.len(),
                font: font.clone(),
                color: gpui::black(),
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            let mut line = text_system.shape_line(source.into(), size, &[run], None);
            crate::input::tab_stops::expand_tabs_at(&mut line, stop, origin);
            line
        };
        let mut left = if wrap_row == 0 {
            gpui::px(0.)
        } else {
            shape(" ".repeat(item.indent as usize), gpui::px(0.)).width
        };
        let continuation_origin = left;
        let mut offset = start + range.start;
        while offset < end {
            let fold = self
                .byte_folds()
                .iter()
                .find(|fold| fold.end > offset && fold.start < end);
            let part_end = fold.map_or(end, |fold| fold.start.max(offset));
            if offset < part_end {
                let shaped = shape(
                    self.text().slice(offset..part_end).to_string(),
                    left - continuation_origin,
                );
                let width = shaped.width;
                if x <= left + width {
                    let index = offset
                        + super::inline_line::InputLine::from(shaped).closest_index_for_x(x - left);
                    return Some((
                        index,
                        index == end && wrap_row + 1 < item.wrapped_lines.len(),
                    ));
                }
                left += width;
                offset = part_end;
            }
            if let Some(fold) = fold {
                if x <= left + self.byte_fold_width {
                    return Some((
                        if x - left < self.byte_fold_width / 2. {
                            fold.start
                        } else {
                            fold.end
                        },
                        false,
                    ));
                }
                left += self.byte_fold_width;
                offset = fold.end;
            }
        }
        Some((end, wrap_row + 1 < item.wrapped_lines.len()))
    }

    fn refresh_byte_projection(&mut self, cx: &mut App) {
        if let Some(projection) = &self.byte_projection {
            let metrics = projection
                .visible
                .iter()
                .map(|range| (range.clone(), self.byte_fold_width))
                .collect::<Vec<_>>();
            self.wrap_map
                .set_projected_text(&projection.text, metrics.into(), cx);
            self.rebuild_fold_projection();
        }
    }
}
