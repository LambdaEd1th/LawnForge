use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::value_tree::{flatten_expanded_value_tree_bounded, search_value_tree_bounded};
use crate::{
    BatchExportMode, DecodedDocument, ENCRYPTED_RTON_PREFIX, EncodeOptions, HexSearchResult,
    Result, TextFormat, TreeRows, ValueSearchResult, ValueStats, decode_rton_bytes,
    encode_rton_bytes, find_hex_search_result, locate_rton_value_offset, locate_value_path_in_text,
    parse_text, value_to_text,
};

pub const INSPECTOR_QUERY_LIMIT: usize = 128;
const INSPECTOR_MATCH_LIMIT: usize = 256;
const INSPECTOR_SCAN_LIMIT: usize = 250_000;
pub const INSPECTOR_PATH_LIMIT: usize = 4_096;
pub const INSPECTOR_EXPANDED_PATH_LIMIT: usize = crate::TREE_ROW_LIMIT;
const INSPECTOR_TREE_DEPTH_LIMIT: usize = 256;
pub const INSPECTOR_SOURCE_LIMIT: usize = 32 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WorkerEditorMode {
    RtonHex,
    Json,
    Yaml,
    Toml,
}

impl WorkerEditorMode {
    pub fn text_format(self) -> Option<TextFormat> {
        match self {
            Self::RtonHex => None,
            Self::Json => Some(TextFormat::Json),
            Self::Yaml => Some(TextFormat::Yaml),
            Self::Toml => Some(TextFormat::Toml),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum WorkerDocumentSource {
    RtonBytes(#[serde(with = "serde_bytes")] Vec<u8>),
    Text {
        text: String,
        format: TextFormat,
    },
    /// A text projection of an open binary snapshot. Only conversions back
    /// to RTON need this data. Inspector traffic stays text-only.
    EditedText {
        text: String,
        format: TextFormat,
        #[serde(with = "serde_bytes")]
        original: Vec<u8>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum WorkerSurface {
    RtonBytes(#[serde(with = "serde_bytes")] Vec<u8>),
    Text {
        text: String,
        byte_count: usize,
        line_count: usize,
        format: TextFormat,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkerModeSwitchRequest {
    pub source: WorkerDocumentSource,
    pub target_mode: WorkerEditorMode,
    pub encode_options: EncodeOptions,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkerModeSwitchResponse {
    #[serde(default)]
    pub compatibility: Option<crate::RtonCompatibilityIssue>,
    pub stats: ValueStats,
    pub surface: WorkerSurface,
    pub tree_rows: TreeRows,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkerParseRequest {
    pub source: WorkerDocumentSource,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkerParseResponse {
    #[serde(default)]
    pub compatibility: Option<crate::RtonCompatibilityIssue>,
    pub stats: ValueStats,
    pub tree_rows: TreeRows,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkerRtonSizeRequest {
    pub source: WorkerDocumentSource,
    pub encode_options: EncodeOptions,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkerRtonSizeResponse {
    pub byte_len: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkerTextSurfaceRequest {
    #[serde(with = "serde_bytes")]
    pub bytes: Vec<u8>,
    pub format: TextFormat,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkerTextSurfaceResponse {
    pub surface: WorkerSurface,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum WorkerInspectRequest {
    Index {
        source: WorkerDocumentSource,
    },
    Search {
        source: WorkerDocumentSource,
        query: String,
    },
    LocateText {
        text: String,
        format: TextFormat,
        path: String,
    },
    LocateBytes {
        #[serde(with = "serde_bytes")]
        bytes: Vec<u8>,
        path: String,
    },
    /// Reproject the document using the same canonical paths as the initial index.
    Tree {
        source: WorkerDocumentSource,
        expanded_paths: Vec<String>,
    },
}

impl WorkerInspectRequest {
    /// Reject oversized work before posting a browser Worker message as
    /// well as at the worker boundary.
    pub fn validate(&self) -> Result<()> {
        match self {
            Self::Index { source } => check_inspector_document_size(source)?,
            Self::Search { source, query } => {
                check_inspector_document_size(source)?;
                if query.chars().take(INSPECTOR_QUERY_LIMIT + 1).count() > INSPECTOR_QUERY_LIMIT {
                    return Err(crate::CoreError::InvalidWorkerRequest(format!(
                        "Inspector query exceeds {INSPECTOR_QUERY_LIMIT} characters"
                    )));
                }
            }
            Self::LocateText { text, path, .. } => {
                check_inspector_source_size(text.len())?;
                check_inspector_path_size(path)?;
            }
            Self::LocateBytes { bytes, path } => {
                check_inspector_source_size(bytes.len())?;
                check_inspector_path_size(path)?;
            }
            Self::Tree {
                source,
                expanded_paths,
            } => {
                check_inspector_document_size(source)?;
                if expanded_paths.len() > INSPECTOR_EXPANDED_PATH_LIMIT {
                    return Err(crate::CoreError::InvalidWorkerRequest(format!(
                        "Inspector tree exceeds {INSPECTOR_EXPANDED_PATH_LIMIT} expanded paths"
                    )));
                }
                for path in expanded_paths {
                    check_inspector_path_size(path)?;
                }
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum WorkerInspectResponse {
    Index {
        stats: ValueStats,
        rows: TreeRows,
    },
    Search(ValueSearchResult),
    LocateText(Option<WorkerInspectorPosition>),
    /// Zero-based offset into the supplied hex snapshot, not a decoded copy.
    LocateBytes(Option<usize>),
    Tree(TreeRows),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkerInspectorPosition {
    /// As reported by the existing text locator (1-based).
    pub line: usize,
    /// NSH's editor positions use UTF-16, not the locator's byte columns.
    pub utf16_column: usize,
}

pub fn perform_worker_inspect(request: WorkerInspectRequest) -> Result<WorkerInspectResponse> {
    request.validate()?;
    match request {
        WorkerInspectRequest::Index { source } => {
            let doc = decode_worker_document_source(source)?;
            let rows = inspector_tree_rows(&doc, &default_worker_expanded_paths());
            Ok(WorkerInspectResponse::Index {
                stats: doc.stats,
                rows,
            })
        }
        WorkerInspectRequest::Search { source, query } => {
            let document = decode_worker_document_source(source)?;
            Ok(WorkerInspectResponse::Search(search_value_tree_bounded(
                &document.value,
                &query,
                INSPECTOR_MATCH_LIMIT,
                INSPECTOR_SCAN_LIMIT,
                INSPECTOR_PATH_LIMIT,
            )))
        }
        WorkerInspectRequest::LocateText { text, format, path } => {
            let document = parse_text(&text, format)?;
            let position = locate_value_path_in_text(&document.value, &path, &text, format)
                .and_then(|position| {
                    let line = text.split('\n').nth(position.line.checked_sub(1)?)?;
                    let prefix = line.get(..position.column)?;
                    Some(WorkerInspectorPosition {
                        line: position.line,
                        utf16_column: prefix.encode_utf16().count(),
                    })
                });
            Ok(WorkerInspectResponse::LocateText(position))
        }
        WorkerInspectRequest::LocateBytes { bytes, path } => {
            // Offsets in the decrypted document do not locate RTON tags in
            // the raw encrypted wrapper displayed by the hex editor.
            let offset = locate_rton_value_offset(&bytes, &path);
            Ok(WorkerInspectResponse::LocateBytes(offset))
        }
        WorkerInspectRequest::Tree {
            source,
            expanded_paths,
        } => {
            let doc = decode_worker_document_source(source)?;
            // Only exact paths generated by the tree can match. Absent or stale
            // paths are harmless, including when an ancestor is collapsed.
            let expanded_paths = expanded_paths.into_iter().collect();
            Ok(WorkerInspectResponse::Tree(inspector_tree_rows(
                &doc,
                &expanded_paths,
            )))
        }
    }
}

fn inspector_tree_rows(document: &DecodedDocument, expanded_paths: &HashSet<String>) -> TreeRows {
    flatten_expanded_value_tree_bounded(
        &document.value,
        expanded_paths,
        crate::TREE_ROW_LIMIT,
        INSPECTOR_PATH_LIMIT,
        INSPECTOR_TREE_DEPTH_LIMIT,
    )
}

fn check_inspector_path_size(path: &str) -> Result<()> {
    if path.len() > INSPECTOR_PATH_LIMIT {
        return Err(crate::CoreError::InvalidWorkerRequest(format!(
            "Inspector path exceeds {INSPECTOR_PATH_LIMIT} bytes"
        )));
    }
    Ok(())
}

fn check_inspector_document_size(source: &WorkerDocumentSource) -> Result<()> {
    check_inspector_source_size(match source {
        WorkerDocumentSource::RtonBytes(bytes) => bytes.len(),
        WorkerDocumentSource::Text { text, .. } => text.len(),
        WorkerDocumentSource::EditedText { text, original, .. } => {
            text.len().saturating_add(original.len())
        }
    })
}

fn check_inspector_source_size(size: usize) -> Result<()> {
    if size > INSPECTOR_SOURCE_LIMIT {
        return Err(crate::CoreError::InvalidWorkerRequest(
            "Inspector search and navigation support sources up to 32 MiB".into(),
        ));
    }
    Ok(())
}

#[cfg(test)]
#[test]
fn inspector_source_limit_includes_the_boundary() {
    assert!(check_inspector_source_size(INSPECTOR_SOURCE_LIMIT).is_ok());
    assert!(check_inspector_source_size(INSPECTOR_SOURCE_LIMIT + 1).is_err());
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkerHexSearchRequest {
    /// A dedicated search Worker retains one raw byte snapshot. Later queries
    /// on the same immutable document can omit the source.
    #[serde(default, with = "serde_bytes")]
    pub source: Option<Vec<u8>>,
    #[serde(with = "serde_bytes")]
    pub pattern: Vec<u8>,
    pub ascii_insensitive: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkerHexSearchResponse {
    pub result: HexSearchResult,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct WorkerBatchZipStart {
    pub mode: BatchExportMode,
    pub encode_options: EncodeOptions,
}

#[derive(Serialize, Deserialize)]
pub struct WorkerBatchZipEntry {
    pub path: String,
    #[serde(with = "serde_bytes")]
    pub bytes: Vec<u8>,
    pub format: Option<TextFormat>,
    #[serde(default, with = "serde_bytes")]
    pub original: Option<Vec<u8>>,
}

#[derive(Serialize, Deserialize)]
pub struct WorkerBatchZipEntryResponse {
    pub error: Option<String>,
}

#[derive(Serialize, Deserialize)]
pub struct WorkerBatchZipResponse {
    #[serde(with = "serde_bytes")]
    pub bytes: Vec<u8>,
}

pub const WEB_RTON_CRYPTO_LIMIT: usize = 64 * 1024 * 1024;

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub enum WorkerRtonCryptoOperation {
    OpenEncrypted,
    WrapHex,
}

impl WorkerRtonCryptoOperation {
    pub const fn web_input_limit(self) -> usize {
        use crate::rton::RTON_CBC_BLOCK_LEN;
        match self {
            Self::OpenEncrypted => {
                WEB_RTON_CRYPTO_LIMIT.div_ceil(RTON_CBC_BLOCK_LEN) * RTON_CBC_BLOCK_LEN
                    + ENCRYPTED_RTON_PREFIX.len()
            }
            Self::WrapHex => WEB_RTON_CRYPTO_LIMIT,
        }
    }
}

#[derive(Serialize, Deserialize)]
pub struct WorkerRtonCryptoRequest {
    pub operation: WorkerRtonCryptoOperation,
    #[serde(with = "serde_bytes")]
    pub bytes: Vec<u8>,
}

#[derive(Serialize, Deserialize)]
pub struct WorkerRtonCryptoResponse {
    pub surface: Option<WorkerSurface>,
}

pub fn check_web_rton_crypto_size(operation: WorkerRtonCryptoOperation, size: usize) -> Result<()> {
    if size > operation.web_input_limit() {
        return Err(crate::CoreError::InvalidWorkerRequest(
            "Web encrypted RTON processing supports up to 64 MiB before wrapper padding".into(),
        ));
    }
    Ok(())
}

pub fn perform_worker_rton_crypto(
    request: WorkerRtonCryptoRequest,
) -> Result<WorkerRtonCryptoResponse> {
    #[cfg(target_arch = "wasm32")]
    check_web_rton_crypto_size(request.operation, request.bytes.len())?;
    let bytes = match request.operation {
        WorkerRtonCryptoOperation::OpenEncrypted => crate::open_encrypted_rton_hex(&request.bytes),
        WorkerRtonCryptoOperation::WrapHex => Some(crate::wrap_rton_hex(&request.bytes)?),
    };
    Ok(WorkerRtonCryptoResponse {
        surface: bytes.map(WorkerSurface::RtonBytes),
    })
}

pub fn perform_worker_mode_switch(
    request: WorkerModeSwitchRequest,
) -> Result<WorkerModeSwitchResponse> {
    let target =
        (request.target_mode == WorkerEditorMode::RtonHex).then_some(request.encode_options);
    let conversion = prepare_conversion(request.source, target)?;
    let compatibility = conversion.diagnostic();
    let Conversion { doc, encoded, .. } = conversion;
    let render = || match encoded {
        Some(bytes) => Ok(WorkerSurface::RtonBytes(bytes)),
        None => worker_surface_for_document(&doc, request.target_mode, request.encode_options),
    };
    let index = || inspector_tree_rows(&doc, &default_worker_expanded_paths());
    #[cfg(not(target_arch = "wasm32"))]
    let (surface, tree_rows) = rayon::join(render, index);
    #[cfg(target_arch = "wasm32")]
    let (surface, tree_rows) = (render(), index());
    Ok(WorkerModeSwitchResponse {
        compatibility,
        stats: doc.stats,
        surface: surface?,
        tree_rows,
    })
}

pub fn perform_worker_parse(request: WorkerParseRequest) -> Result<WorkerParseResponse> {
    let conversion = prepare_conversion(request.source, None)?;
    let tree_rows = inspector_tree_rows(&conversion.doc, &default_worker_expanded_paths());
    Ok(WorkerParseResponse {
        compatibility: conversion.diagnostic(),
        stats: conversion.doc.stats,
        tree_rows,
    })
}

pub fn perform_worker_rton_size(request: WorkerRtonSizeRequest) -> Result<WorkerRtonSizeResponse> {
    let bytes = encode_worker_rton(request.source, request.encode_options)?;
    Ok(WorkerRtonSizeResponse {
        byte_len: bytes.len(),
    })
}

pub fn perform_worker_hex_search(
    bytes: &[u8],
    request: &WorkerHexSearchRequest,
) -> WorkerHexSearchResponse {
    WorkerHexSearchResponse {
        result: find_hex_search_result(bytes, &request.pattern, request.ascii_insensitive),
    }
}

pub fn perform_worker_text_surface(
    request: WorkerTextSurfaceRequest,
) -> Result<WorkerTextSurfaceResponse> {
    let text = String::from_utf8_lossy(&request.bytes).to_string();
    let byte_count = text.len();
    let line_count = text_line_count(&text);
    Ok(WorkerTextSurfaceResponse {
        surface: WorkerSurface::Text {
            text,
            byte_count,
            line_count,
            format: request.format,
        },
    })
}

struct Conversion {
    doc: DecodedDocument,
    encoded: Option<Vec<u8>>,
    source_issue: Option<crate::RtonCompatibilityIssue>,
}

impl Conversion {
    fn diagnostic(&self) -> Option<crate::RtonCompatibilityIssue> {
        use crate::RtonCompatibilityIssue::{UidGenerationOutOfRange, UidSlotOutOfRange};
        match serde_rton::china::diagnostic(&self.doc.value) {
            Some(width @ (UidSlotOutOfRange { .. } | UidGenerationOutOfRange { .. })) => {
                Some(width)
            }
            advisory => self.source_issue.clone().or(advisory),
        }
    }
}

fn prepare_conversion(
    source: WorkerDocumentSource,
    target: Option<EncodeOptions>,
) -> Result<Conversion> {
    match source {
        WorkerDocumentSource::RtonBytes(bytes) => {
            let frame = crate::rton::source_frame(&bytes)?;
            let source_issue = frame.china_layout_issue().cloned();
            let encoded = target
                .map(|options| crate::rton::encode_frame(&frame, None, options))
                .transpose()?;
            let encoding = match frame.version() {
                serde_rton::FileVersion::Standard => crate::BinaryEncoding::Standard,
                serde_rton::FileVersion::Indexed => crate::BinaryEncoding::Indexed,
            };
            let doc = DecodedDocument::new_with_source_encoding(
                frame.into_value(),
                bytes.starts_with(ENCRYPTED_RTON_PREFIX),
                encoding,
                Some(bytes.len()),
            );
            Ok(Conversion {
                doc,
                encoded,
                source_issue,
            })
        }
        WorkerDocumentSource::EditedText {
            text,
            format,
            original,
        } => {
            let frame = crate::rton::source_frame(&original)?;
            let (doc, source_issue) =
                crate::text::parse_projection(&text, format, Some(frame.value()))?;
            let encoded = target
                .map(|options| crate::rton::encode_frame(&frame, Some(&doc.value), options))
                .transpose()?;
            Ok(Conversion {
                doc,
                encoded,
                source_issue,
            })
        }
        WorkerDocumentSource::Text { text, format } => {
            let (doc, source_issue) = crate::text::parse_projection(&text, format, None)?;
            Ok(Conversion {
                doc,
                encoded: None,
                source_issue,
            })
        }
    }
}

pub(crate) fn encode_worker_rton(
    source: WorkerDocumentSource,
    options: EncodeOptions,
) -> Result<Vec<u8>> {
    let Conversion { doc, encoded, .. } = prepare_conversion(source, Some(options))?;
    encoded.map_or_else(|| encode_rton_bytes(&doc.value, options), Ok)
}

pub fn decode_worker_document_source(source: WorkerDocumentSource) -> Result<DecodedDocument> {
    match source {
        WorkerDocumentSource::RtonBytes(bytes) => decode_rton_bytes(&bytes),
        WorkerDocumentSource::Text { text, format } => parse_text(&text, format),
        other => prepare_conversion(other, None).map(|conversion| conversion.doc),
    }
}

fn worker_surface_for_document(
    doc: &DecodedDocument,
    mode: WorkerEditorMode,
    encode_options: EncodeOptions,
) -> Result<WorkerSurface> {
    match mode {
        WorkerEditorMode::RtonHex => Ok(WorkerSurface::RtonBytes(encode_rton_bytes(
            &doc.value,
            encode_options,
        )?)),
        WorkerEditorMode::Json | WorkerEditorMode::Yaml | WorkerEditorMode::Toml => {
            let format = mode.text_format().expect("text worker mode has format");
            let text = value_to_text(&doc.value, format)?;
            let byte_count = text.len();
            let line_count = text_line_count(&text);
            Ok(WorkerSurface::Text {
                text,
                byte_count,
                line_count,
                format,
            })
        }
    }
}

fn default_worker_expanded_paths() -> HashSet<String> {
    HashSet::from(["$".to_string()])
}

fn text_line_count(text: &str) -> usize {
    text.lines().count()
}
