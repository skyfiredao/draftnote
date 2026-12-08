pub fn body_diff(before: &str, after: &str) -> Vec<String> {
    let before = if before.is_empty() {
        Vec::new()
    } else {
        before.split('\n').collect()
    };
    let after = if after.is_empty() {
        Vec::new()
    } else {
        after.split('\n').collect()
    };
    let diff = similar::TextDiff::from_slices(&before, &after);
    if diff
        .iter_all_changes()
        .all(|change| change.tag() == similar::ChangeTag::Equal)
    {
        return Vec::new();
    }
    let mut lines = Vec::new();
    for (index, group) in diff.grouped_ops(3).into_iter().enumerate() {
        if index > 0 {
            lines.push("⋯".into());
        }
        for op in group {
            for change in diff.iter_changes(&op) {
                let sign = match change.tag() {
                    similar::ChangeTag::Equal => ' ',
                    similar::ChangeTag::Insert => '+',
                    similar::ChangeTag::Delete => '-',
                };
                lines.push(format!("{sign} {}", change.value()));
            }
        }
    }
    lines
}
