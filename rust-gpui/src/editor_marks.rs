use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarkKind {
    Title,
    ConflictMarker,
    ConflictBody,
}

pub struct LineMark {
    pub range: Range<usize>,
    pub kind: MarkKind,
}

pub fn line_marks(body: &str, filetype: &str) -> Vec<LineMark> {
    let mut result = Vec::new();
    let mut offset = 0;
    let mut in_conflict = false;
    for (index, line) in body.split('\n').enumerate() {
        let range = offset..offset + line.len();
        if index == 0 && !line.is_empty() && ["", "md"].contains(&filetype) {
            result.push(LineMark {
                range: range.clone(),
                kind: MarkKind::Title,
            });
        }
        if ["<<<<<<< local version", "=======", ">>>>>>> remote version"].contains(&line) {
            result.push(LineMark {
                range,
                kind: MarkKind::ConflictMarker,
            });
            if line.starts_with('<') {
                in_conflict = true;
            } else if line.starts_with('>') {
                in_conflict = false;
            }
        } else if in_conflict && !line.is_empty() {
            result.push(LineMark {
                range,
                kind: MarkKind::ConflictBody,
            });
        }
        offset += line.len() + 1;
    }
    result
}
