use chrono::{DateTime, Utc};
use serde::{Deserialize, Deserializer, Serialize};

mod go_time {
    use chrono::{DateTime, Utc};
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn format(dt: &DateTime<Utc>) -> String {
        let base = dt.format("%Y-%m-%dT%H:%M:%S").to_string();
        let nanos = dt.timestamp_subsec_nanos();
        if nanos == 0 {
            format!("{base}Z")
        } else {
            let frac = format!("{nanos:09}");
            let frac = frac.trim_end_matches('0');
            format!("{base}.{frac}Z")
        }
    }

    fn parse<E: serde::de::Error>(s: &str) -> Result<DateTime<Utc>, E> {
        DateTime::parse_from_rfc3339(s)
            .map(|dt| dt.with_timezone(&Utc))
            .map_err(serde::de::Error::custom)
    }

    pub fn serialize<S: Serializer>(dt: &DateTime<Utc>, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&format(dt))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<DateTime<Utc>, D::Error> {
        let s = String::deserialize(d)?;
        parse(&s)
    }

    pub mod opt {
        use super::{DateTime, Utc, format, parse};
        use serde::{Deserialize, Deserializer, Serializer};

        pub fn serialize<S: Serializer>(
            v: &Option<DateTime<Utc>>,
            s: S,
        ) -> Result<S::Ok, S::Error> {
            match v {
                Some(dt) => s.serialize_str(&format(dt)),
                None => s.serialize_none(),
            }
        }

        pub fn deserialize<'de, D: Deserializer<'de>>(
            d: D,
        ) -> Result<Option<DateTime<Utc>>, D::Error> {
            match Option::<String>::deserialize(d)? {
                None => Ok(None),
                Some(s) => parse(&s).map(Some),
            }
        }
    }
}

fn escape_html(bytes: Vec<u8>) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'<' => {
                out.extend_from_slice(b"\\u003c");
                i += 1;
            }
            b'>' => {
                out.extend_from_slice(b"\\u003e");
                i += 1;
            }
            b'&' => {
                out.extend_from_slice(b"\\u0026");
                i += 1;
            }
            0xE2 if i + 2 < bytes.len() && bytes[i + 1] == 0x80 && bytes[i + 2] == 0xA8 => {
                out.extend_from_slice(b"\\u2028");
                i += 3;
            }
            0xE2 if i + 2 < bytes.len() && bytes[i + 1] == 0x80 && bytes[i + 2] == 0xA9 => {
                out.extend_from_slice(b"\\u2029");
                i += 3;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    out
}

fn is_false(b: &bool) -> bool {
    !*b
}

fn is_empty_string(s: &String) -> bool {
    s.is_empty()
}

fn null_to_empty_vec<'de, D>(d: D) -> Result<Vec<String>, D::Error>
where
    D: Deserializer<'de>,
{
    let opt = Option::<Vec<String>>::deserialize(d)?;
    Ok(opt.unwrap_or_default())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Note {
    pub id: String,
    pub title: String,
    #[serde(default, deserialize_with = "null_to_empty_vec")]
    pub tags: Vec<String>,
    #[serde(
        serialize_with = "go_time::serialize",
        deserialize_with = "go_time::deserialize"
    )]
    pub created: DateTime<Utc>,
    #[serde(
        serialize_with = "go_time::serialize",
        deserialize_with = "go_time::deserialize"
    )]
    pub updated: DateTime<Utc>,
    pub body: String,
    #[serde(default, skip_serializing_if = "is_false")]
    pub pinned: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub trashed: bool,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        serialize_with = "go_time::opt::serialize",
        deserialize_with = "go_time::opt::deserialize"
    )]
    pub trashed_at: Option<DateTime<Utc>>,
    #[serde(default, skip_serializing_if = "is_empty_string")]
    pub filetype: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NoteMeta {
    pub id: String,
    pub title: String,
    #[serde(default, deserialize_with = "null_to_empty_vec")]
    pub tags: Vec<String>,
    #[serde(
        serialize_with = "go_time::serialize",
        deserialize_with = "go_time::deserialize"
    )]
    pub created: DateTime<Utc>,
    #[serde(
        serialize_with = "go_time::serialize",
        deserialize_with = "go_time::deserialize"
    )]
    pub updated: DateTime<Utc>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub pinned: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub trashed: bool,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        serialize_with = "go_time::opt::serialize",
        deserialize_with = "go_time::opt::deserialize"
    )]
    pub trashed_at: Option<DateTime<Utc>>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub has_conflict: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub sync_failed: bool,
    #[serde(default, skip_serializing_if = "is_empty_string")]
    pub filetype: String,
}

pub fn decode(b: &[u8]) -> Result<Note, serde_json::Error> {
    serde_json::from_slice(b)
}

pub fn encode_remote(n: &Note, key: Option<&[u8; 32]>) -> Result<Vec<u8>, String> {
    let mut value: serde_json::Value =
        serde_json::from_slice(&n.encode().map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    let normalized_body = normalize_line_endings(&n.body);
    let segments = body_segments(&normalized_body);
    if let Some(key) = key {
        let encrypted = encrypt_body_segments(&n.id, &n.body, key)?;
        value["body"] = serde_json::Value::Array(
            encrypted
                .segments
                .into_iter()
                .map(serde_json::Value::String)
                .collect(),
        );
        value["body_encryption_version"] = serde_json::Value::from(encrypted.version);
        value["body_key_check"] = serde_json::Value::String(encrypted.check);
    } else {
        value["body"] = serde_json::Value::Array(
            segments
                .into_iter()
                .map(|s| serde_json::Value::String(s.to_string()))
                .collect(),
        );
    }
    serde_json::to_vec_pretty(&value).map_err(|e| e.to_string())
}

pub fn decode_remote(b: &[u8], key: Option<&[u8; 32]>) -> Result<Note, String> {
    let mut value: serde_json::Value = serde_json::from_slice(b).map_err(|e| e.to_string())?;
    if let Some(version) = value.get("body_encryption_version") {
        let key = key.ok_or_else(|| "note is encrypted but no PIN is configured".to_string())?;
        if version.as_u64() != Some(1) {
            return Err("unsupported encrypted note version".to_string());
        }
        let id = value["id"]
            .as_str()
            .ok_or_else(|| "encrypted note has no id".to_string())?;
        let check_blob = value["body_key_check"]
            .as_str()
            .ok_or_else(|| "encrypted note has no key check".to_string())?;
        let check = crate::secret::open_segment(key, id, check_blob)
            .map_err(|_| "incorrect PIN".to_string())?;
        if check != "draftnote-key-check-v1" {
            return Err("incorrect PIN".to_string());
        }
        let segments = value["body"]
            .as_array()
            .ok_or_else(|| "encrypted note body is not an array".to_string())?;
        let mut body = String::new();
        for segment in segments {
            let blob = segment
                .as_str()
                .ok_or_else(|| "invalid encrypted segment".to_string())?;
            body.push_str(
                &crate::secret::open_segment(key, id, blob)
                    .map_err(|_| "incorrect PIN".to_string())?,
            );
        }
        value["body"] = serde_json::Value::String(body);
        if let Some(object) = value.as_object_mut() {
            object.remove("body_encryption_version");
            object.remove("body_key_check");
        }
    } else if let Some(segments) = value.get("body").and_then(serde_json::Value::as_array) {
        if key.is_some() {
            return Err("remote note is not encrypted".to_string());
        }
        let mut body = String::new();
        for segment in segments {
            body.push_str(
                segment
                    .as_str()
                    .ok_or_else(|| "invalid plaintext segment".to_string())?,
            );
        }
        value["body"] = serde_json::Value::String(body);
    } else if key.is_some() {
        return Err("remote note is not encrypted".to_string());
    }
    serde_json::from_value(value).map_err(|e| e.to_string())
}

#[derive(Serialize, Deserialize)]
struct EncryptedBody {
    version: u8,
    check: String,
    segments: Vec<String>,
}

fn encrypt_body_segments(id: &str, body: &str, key: &[u8; 32]) -> Result<EncryptedBody, String> {
    let segments = body_segments(body)
        .into_iter()
        .map(|s| crate::secret::seal_segment(key, id, s))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    let wire = EncryptedBody {
        version: 1,
        check: crate::secret::seal_segment(key, id, "draftnote-key-check-v1")
            .map_err(|e| e.to_string())?,
        segments,
    };
    Ok(wire)
}

fn body_segments(body: &str) -> Vec<&str> {
    if body.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut start = 0;
    let mut line_start = 0;
    let bytes = body.as_bytes();
    while line_start < bytes.len() {
        let line_end = body[line_start..]
            .find('\n')
            .map(|n| line_start + n + 1)
            .unwrap_or(bytes.len());
        let line = &body[line_start..line_end];
        let content = line.strip_suffix('\n').unwrap_or(line);
        if content.trim().is_empty() && line_end < bytes.len() {
            out.push(&body[start..line_end]);
            start = line_end;
        }
        line_start = line_end;
    }
    if start < body.len() {
        out.push(&body[start..]);
    }
    out
}

fn normalize_line_endings(s: &str) -> String {
    s.replace("\r\n", "\n").replace('\r', "\n")
}

impl Note {
    pub fn new(
        id: String,
        title: String,
        tags: Vec<String>,
        created: DateTime<Utc>,
        updated: DateTime<Utc>,
        body: String,
    ) -> Note {
        Note {
            id,
            title,
            tags,
            created,
            updated,
            body,
            pinned: false,
            trashed: false,
            trashed_at: None,
            filetype: String::new(),
        }
    }

    pub fn encode(&self) -> Result<Vec<u8>, serde_json::Error> {
        let mut c = self.clone();
        c.body = normalize_line_endings(&c.body);
        let bytes = serde_json::to_vec_pretty(&c)?;
        Ok(escape_html(bytes))
    }

    pub fn has_tag(&self, tag: &str) -> bool {
        self.tags.iter().any(|t| t == tag)
    }

    pub fn meta(&self) -> NoteMeta {
        NoteMeta {
            id: self.id.clone(),
            title: meta_title(self),
            tags: self.tags.clone(),
            created: self.created,
            updated: self.updated,
            pinned: self.pinned,
            trashed: self.trashed,
            trashed_at: self.trashed_at,
            has_conflict: has_conflict_markers(&self.body),
            sync_failed: false,
            filetype: self.filetype.clone(),
        }
    }
}

impl NoteMeta {
    pub fn has_tag(&self, tag: &str) -> bool {
        self.tags.iter().any(|t| t == tag)
    }
}

pub fn first_line_title(body: &str) -> String {
    for raw in body.split('\n') {
        if raw.trim().is_empty() {
            continue;
        }
        let mut line = raw.trim_start_matches([' ', '\t']);
        while let Some(stripped) = line.strip_prefix('#') {
            line = stripped;
        }
        return line.trim().to_string();
    }
    String::new()
}

fn meta_title(n: &Note) -> String {
    match n.filetype.as_str() {
        "json" | "sh" => n.title.clone(),
        _ => {
            let t = first_line_title(&n.body);
            if !t.is_empty() { t } else { n.title.clone() }
        }
    }
}

fn has_conflict_markers(body: &str) -> bool {
    let mut has_local = false;
    let mut has_remote = false;
    for line in body.split('\n') {
        if line == "<<<<<<< local version" {
            has_local = true;
        } else if line == ">>>>>>> remote version" {
            has_remote = true;
        }
        if has_local && has_remote {
            return true;
        }
    }
    false
}

pub fn filter<'a>(notes: &'a [Note], tag: &str) -> Vec<&'a Note> {
    notes.iter().filter(|n| n.has_tag(tag)).collect()
}

pub fn filter_meta<'a>(metas: &'a [NoteMeta], tag: &str) -> Vec<&'a NoteMeta> {
    metas.iter().filter(|m| m.has_tag(tag)).collect()
}

pub fn all_tags(notes: &[Note]) -> Vec<String> {
    let mut set: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for n in notes {
        for t in &n.tags {
            set.insert(t.clone());
        }
    }
    set.into_iter().collect()
}

pub fn all_meta_tags(metas: &[NoteMeta]) -> Vec<String> {
    let mut set: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for m in metas {
        for t in &m.tags {
            set.insert(t.clone());
        }
    }
    set.into_iter().collect()
}
