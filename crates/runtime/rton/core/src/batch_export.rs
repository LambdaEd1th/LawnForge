use std::collections::HashSet;
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

use crate::{
    DecodedDocument, EncodeOptions, TextFormat, WorkerDocumentSource,
    decode_worker_document_source, encode_rton_bytes, value_to_text,
};

pub const BATCH_SOURCE_LIMIT: usize = 32 * 1024 * 1024;
const BATCH_ENTRY_LIMIT: usize = 64 * 1024 * 1024;
const BATCH_ZIP_LIMIT: usize = 256 * 1024 * 1024;

/// One sequential batch. Encoded entries are appended immediately instead of
/// accumulating a second list of every successfully converted file.
pub struct BatchZipBuilder {
    archive: ZipArchiveBuilder,
    mode: BatchExportMode,
    options: EncodeOptions,
    // Includes headers and the central directory, even before those are written.
    zip_size: usize,
}

impl BatchZipBuilder {
    pub fn new(mode: BatchExportMode, options: EncodeOptions) -> Self {
        Self {
            archive: ZipArchiveBuilder::new(),
            mode,
            options,
            zip_size: 22, // End of central directory.
        }
    }

    /// A rejected entry does not modify the existing archive.
    pub fn push(
        &mut self,
        path: &str,
        bytes: Vec<u8>,
        format: Option<TextFormat>,
    ) -> Result<(), String> {
        self.push_with_original(path, bytes, format, None)
    }

    pub fn push_with_original(
        &mut self,
        path: &str,
        bytes: Vec<u8>,
        format: Option<TextFormat>,
        original: Option<Vec<u8>>,
    ) -> Result<(), String> {
        if path.len() > u16::MAX as usize
            || path.split('/').any(|name| {
                name.is_empty()
                    || name.ends_with(['.', ' '])
                    || name
                        .chars()
                        .any(|c| c.is_control() || r#"\:*?"<>|"#.contains(c))
            })
        {
            return Err("Unsafe or oversized ZIP path".into());
        }
        if bytes.len() > BATCH_SOURCE_LIMIT
            || original
                .as_ref()
                .is_some_and(|data| data.len() > BATCH_SOURCE_LIMIT)
        {
            return Err("RTON batch source exceeds 32 MiB".into());
        }
        let bytes = encode_entry(bytes, format, original, self.mode, self.options)?;
        if bytes.len() > BATCH_ENTRY_LIMIT {
            return Err("Encoded RTON batch entry exceeds 64 MiB".into());
        }
        let next_size = self.zip_size + 30 + 46 + path.len() * 2 + bytes.len();
        if next_size > BATCH_ZIP_LIMIT {
            return Err("RTON batch ZIP exceeds 256 MiB".into());
        }
        self.archive.push_entry(path, &bytes)?;
        self.zip_size = next_size;
        Ok(())
    }

    pub fn finish(self) -> Result<Vec<u8>, String> {
        self.archive.finish()
    }
}

pub fn encode_batch_export_bytes(
    bytes: Vec<u8>,
    format: Option<TextFormat>,
    mode: BatchExportMode,
    options: EncodeOptions,
) -> Result<Vec<u8>, String> {
    encode_entry(bytes, format, None, mode, options)
}

fn encode_entry(
    bytes: Vec<u8>,
    format: Option<TextFormat>,
    original: Option<Vec<u8>>,
    mode: BatchExportMode,
    options: EncodeOptions,
) -> Result<Vec<u8>, String> {
    let source = match format {
        Some(format) => {
            let text = String::from_utf8(bytes)
                .unwrap_or_else(|error| String::from_utf8_lossy(error.as_bytes()).into_owned());
            match original {
                Some(original) => WorkerDocumentSource::EditedText {
                    text,
                    format,
                    original,
                },
                None => WorkerDocumentSource::Text { text, format },
            }
        }
        None => WorkerDocumentSource::RtonBytes(bytes),
    };
    if mode == BatchExportMode::Rton {
        return crate::worker_protocol::encode_worker_rton(source, options)
            .map_err(|error| error.to_string());
    }
    let doc = decode_worker_document_source(source).map_err(|error| error.to_string())?;
    encode_batch_export_document(&doc, mode, options)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BatchExportMode {
    Rton,
    Json,
    Yaml,
    Toml,
}

impl BatchExportMode {
    pub const ALL: [Self; 4] = [Self::Rton, Self::Json, Self::Yaml, Self::Toml];

    pub fn label(self) -> &'static str {
        match self {
            Self::Rton => "RTON",
            Self::Json => "JSON",
            Self::Yaml => "YAML",
            Self::Toml => "TOML",
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Self::Rton => "rton",
            Self::Json => "json",
            Self::Yaml => "yaml",
            Self::Toml => "toml",
        }
    }

    pub fn text_format(self) -> Option<TextFormat> {
        match self {
            Self::Rton => None,
            Self::Json => Some(TextFormat::Json),
            Self::Yaml => Some(TextFormat::Yaml),
            Self::Toml => Some(TextFormat::Toml),
        }
    }

    pub fn archive_token(self) -> &'static str {
        self.extension()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZipFileEntry {
    pub path: String,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Default)]
pub struct ZipArchiveBuilder {
    output: Vec<u8>,
    central_parts: Vec<Vec<u8>>,
    entry_count: usize,
}

impl ZipArchiveBuilder {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push_entry(&mut self, path: &str, bytes: &[u8]) -> Result<(), String> {
        if self.entry_count >= u16::MAX as usize {
            return Err("ZIP archive has too many entries".to_string());
        }

        let name_bytes = path.as_bytes();
        if name_bytes.len() > u16::MAX as usize {
            return Err(format!("ZIP path is too long: {path}"));
        }

        let offset = self.output.len();
        assert_zip_u32(bytes.len(), "ZIP entry is too large")?;
        assert_zip_u32(offset, "ZIP archive is too large")?;
        let crc = crc32(bytes);
        let (dos_time, dos_date) = zip_dos_datetime();

        push_zip_u32(&mut self.output, 0x04034b50);
        push_zip_u16(&mut self.output, 20);
        push_zip_u16(&mut self.output, 0x0800);
        push_zip_u16(&mut self.output, 0);
        push_zip_u16(&mut self.output, dos_time);
        push_zip_u16(&mut self.output, dos_date);
        push_zip_u32(&mut self.output, crc);
        push_zip_u32(&mut self.output, bytes.len() as u32);
        push_zip_u32(&mut self.output, bytes.len() as u32);
        push_zip_u16(&mut self.output, name_bytes.len() as u16);
        push_zip_u16(&mut self.output, 0);
        self.output.extend_from_slice(name_bytes);
        self.output.extend_from_slice(bytes);

        let mut central_header = Vec::with_capacity(46 + name_bytes.len());
        push_zip_u32(&mut central_header, 0x02014b50);
        push_zip_u16(&mut central_header, 20);
        push_zip_u16(&mut central_header, 20);
        push_zip_u16(&mut central_header, 0x0800);
        push_zip_u16(&mut central_header, 0);
        push_zip_u16(&mut central_header, dos_time);
        push_zip_u16(&mut central_header, dos_date);
        push_zip_u32(&mut central_header, crc);
        push_zip_u32(&mut central_header, bytes.len() as u32);
        push_zip_u32(&mut central_header, bytes.len() as u32);
        push_zip_u16(&mut central_header, name_bytes.len() as u16);
        push_zip_u16(&mut central_header, 0);
        push_zip_u16(&mut central_header, 0);
        push_zip_u16(&mut central_header, 0);
        push_zip_u16(&mut central_header, 0);
        push_zip_u32(&mut central_header, 0);
        push_zip_u32(&mut central_header, offset as u32);
        central_header.extend_from_slice(name_bytes);
        self.central_parts.push(central_header);
        self.entry_count += 1;
        Ok(())
    }

    pub fn finish(mut self) -> Result<Vec<u8>, String> {
        let central_offset = self.output.len();
        let central_size = byte_len_of_parts(&self.central_parts)?;
        assert_zip_u32(central_offset, "ZIP archive is too large")?;
        assert_zip_u32(central_size, "ZIP central directory is too large")?;

        self.output.reserve(central_size.saturating_add(22));
        for part in self.central_parts {
            self.output.extend_from_slice(&part);
        }
        push_zip_u32(&mut self.output, 0x06054b50);
        push_zip_u16(&mut self.output, 0);
        push_zip_u16(&mut self.output, 0);
        push_zip_u16(&mut self.output, self.entry_count as u16);
        push_zip_u16(&mut self.output, self.entry_count as u16);
        push_zip_u32(&mut self.output, central_size as u32);
        push_zip_u32(&mut self.output, central_offset as u32);
        push_zip_u16(&mut self.output, 0);

        Ok(self.output)
    }
}

pub fn encode_batch_export_document(
    doc: &DecodedDocument,
    mode: BatchExportMode,
    options: EncodeOptions,
) -> Result<Vec<u8>, String> {
    if let Some(format) = mode.text_format() {
        value_to_text(&doc.value, format)
            .map(|text| text.into_bytes())
            .map_err(|error| error.to_string())
    } else {
        encode_rton_bytes(&doc.value, options).map_err(|error| error.to_string())
    }
}

pub fn batch_output_path(path: &str, mode: BatchExportMode) -> String {
    let normalized = path.replace('\\', "/");
    let base = strip_known_rton_extension(&normalized);
    format!("{base}.{}", mode.extension())
}

fn strip_known_rton_extension(path: &str) -> String {
    let Some((stem, extension)) = path.rsplit_once('.') else {
        return non_empty_zip_path(path);
    };
    match extension.to_ascii_lowercase().as_str() {
        "rton" | "json" | "yaml" | "yml" | "toml" => non_empty_zip_path(stem),
        _ => non_empty_zip_path(path),
    }
}

fn non_empty_zip_path(path: &str) -> String {
    let cleaned = path.trim_matches('/').replace("//", "/");
    if cleaned.is_empty() {
        "rton".to_string()
    } else {
        cleaned
    }
}

pub fn unique_zip_path(path: &str, used_paths: &mut HashSet<String>) -> String {
    let clean_path = non_empty_zip_path(path);
    if used_paths.insert(clean_path.clone()) {
        return clean_path;
    }

    let slash_index = clean_path.rfind('/');
    let (directory, leaf) = slash_index
        .map(|index| (&clean_path[..=index], &clean_path[index + 1..]))
        .unwrap_or(("", clean_path.as_str()));
    let dot_index = leaf.rfind('.');
    let (stem, extension) = dot_index
        .map(|index| (&leaf[..index], &leaf[index..]))
        .unwrap_or((leaf, ""));
    for index in 2.. {
        let candidate = format!("{directory}{stem}-{index}{extension}");
        if used_paths.insert(candidate.clone()) {
            return candidate;
        }
    }
    unreachable!("unique zip path loop should always return")
}

pub fn create_zip_archive(entries: Vec<ZipFileEntry>) -> Result<Vec<u8>, String> {
    let mut archive = ZipArchiveBuilder::new();
    for entry in entries {
        archive.push_entry(&entry.path, &entry.bytes)?;
    }
    archive.finish()
}

fn byte_len_of_parts(parts: &[Vec<u8>]) -> Result<usize, String> {
    parts.iter().try_fold(0usize, |total, part| {
        total
            .checked_add(part.len())
            .ok_or_else(|| "ZIP archive is too large".to_string())
    })
}

fn assert_zip_u32(value: usize, message: &str) -> Result<(), String> {
    if value > u32::MAX as usize {
        Err(message.to_string())
    } else {
        Ok(())
    }
}

fn push_zip_u16(output: &mut Vec<u8>, value: u16) {
    output.extend_from_slice(&value.to_le_bytes());
}

fn push_zip_u32(output: &mut Vec<u8>, value: u32) {
    output.extend_from_slice(&value.to_le_bytes());
}

fn zip_dos_datetime() -> (u16, u16) {
    let time = 0;
    let date = ((2026 - 1980) << 9) | (1 << 5) | 1;
    (time, date)
}

fn crc32(bytes: &[u8]) -> u32 {
    static TABLE: OnceLock<[u32; 256]> = OnceLock::new();
    let table = TABLE.get_or_init(create_crc32_table);
    let mut crc = 0xffff_ffff;
    for byte in bytes {
        crc = (crc >> 8) ^ table[((crc ^ u32::from(*byte)) & 0xff) as usize];
    }
    crc ^ 0xffff_ffff
}

fn create_crc32_table() -> [u32; 256] {
    let mut table = [0u32; 256];
    for (index, slot) in table.iter_mut().enumerate() {
        let mut value = index as u32;
        for _ in 0..8 {
            value = if value & 1 == 1 {
                0xedb8_8320 ^ (value >> 1)
            } else {
                value >> 1
            };
        }
        *slot = value;
    }
    table
}

#[cfg(test)]
mod batch_zip_tests {
    use super::*;
    use crate::{BinaryEncoding, ENCRYPTED_RTON_PREFIX, decode_rton_bytes};

    fn stored_entries(archive: &[u8]) -> Vec<(&str, &[u8])> {
        let mut offset = 0;
        let mut entries = Vec::new();
        while archive[offset..].starts_with(&0x04034b50_u32.to_le_bytes()) {
            let header = &archive[offset..offset + 30];
            assert_eq!(u16::from_le_bytes(header[8..10].try_into().unwrap()), 0);
            let size = u32::from_le_bytes(header[18..22].try_into().unwrap()) as usize;
            let name = u16::from_le_bytes(header[26..28].try_into().unwrap()) as usize;
            assert_eq!(u16::from_le_bytes(header[28..30].try_into().unwrap()), 0);
            let start = offset + 30;
            let data = start + name;
            offset = data + size;
            entries.push((
                std::str::from_utf8(&archive[start..data]).unwrap(),
                &archive[data..offset],
            ));
        }
        assert!(archive[offset..].starts_with(&0x02014b50_u32.to_le_bytes()));
        assert!(archive[archive.len() - 22..].starts_with(&0x06054b50_u32.to_le_bytes()));
        entries
    }

    #[test]
    fn switching_sizing_and_batching_share_the_client_array_layout() {
        use crate::{
            WorkerEditorMode, WorkerModeSwitchRequest, WorkerRtonSizeRequest, WorkerSurface,
            perform_worker_mode_switch, perform_worker_rton_size, wrap_rton_hex,
        };
        let plain = b"RTON\x01\0\0\0\x90\x01k\x86\xfd\x03\x01\xfe\xffDONE";
        let indexed = serde_rton::transcode_to_indexed(plain).unwrap();
        assert_eq!(&indexed[22..26], &3u32.to_le_bytes());
        for encrypted in [false, true] {
            let encode_options = EncodeOptions {
                encoding: BinaryEncoding::Indexed,
                encrypted,
            };
            let expected = if encrypted {
                wrap_rton_hex(&indexed).unwrap()
            } else {
                indexed.clone()
            };
            let input = if encrypted {
                wrap_rton_hex(plain).unwrap()
            } else {
                plain.to_vec()
            };
            let source = WorkerDocumentSource::RtonBytes(input.clone());
            let switched = perform_worker_mode_switch(WorkerModeSwitchRequest {
                source: source.clone(),
                target_mode: WorkerEditorMode::RtonHex,
                encode_options,
            })
            .unwrap();
            assert_eq!(switched.surface, WorkerSurface::RtonBytes(expected.clone()));
            let size = perform_worker_rton_size(WorkerRtonSizeRequest {
                source,
                encode_options,
            })
            .unwrap();
            assert_eq!(size.byte_len, expected.len());
            let mut batch = BatchZipBuilder::new(BatchExportMode::Rton, encode_options);
            batch.push("k.rton", input, None).unwrap();
            assert_eq!(
                stored_entries(&batch.finish().unwrap()),
                vec![("k.rton", expected.as_slice())]
            );
        }
    }

    #[test]
    fn batch_text_entries_keep_independent_binary_snapshots() {
        use serde_rton::Value;
        let object = |n| Value::Object(vec![("n".into(), n)]);
        let original = serde_rton::to_bytes(&object(Value::Int64(1))).unwrap();
        let mut batch = BatchZipBuilder::new(BatchExportMode::Rton, EncodeOptions::default());
        let text = br#"{"n":1}"#;
        batch
            .push_with_original(
                "old.rton",
                text.to_vec(),
                Some(TextFormat::Json),
                Some(original),
            )
            .unwrap();
        batch
            .push("new.rton", text.to_vec(), Some(TextFormat::Json))
            .unwrap();
        let zip = batch.finish().unwrap();
        let files = stored_entries(&zip);
        assert_eq!(
            decode_rton_bytes(files[0].1).unwrap().value,
            object(Value::Int64(1))
        );
        assert_eq!(
            decode_rton_bytes(files[1].1).unwrap().value,
            object(Value::Int32(1))
        );
    }

    #[test]
    fn batch_zip_keeps_successful_entries_after_an_entry_error() {
        let mut batch = BatchZipBuilder::new(
            BatchExportMode::Rton,
            EncodeOptions {
                encoding: BinaryEncoding::Indexed,
                encrypted: true,
            },
        );
        let input = br#"{"object":{"nested":true}}"#;
        batch
            .push("folder/first.rton", input.to_vec(), Some(TextFormat::Json))
            .unwrap();
        assert!(batch.push("bad.rton", vec![1, 2], None).is_err());
        for path in [
            "../outside.rton",
            "folder/.. /outside.rton",
            "/root.rton",
            "C:/bad.rton",
            "back\\slash.rton",
            "nested//empty.rton",
            "nul\0.rton",
        ] {
            assert!(
                batch
                    .push(path, input.to_vec(), Some(TextFormat::Json))
                    .is_err(),
                "{path:?}"
            );
        }
        batch
            .push("花园/last.rton", b"{}".to_vec(), Some(TextFormat::Json))
            .unwrap();
        let zip_size = batch.zip_size;
        let archive = batch.finish().unwrap();
        assert_eq!(archive.len(), zip_size);
        let entries = stored_entries(&archive);
        assert_eq!(
            entries.iter().map(|(name, _)| *name).collect::<Vec<_>>(),
            ["folder/first.rton", "花园/last.rton"]
        );
        assert!(
            entries
                .iter()
                .all(|(_, bytes)| bytes.starts_with(ENCRYPTED_RTON_PREFIX))
        );
        let doc = decode_rton_bytes(entries[0].1).unwrap();
        assert_eq!(doc.encoding_source, BinaryEncoding::Indexed);
        assert_eq!(
            doc.value,
            crate::parse_text(std::str::from_utf8(input).unwrap(), TextFormat::Json)
                .unwrap()
                .value
        );
    }

    #[test]
    fn a_rejected_archive_growth_does_not_append_bytes() {
        let mut batch = BatchZipBuilder::new(BatchExportMode::Json, EncodeOptions::default());
        batch
            .push("accepted.json", b"{}".to_vec(), Some(TextFormat::Json))
            .unwrap();
        // Approach the budget without allocating a 256 MiB ZIP fixture.
        batch.zip_size = BATCH_ZIP_LIMIT - 1;
        let error = batch
            .push("too-large.json", b"{}".to_vec(), Some(TextFormat::Json))
            .unwrap_err();
        assert!(error.contains("256 MiB"));
        let archive = batch.finish().unwrap();
        assert_eq!(
            stored_entries(&archive),
            vec![("accepted.json", b"{}".as_slice())]
        );
    }
}
