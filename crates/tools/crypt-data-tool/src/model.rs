use std::sync::Arc;

pub use crypt_data::DEFAULT_LIMIT;
use crypt_data::{DEFAULT_KEY, HEADER_SIZE, MAGIC};

use crate::processing::{self, TransformMode};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceKind {
    Raw,
    Wrapped,
}

impl SourceKind {
    pub const fn label_key(self) -> &'static str {
        match self {
            Self::Raw => "converter.raw",
            Self::Wrapped => "converter.wrapped",
        }
    }

    pub const fn operation_key(self) -> &'static str {
        match self {
            Self::Raw => "converter.encrypt",
            Self::Wrapped => "converter.decrypt",
        }
    }

    const fn mode(self) -> TransformMode {
        match self {
            Self::Raw => TransformMode::Encrypt,
            Self::Wrapped => TransformMode::Decrypt,
        }
    }
}

#[derive(Clone)]
pub struct CryptDocument {
    pub name: String,
    pub source: Arc<[u8]>,
    pub source_kind: SourceKind,
    pub declared_raw_size: Option<usize>,
}

#[derive(Clone)]
pub struct CryptTab {
    pub id: u64,
    pub document: Arc<CryptDocument>,
    pub key: String,
    pub limit: usize,
    pub result: Option<Arc<[u8]>>,
    built_key: String,
    built_limit: usize,
}

impl PartialEq for CryptTab {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
            && Arc::ptr_eq(&self.document, &other.document)
            && self.key == other.key
            && self.limit == other.limit
            && option_arc_ptr_eq(&self.result, &other.result)
            && self.built_key == other.built_key
            && self.built_limit == other.built_limit
    }
}

impl CryptTab {
    pub fn new(id: u64, name: String, bytes: Vec<u8>) -> Self {
        let source_kind = detect_source_kind(&bytes);
        let declared_raw_size = declared_raw_size(&bytes);
        Self {
            id,
            document: Arc::new(CryptDocument {
                name,
                source: Arc::from(bytes),
                source_kind,
                declared_raw_size,
            }),
            key: String::from_utf8_lossy(DEFAULT_KEY).into_owned(),
            limit: DEFAULT_LIMIT,
            result: None,
            built_key: String::new(),
            built_limit: DEFAULT_LIMIT,
        }
    }

    pub fn dirty(&self) -> bool {
        self.result.is_none() || self.key != self.built_key || self.limit != self.built_limit
    }

    pub async fn transform(&self) -> Result<Vec<u8>, String> {
        processing::transform(
            self.document.source.clone(),
            self.document.source_kind.mode(),
            self.key.as_bytes().to_vec(),
            self.limit,
        )
        .await
    }

    pub fn set_result(&mut self, bytes: Vec<u8>, key: String, limit: usize) {
        self.result = Some(Arc::from(bytes));
        self.built_key = key;
        self.built_limit = limit;
    }

    pub fn output_name(&self) -> String {
        output_name(&self.document.name, self.document.source_kind)
    }
}

fn option_arc_ptr_eq(left: &Option<Arc<[u8]>>, right: &Option<Arc<[u8]>>) -> bool {
    match (left, right) {
        (Some(left), Some(right)) => Arc::ptr_eq(left, right),
        (None, None) => true,
        _ => false,
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct PreviewLine {
    pub offset: String,
    pub bytes: String,
    pub ascii: String,
}

pub fn preview_lines(data: &[u8]) -> Vec<PreviewLine> {
    data[..data.len().min(128)]
        .chunks(16)
        .enumerate()
        .map(|(index, chunk)| PreviewLine {
            offset: format!("{:08X}", index * 16),
            bytes: chunk
                .iter()
                .map(|byte| format!("{byte:02X}"))
                .collect::<Vec<_>>()
                .join(" "),
            ascii: chunk
                .iter()
                .map(|byte| {
                    if byte.is_ascii_graphic() || *byte == b' ' {
                        char::from(*byte)
                    } else {
                        '·'
                    }
                })
                .collect(),
        })
        .collect()
}

fn detect_source_kind(bytes: &[u8]) -> SourceKind {
    if bytes.starts_with(&MAGIC) {
        SourceKind::Wrapped
    } else {
        SourceKind::Raw
    }
}

fn declared_raw_size(bytes: &[u8]) -> Option<usize> {
    if bytes.len() < HEADER_SIZE || !bytes.starts_with(&MAGIC) {
        return None;
    }
    let value = u64::from_le_bytes(bytes[MAGIC.len()..HEADER_SIZE].try_into().ok()?);
    usize::try_from(value).ok()
}

pub fn output_kind_key(tab: &CryptTab) -> &'static str {
    match tab.document.source_kind {
        SourceKind::Wrapped => "converter.raw",
        SourceKind::Raw
            if tab.document.source.len() >= tab.limit
                || tab
                    .result
                    .as_deref()
                    .is_some_and(|bytes| bytes.starts_with(&MAGIC)) =>
        {
            "converter.wrapped"
        }
        SourceKind::Raw => "converter.passthrough",
    }
}

fn output_name(name: &str, kind: SourceKind) -> String {
    match kind {
        SourceKind::Raw => {
            if name.to_ascii_lowercase().ends_with(".cdat") {
                format!("{}.encrypted.cdat", &name[..name.len() - 5])
            } else {
                format!("{name}.cdat")
            }
        }
        SourceKind::Wrapped => {
            if name.to_ascii_lowercase().ends_with(".cdat") {
                let stem = &name[..name.len() - 5];
                if stem.is_empty() {
                    "decrypted.bin".to_string()
                } else {
                    stem.to_string()
                }
            } else {
                format!("{name}.decrypted")
            }
        }
    }
}

pub fn format_bytes(bytes: usize) -> String {
    const UNITS: [&str; 4] = ["B", "KiB", "MiB", "GiB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} {}", UNITS[unit])
    } else {
        format!("{value:.2} {}", UNITS[unit])
    }
}

pub fn glyph_path(name: &str) -> &'static str {
    match name {
        "file" => "M6 3h8l4 4v14H6zM14 3v5h5",
        "open" => "M3 7h6l2 2h10v10H3zM3 7V5h7l2 2",
        "add" => "M12 5v14M5 12h14",
        "close" => "M7 7l10 10M17 7L7 17",
        "lock" => "M7 11V8a5 5 0 0 1 10 0v3M5 11h14v10H5z",
        "unlock" => "M8 11V8a4 4 0 0 1 7.7-1.5M5 11h14v10H5z",
        "key" => "M14 9a5 5 0 1 1-1 6l-4 4H6v-3H3v-3l4-4a5 5 0 0 1 7 0z",
        "download" => "M12 3v12M7 10l5 5 5-5M5 20h14",
        "output" => "M5 4h10l4 4v12H5zM15 4v5h5M9 14h6M12 11v6",
        "type" => "M4 6h16M8 6v14M16 6v14M6 20h4M14 20h4",
        "limit" => "M4 8V5h3M17 5h3v3M20 16v3h-3M7 19H4v-3M8 12h8",
        "swap" => "M4 8h14M14 4l4 4-4 4M20 16H6M10 12l-4 4 4 4",
        "settings" => "M4 7h10M18 7h2M4 17h2M10 17h10M14 4v6M6 14v6",
        "code" => "M8 9l-4 3 4 3M16 9l4 3-4 3M14 5l-4 14",
        "eye" => "M2 12s4-6 10-6 10 6 10 6-4 6-10 6S2 12 2 12zM12 9a3 3 0 1 0 0 6 3 3 0 0 0 0-6z",
        "eye-off" => {
            "M3 3l18 18M10.6 6.2A10.5 10.5 0 0 1 12 6c6 0 10 6 10 6a17 17 0 0 1-2.3 2.9M6.2 6.2C3.5 8 2 12 2 12s4 6 10 6a9.8 9.8 0 0 0 3.8-.8M9.9 9.9a3 3 0 0 0 4.2 4.2"
        }
        _ => "M4 12h16",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_magic_and_reads_declared_size() {
        let raw = vec![1; DEFAULT_LIMIT];
        let encoded = crypt_data::encrypt(&raw, DEFAULT_KEY).unwrap();
        assert_eq!(detect_source_kind(&encoded), SourceKind::Wrapped);
        assert_eq!(declared_raw_size(&encoded), Some(raw.len()));
        assert_eq!(detect_source_kind(&raw), SourceKind::Raw);
    }

    #[test]
    fn output_names_follow_cdat_conventions() {
        assert_eq!(output_name("data.bin", SourceKind::Raw), "data.bin.cdat");
        assert_eq!(output_name("data.cdat", SourceKind::Wrapped), "data");
        assert_eq!(
            output_name("data.bin", SourceKind::Wrapped),
            "data.bin.decrypted"
        );
    }

    #[test]
    fn preview_is_bounded() {
        let data = vec![0; 1024];
        assert_eq!(preview_lines(&data).len(), 8);
    }

    #[test]
    fn output_kind_forecasts_wrapping_before_processing() {
        let large = CryptTab::new(1, "large.bin".to_string(), vec![0; DEFAULT_LIMIT]);
        let small = CryptTab::new(2, "small.bin".to_string(), vec![0; DEFAULT_LIMIT - 1]);
        assert_eq!(output_kind_key(&large), "converter.wrapped");
        assert_eq!(output_kind_key(&small), "converter.passthrough");
    }
}
