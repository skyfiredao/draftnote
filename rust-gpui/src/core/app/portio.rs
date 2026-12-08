use super::App;
use crate::local::StoreError;
use crate::note;
use crate::note::NoteMeta;
use crate::sync::EngineError;
use regex::Regex;
use std::fs;
use std::path::Path;
use std::sync::OnceLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportViewKind {
    All,
    Trash,
    Untagged,
    Tag,
}

pub struct ExportView {
    pub kind: ExportViewKind,
    pub tag: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportFormat {
    Md,
    Txt,
}

fn io_err(e: std::io::Error) -> EngineError {
    EngineError::Store(StoreError::Io(e))
}

fn ext_lower(path: &Path) -> String {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_lowercase())
        .unwrap_or_default()
}

fn is_importable_ext(path: &Path) -> bool {
    matches!(ext_lower(path).as_str(), "md" | "txt" | "sh" | "json")
}

fn detect_file_type(path: &Path) -> String {
    match ext_lower(path).as_str() {
        "sh" => "sh".to_string(),
        "json" => "json".to_string(),
        _ => String::new(),
    }
}

fn shell_body_with_title_comment(body: &str, filename: &str) -> String {
    for raw in body.split('\n') {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('#') {
            return body.to_string();
        }
        break;
    }
    let prefix = format!("# {filename}\n");
    if body.is_empty() {
        prefix
    } else {
        format!("{prefix}{body}")
    }
}

fn pretty_json(body: &str) -> String {
    match serde_json::from_str::<serde_json::Value>(body) {
        Ok(v) => serde_json::to_string_pretty(&v).unwrap_or_else(|_| body.to_string()),
        Err(_) => body.to_string(),
    }
}

fn is_importable_text(p: &Path) -> bool {
    let meta = match fs::metadata(p) {
        Ok(m) => m,
        Err(_) => return false,
    };
    if meta.is_dir() {
        return false;
    }
    let b = match fs::read(p) {
        Ok(b) => b,
        Err(_) => return false,
    };
    if b.contains(&0) {
        return false;
    }
    std::str::from_utf8(&b).is_ok()
}

impl App {
    pub fn import_dir(&self, dir: &str) -> Result<Vec<String>, EngineError> {
        let entries = fs::read_dir(dir).map_err(io_err)?;
        let base = Path::new(dir)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_string();
        let tags = if !base.is_empty() && base != "." && base != "/" {
            vec![base]
        } else {
            Vec::new()
        };
        let mut paths = Vec::new();
        for e in entries {
            let e = e.map_err(io_err)?;
            if e.file_type().map_err(io_err)?.is_dir() {
                continue;
            }
            let p = e.path();
            if is_importable_ext(&p) {
                paths.push(p);
            }
        }
        self.import_files_inner(paths, tags)
    }

    pub fn import_files(&self, paths: Vec<String>) -> Result<Vec<String>, EngineError> {
        let eligible: Vec<std::path::PathBuf> = paths
            .into_iter()
            .map(std::path::PathBuf::from)
            .filter(|p| is_importable_text(p))
            .collect();
        self.import_files_inner(eligible, Vec::new())
    }

    fn import_files_inner(
        &self,
        paths: Vec<std::path::PathBuf>,
        tags: Vec<String>,
    ) -> Result<Vec<String>, EngineError> {
        let mut ids = Vec::with_capacity(paths.len());
        for p in paths {
            let b = fs::read(&p).map_err(io_err)?;
            let ft = detect_file_type(&p);
            let filename = p
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("")
                .to_string();
            let mut body = String::from_utf8_lossy(&b).to_string();
            let title;
            match ft.as_str() {
                "sh" => {
                    body = shell_body_with_title_comment(&body, &filename);
                    title = filename.clone();
                }
                "json" => {
                    body = pretty_json(&body);
                    title = filename.clone();
                }
                _ => {
                    let t = note::first_line_title(&body);
                    title = if t.is_empty() { filename.clone() } else { t };
                }
            }
            let n = self.store().create(&title, tags.clone(), &body)?;
            if !ft.is_empty() {
                self.store().set_file_type(&n.id, &ft)?;
            }
            self.syncer.mark_unsynced(&n.id);
            ids.push(n.id);
        }
        Ok(ids)
    }

    pub fn export_view(
        &self,
        dest_dir: &str,
        view: &ExportView,
        format: ExportFormat,
    ) -> Result<usize, EngineError> {
        if dest_dir.is_empty() {
            return Err(EngineError::Store(StoreError::Io(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "empty destination",
            ))));
        }
        let metas = self.store().list_meta()?;
        let (subdir, filter) = view_spec(view);
        let ext = ext_for_format(format);
        let mut sub = safe_name(&subdir);
        if sub.is_empty() {
            sub = "Export".to_string();
        }
        let out_dir = Path::new(dest_dir).join(&sub);
        fs::create_dir_all(&out_dir).map_err(io_err)?;
        let mut used = std::collections::HashSet::new();
        let mut count = 0;
        for m in &metas {
            if !filter(m) {
                continue;
            }
            let n = self.store().load(&m.id)?;
            let mut base = safe_name(&m.title);
            if base.is_empty() {
                base = "note".to_string();
            }
            let mut file_ext = ext;
            let mut body = n.body.clone();
            match n.filetype.as_str() {
                "sh" => file_ext = ".sh",
                "json" => file_ext = ".json",
                _ => {
                    if format == ExportFormat::Txt {
                        body = strip_markdown(&body);
                    }
                }
            }
            let name = unique_name(&used, &base, file_ext);
            used.insert(name.clone());
            fs::write(out_dir.join(&name), body.as_bytes()).map_err(io_err)?;
            count += 1;
        }
        Ok(count)
    }
}

type Filter = Box<dyn Fn(&NoteMeta) -> bool>;

fn view_spec(view: &ExportView) -> (String, Filter) {
    match view.kind {
        ExportViewKind::All => ("All".to_string(), Box::new(|m: &NoteMeta| !m.trashed)),
        ExportViewKind::Trash => ("Trash".to_string(), Box::new(|m: &NoteMeta| m.trashed)),
        ExportViewKind::Untagged => (
            "Untagged".to_string(),
            Box::new(|m: &NoteMeta| !m.trashed && m.tags.is_empty()),
        ),
        ExportViewKind::Tag => {
            let tag = view.tag.clone();
            (
                view.tag.clone(),
                Box::new(move |m: &NoteMeta| !m.trashed && m.tags.iter().any(|t| *t == tag)),
            )
        }
    }
}

fn ext_for_format(f: ExportFormat) -> &'static str {
    match f {
        ExportFormat::Md => ".md",
        ExportFormat::Txt => ".txt",
    }
}

fn safe_name(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for r in s.chars() {
        match r {
            c if (c as u32) < 0x20 => out.push('_'),
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => out.push('_'),
            c => out.push(c),
        }
    }
    let trimmed: String = out
        .trim_matches(|c: char| c.is_whitespace() || c == '.')
        .to_string();
    let runes: Vec<char> = trimmed.chars().collect();
    if runes.len() > 100 {
        runes[..100].iter().collect()
    } else {
        trimmed
    }
}

fn unique_name(used: &std::collections::HashSet<String>, base: &str, ext: &str) -> String {
    let name = format!("{base}{ext}");
    if !used.contains(&name) {
        return name;
    }
    let mut i = 2;
    loop {
        let candidate = format!("{base}-{i}{ext}");
        if !used.contains(&candidate) {
            return candidate;
        }
        i += 1;
    }
}

struct MdRegexes {
    image: Regex,
    inline_img: Regex,
    link: Regex,
    ref_link: Regex,
    autolink: Regex,
    inline_code: Regex,
    bold_star: Regex,
    bold_us: Regex,
    italic_s: Regex,
    italic_u: Regex,
    strike: Regex,
    html_tag: Regex,
    table_sep: Regex,
}

fn md() -> &'static MdRegexes {
    static R: OnceLock<MdRegexes> = OnceLock::new();
    R.get_or_init(|| MdRegexes {
        image: Regex::new(r"!\[([^\]]*)\]\([^)]*\)").unwrap(),
        inline_img: Regex::new(r"!\[([^\]]*)\]\[[^\]]*\]").unwrap(),
        link: Regex::new(r"\[([^\]]*)\]\(([^)]*)\)").unwrap(),
        ref_link: Regex::new(r"\[([^\]]*)\]\[[^\]]*\]").unwrap(),
        autolink: Regex::new(r"<((?:https?|ftp|mailto):[^>]+)>").unwrap(),
        inline_code: Regex::new(r"`+([^`]+?)`+").unwrap(),
        bold_star: Regex::new(r"\*\*\*?(.+?)\*\*\*?").unwrap(),
        bold_us: Regex::new(r"__(.+?)__").unwrap(),
        italic_s: Regex::new(r"\*([^*\n]+?)\*").unwrap(),
        italic_u: Regex::new(r"\b_([^_\n]+?)_\b").unwrap(),
        strike: Regex::new(r"~~([^~\n]+?)~~").unwrap(),
        html_tag: Regex::new(r"</?[a-zA-Z][^>]*>").unwrap(),
        table_sep: Regex::new(r"^\s*\|?[\s:\-]*\|[\s:\-|]*\|?\s*$").unwrap(),
    })
}

fn strip_markdown(s: &str) -> String {
    let lines: Vec<&str> = s.split('\n').collect();
    let mut out: Vec<String> = Vec::with_capacity(lines.len());
    let mut in_fence = false;
    for line in &lines {
        let trimmed = line.trim();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            out.push(line.to_string());
            continue;
        }
        if is_horizontal_rule(trimmed) {
            continue;
        }
        if is_setext_underline(trimmed) && !out.is_empty() && !out.last().unwrap().trim().is_empty()
        {
            continue;
        }
        if md().table_sep.is_match(line) {
            continue;
        }
        let mut l = strip_atx_heading(line);
        l = strip_blockquote_prefix(&l);
        l = strip_list_marker(&l);
        l = strip_inline(&l);
        out.push(l);
    }
    out.join("\n")
}

fn is_horizontal_rule(trimmed: &str) -> bool {
    let bytes = trimmed.as_bytes();
    if bytes.len() < 3 {
        return false;
    }
    let c = bytes[0];
    if c != b'-' && c != b'*' && c != b'_' {
        return false;
    }
    for &b in bytes {
        if b == b' ' || b == b'\t' {
            continue;
        }
        if b != c {
            return false;
        }
    }
    true
}

fn is_setext_underline(trimmed: &str) -> bool {
    let bytes = trimmed.as_bytes();
    if bytes.len() < 2 {
        return false;
    }
    let c = bytes[0];
    if c != b'=' && c != b'-' {
        return false;
    }
    bytes.iter().all(|&b| b == c)
}

fn strip_atx_heading(line: &str) -> String {
    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() && (bytes[i] == b' ' || bytes[i] == b'\t') {
        i += 1;
    }
    let mut hashes = 0;
    while i + hashes < bytes.len() && bytes[i + hashes] == b'#' && hashes < 6 {
        hashes += 1;
    }
    if hashes == 0 {
        return line.to_string();
    }
    let rest = &line[i + hashes..];
    if rest.is_empty() {
        return String::new();
    }
    let rest_bytes = rest.as_bytes();
    if rest_bytes[0] != b' ' && rest_bytes[0] != b'\t' {
        return line.to_string();
    }
    let rest = rest.trim_start_matches([' ', '\t']);
    let rest = rest.trim_end_matches([' ', '\t']);
    let rest = rest.trim_end_matches('#');
    rest.trim_end_matches([' ', '\t']).to_string()
}

fn strip_blockquote_prefix(line: &str) -> String {
    let mut line = line.to_string();
    loop {
        let bytes = line.as_bytes();
        let mut i = 0;
        while i < bytes.len() && (bytes[i] == b' ' || bytes[i] == b'\t') {
            i += 1;
        }
        if i < bytes.len() && bytes[i] == b'>' {
            let mut j = i + 1;
            if j < bytes.len() && (bytes[j] == b' ' || bytes[j] == b'\t') {
                j += 1;
            }
            line = line[j..].to_string();
            continue;
        }
        return line;
    }
}

fn strip_list_marker(line: &str) -> String {
    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() && (bytes[i] == b' ' || bytes[i] == b'\t') {
        i += 1;
    }
    if i >= bytes.len() {
        return line.to_string();
    }
    let c = bytes[i];
    if (c == b'-' || c == b'*' || c == b'+')
        && i + 1 < bytes.len()
        && (bytes[i + 1] == b' ' || bytes[i + 1] == b'\t')
    {
        let tail = line[i + 2..].trim_start_matches([' ', '\t']);
        return format!("{}{}", &line[..i], tail);
    }
    let mut j = i;
    while j < bytes.len() && bytes[j].is_ascii_digit() {
        j += 1;
    }
    if j > i
        && j < bytes.len()
        && (bytes[j] == b'.' || bytes[j] == b')')
        && j + 1 < bytes.len()
        && (bytes[j + 1] == b' ' || bytes[j + 1] == b'\t')
    {
        let tail = line[j + 2..].trim_start_matches([' ', '\t']);
        return format!("{}{}", &line[..i], tail);
    }
    line.to_string()
}

fn strip_inline(line: &str) -> String {
    let r = md();
    let mut s = hide_escapes(line);
    s = r.image.replace_all(&s, "$1").into_owned();
    s = r.inline_img.replace_all(&s, "$1").into_owned();
    s = r.link.replace_all(&s, "$1").into_owned();
    s = r.ref_link.replace_all(&s, "$1").into_owned();
    s = r.autolink.replace_all(&s, "$1").into_owned();
    s = r.inline_code.replace_all(&s, "$1").into_owned();
    s = r.bold_star.replace_all(&s, "$1").into_owned();
    s = r.bold_us.replace_all(&s, "$1").into_owned();
    s = r.italic_s.replace_all(&s, "$1").into_owned();
    s = r.italic_u.replace_all(&s, "$1").into_owned();
    s = r.strike.replace_all(&s, "$1").into_owned();
    s = r.html_tag.replace_all(&s, "").into_owned();
    unhide_escapes(&s)
}

fn is_escapable(c: u8) -> bool {
    matches!(
        c,
        b'\\'
            | b'`'
            | b'*'
            | b'_'
            | b'{'
            | b'}'
            | b'['
            | b']'
            | b'('
            | b')'
            | b'#'
            | b'+'
            | b'-'
            | b'.'
            | b'!'
            | b'~'
            | b'<'
            | b'>'
            | b'|'
    )
}

fn hide_escapes(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\\' && i + 1 < bytes.len() && is_escapable(bytes[i + 1]) {
            let c = char::from_u32(0xE800 + bytes[i + 1] as u32).unwrap();
            out.push(c);
            i += 2;
            continue;
        }
        let ch_len = utf8_len(bytes[i]);
        out.push_str(&s[i..i + ch_len]);
        i += ch_len;
    }
    out
}

fn utf8_len(b: u8) -> usize {
    if b < 0x80 {
        1
    } else if b >> 5 == 0b110 {
        2
    } else if b >> 4 == 0b1110 {
        3
    } else {
        4
    }
}

fn unhide_escapes(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for r in s.chars() {
        let u = r as u32;
        if (0xE800..=0xE87F).contains(&u) {
            out.push(char::from_u32(u - 0xE800).unwrap());
        } else {
            out.push(r);
        }
    }
    out
}
