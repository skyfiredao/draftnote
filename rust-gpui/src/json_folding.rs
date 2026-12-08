pub fn nested_byte_ranges(source: &str) -> Vec<std::ops::Range<usize>> {
    byte_ranges(source, false)
}

pub fn container_byte_ranges(source: &str) -> Vec<std::ops::Range<usize>> {
    byte_ranges(source, true)
}

fn byte_ranges(source: &str, include_root: bool) -> Vec<std::ops::Range<usize>> {
    let mut ranges = Vec::new();
    let mut stack = Vec::new();
    let (mut quoted, mut escaped) = (false, false);
    for (offset, character) in source.char_indices() {
        if quoted {
            if escaped {
                escaped = false;
            } else if character == '\\' {
                escaped = true;
            } else if character == '"' {
                quoted = false;
            }
            continue;
        }
        match character {
            '"' => quoted = true,
            '{' | '[' => stack.push((offset + 1, character)),
            '}' | ']' => {
                if let Some((start, opening)) = stack.pop() {
                    if !matches!((opening, character), ('{', '}') | ('[', ']')) {
                        stack.clear();
                        continue;
                    }
                    if start < offset
                        && (!stack.is_empty()
                            || (include_root
                                && serde_json::from_str::<serde_json::Value>(
                                    &source[start - 1..offset + 1],
                                )
                                .is_ok()))
                    {
                        ranges.push(start..offset);
                    }
                }
            }
            _ => {}
        }
    }
    ranges.sort_unstable_by_key(|range| (range.start, range.end));
    ranges
}

pub fn nested_ranges(source: &str) -> Vec<(usize, usize)> {
    if serde_json::from_str::<serde_json::Value>(source).is_err() {
        return Vec::new();
    }
    let mut ranges = Vec::new();
    let mut stack = Vec::new();
    let (mut line, mut quoted, mut escaped) = (0, false, false);
    for character in source.chars() {
        if character == '\n' {
            line += 1;
        }
        if quoted {
            if escaped {
                escaped = false;
            } else if character == '\\' {
                escaped = true;
            } else if character == '"' {
                quoted = false;
            }
            continue;
        }
        match character {
            '"' => quoted = true,
            '{' | '[' => stack.push(line),
            '}' | ']' => {
                if let Some(start) = stack.pop() {
                    if !stack.is_empty() && line > start + 1 {
                        ranges.push((start, line));
                    }
                }
            }
            _ => {}
        }
    }
    ranges.sort_unstable();
    ranges
}
