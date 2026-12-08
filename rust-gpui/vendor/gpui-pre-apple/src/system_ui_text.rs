use core_foundation::{
    attributed_string::CFMutableAttributedString,
    base::{CFRange, TCFType},
    string::CFString,
};
use core_text::{
    font::{self, CTFont},
    line::CTLine,
    run::{CTRun, CTRunRef},
    string_attributes::kCTFontAttributeName,
};
use std::collections::HashMap;

pub(crate) struct SourceFontRange {
    pub range: CFRange,
    pub font: CTFont,
}

unsafe extern "C" {
    fn CTRunGetStringRange(run: CTRunRef) -> CFRange;
}

fn contains(outer: CFRange, inner: CFRange) -> bool {
    if outer.location < 0 || outer.length < 0 || inner.location < 0 || inner.length < 0 {
        return false;
    }
    match (
        outer.location.checked_add(outer.length),
        inner.location.checked_add(inner.length),
    ) {
        (Some(outer_end), Some(inner_end)) => {
            outer.location <= inner.location && inner_end <= outer_end
        }
        _ => false,
    }
}

fn range(run: &CTRun) -> CFRange {
    unsafe { CTRunGetStringRange(run.as_concrete_TypeRef()) }
}

fn run_font(run: &CTRun) -> Option<CTFont> {
    let attributes = run.attributes()?;
    unsafe { attributes.find(kCTFontAttributeName)?.downcast::<CTFont>() }
}

pub(crate) fn reshape(
    text: &str,
    string: &mut CFMutableAttributedString,
    sources: &[SourceFontRange],
) -> CTLine {
    let first = CTLine::new_with_attributed_string(string.as_concrete_TypeRef());
    let mut changes = Vec::new();
    let mut targets = HashMap::new();
    for run in first.glyph_runs().iter() {
        let run_range = range(&run);
        let Some(source) = sources
            .iter()
            .find(|source| contains(source.range, run_range))
        else {
            continue;
        };
        let Some(resolved) = run_font(&run) else {
            continue;
        };
        let name = resolved.postscript_name();
        let Some(suffix) = name.strip_prefix(".PingFangUIDisplaySC-") else {
            continue;
        };
        let expected = format!(".PingFangUITextSC-{suffix}");
        let key = (
            source.font.postscript_name(),
            source.font.pt_size().to_bits(),
            expected.clone(),
        );
        let target = targets.entry(key).or_insert_with(|| {
            let mut sample = CFMutableAttributedString::new();
            sample.replace_str(&CFString::new(text), CFRange::init(0, 0));
            let whole = CFRange::init(0, sample.char_len());
            unsafe {
                sample.set_attribute(
                    whole,
                    kCTFontAttributeName,
                    &source.font.clone_with_font_size(12.),
                );
            }
            let probe = CTLine::new_with_attributed_string(sample.as_concrete_TypeRef());
            probe.glyph_runs().iter().find_map(|candidate| {
                let face = run_font(&candidate)?;
                (contains(range(&candidate), run_range) && face.postscript_name() == expected)
                    .then(|| font::new_from_CGFont(&face.copy_to_CGFont(), source.font.pt_size()))
            })
        });
        if let Some(target) = target {
            changes.push((run_range, target.clone()));
        }
    }
    if changes.is_empty() {
        return first;
    }
    for (range, font) in changes {
        unsafe {
            string.set_attribute(range, kCTFontAttributeName, &font);
        }
    }
    CTLine::new_with_attributed_string(string.as_concrete_TypeRef())
}
