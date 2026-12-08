use std::ops::Range;

use ropey::Rope;

use crate::input::RopeExt as _;

#[derive(Default)]
pub(super) struct ByteProjection {
    pub(super) source: Rope,
    pub(super) text: Rope,
    pub(super) candidates: Vec<Range<usize>>,
    pub(super) folded: Vec<Range<usize>>,
    pub(super) visible: Vec<Range<usize>>,
    pub(super) provider: Option<std::rc::Rc<dyn Fn(&str) -> Vec<Range<usize>>>>,
}

impl ByteProjection {
    pub(super) fn set_source(&mut self, source: &Rope) {
        self.source = source.clone();
        if let Some(provider) = &self.provider {
            let mut candidates = provider(&source.to_string());
            candidates.extend(self.folded.iter().cloned());
            self.set_candidates(candidates);
        } else {
            self.rebuild();
        }
    }

    pub(super) fn set_candidates(&mut self, mut ranges: Vec<Range<usize>>) {
        ranges.retain(|range| {
            range.start < range.end
                && range.end <= self.source.len()
                && self.source.clip_offset(range.start, sum_tree::Bias::Left) == range.start
                && self.source.clip_offset(range.end, sum_tree::Bias::Right) == range.end
        });
        ranges.sort_unstable_by_key(|range| (range.start, std::cmp::Reverse(range.end)));
        ranges.dedup();
        self.candidates = ranges;
        self.folded.retain(|range| {
            self.candidates
                .binary_search_by_key(&(range.start, std::cmp::Reverse(range.end)), |range| {
                    (range.start, std::cmp::Reverse(range.end))
                })
                .is_ok()
        });
        self.rebuild();
    }

    pub(super) fn set_folded(&mut self, range: Range<usize>, folded: bool) {
        self.folded.retain(|current| *current != range);
        if folded && self.candidates.contains(&range) {
            self.folded.push(range);
        }
        self.rebuild();
    }

    pub(super) fn set_folded_ranges(&mut self, ranges: Vec<Range<usize>>) {
        self.folded = ranges
            .into_iter()
            .filter(|range| {
                self.candidates
                    .binary_search_by_key(&(range.start, std::cmp::Reverse(range.end)), |range| {
                        (range.start, std::cmp::Reverse(range.end))
                    })
                    .is_ok()
            })
            .collect();
        self.folded
            .sort_unstable_by_key(|range| (range.start, std::cmp::Reverse(range.end)));
        self.folded.dedup();
        self.rebuild();
    }

    pub(super) fn rebuild(&mut self) {
        self.folded
            .sort_unstable_by_key(|range| (range.start, std::cmp::Reverse(range.end)));
        self.visible.clear();
        for range in &self.folded {
            if self
                .visible
                .last()
                .is_none_or(|previous| previous.end <= range.start)
            {
                self.visible.push(range.clone());
            }
        }
        if self.visible.is_empty() {
            self.text = self.source.clone();
            return;
        }
        let mut text = self.source.to_string();
        for range in self.visible.iter().rev() {
            text.replace_range(range.clone(), &" ".repeat(range.len()));
        }
        self.text = Rope::from(text);
    }

    pub(super) fn hidden_at(&self, offset: usize) -> Option<&Range<usize>> {
        let index = self.visible.partition_point(|range| range.end <= offset);
        self.visible.get(index).filter(|range| range.start < offset)
    }

    pub(super) fn projected_line(&self, source_line: usize) -> usize {
        self.text
            .offset_to_point(self.source.line_start_offset(source_line))
            .row
    }

    pub(super) fn source_line(&self, projected_line: usize) -> usize {
        self.source
            .offset_to_point(self.text.line_start_offset(projected_line))
            .row
    }

    pub(super) fn adjust(&mut self, range: &Range<usize>, replacement: &str) {
        let delta = replacement.len() as isize - range.len() as isize;
        let adjust = |fold: &Range<usize>| {
            if fold.start < range.end && range.start < fold.end
                || range.is_empty() && fold.start < range.start && range.start < fold.end
            {
                None
            } else if fold.start >= range.end {
                Some(fold.start.checked_add_signed(delta)?..fold.end.checked_add_signed(delta)?)
            } else {
                Some(fold.clone())
            }
        };
        self.candidates = self.candidates.iter().filter_map(adjust).collect();
        self.folded = self.folded.iter().filter_map(adjust).collect();
    }
}
