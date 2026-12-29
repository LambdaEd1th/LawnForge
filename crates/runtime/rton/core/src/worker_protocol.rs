use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use serde_rton::tags::{COMPACT_FILE_VERSION, FILE_HEADER, STANDARD_FILE_VERSION};

use crate::value_tree::{flatten_expanded_value_tree_bounded, search_value_tree_bounded};
use crate::{
    BatchExportMode, DecodedDocument, ENCRYPTED_RTON_PREFIX, EncodeOptions, HexSearchResult,
    Result, TextFormat, TextPosition, TextSearchResult, TreeRows, ValueSearchResult, ValueStats,
    decode_rton_bytes, encode_rton_bytes, find_hex_search_result, find_text_search_result,
    locate_rton_value_offset, locate_value_path_in_text, parse_text, search_value_tree,
    value_to_text,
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
    Text { text: String, format: TextFormat },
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
    pub previous_document_id: Option<u64>,
    pub source: Option<WorkerDocumentSource>,
    pub target_mode: WorkerEditorMode,
    pub search_query: String,
    pub encode_options: EncodeOptions,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkerModeSwitchResponse {
    pub worker_document_id: Option<u64>,
    pub stats: ValueStats,
    pub surface: WorkerSurface,
    pub tree_rows: TreeRows,
    pub search_result: Option<ValueSearchResult>,
    pub search_query: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkerParseRequest {
    pub previous_document_id: Option<u64>,
    pub source: Option<WorkerDocumentSource>,
    pub search_query: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkerParseResponse {
    pub worker_document_id: Option<u64>,
    pub stats: ValueStats,
    pub tree_rows: TreeRows,
    pub search_result: Option<ValueSearchResult>,
    pub search_query: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkerRtonSizeRequest {
    pub document_id: Option<u64>,
    pub source: Option<WorkerDocumentSource>,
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
pub struct WorkerOpenTextRequest {
    #[serde(with = "serde_bytes")]
    pub bytes: Vec<u8>,
    pub format: TextFormat,
    pub search_query: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkerOpenTextResponse {
    pub worker_document_id: Option<u64>,
    pub stats: Option<ValueStats>,
    pub surface: WorkerSurface,
    pub tree_rows: TreeRows,
    pub search_result: Option<ValueSearchResult>,
    pub search_query: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkerTreeRequest {
    pub document_id: u64,
    pub expanded_paths: HashSet<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkerTreeResponse {
    pub tree_rows: TreeRows,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkerValueSearchRequest {
    pub document_id: u64,
    pub query: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkerValueSearchResponse {
    pub search_result: Option<ValueSearchResult>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkerLocateTextRequest {
    pub document_id: u64,
    pub path: String,
    pub format: TextFormat,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkerLocateTextResponse {
    pub position: Option<TextPosition>,
}

/// Stateless work for the NSH inspector. The cached document operations
/// above remain available to the Dioxus worker client.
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
            let version = bytes
                .get(FILE_HEADER.len()..FILE_HEADER.len() + 4)
                .and_then(|version| version.try_into().ok())
                .map(u32::from_le_bytes);
            let offset = if bytes.starts_with(ENCRYPTED_RTON_PREFIX)
                || !bytes.starts_with(FILE_HEADER)
                || !matches!(version, Some(STANDARD_FILE_VERSION | COMPACT_FILE_VERSION))
            {
                None
            } else {
                locate_rton_value_offset(&bytes, &path)
            };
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
pub enum WorkerSurfaceSearchSource {
    DocumentId(u64),
    Text(String),
    Bytes(#[serde(with = "serde_bytes")] Vec<u8>),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkerTextSearchRequest {
    pub source: WorkerSurfaceSearchSource,
    pub query: String,
    pub case_sensitive: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkerTextSearchResponse {
    pub result: TextSearchResult,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkerHexSearchRequest {
    /// A dedicated search Worker retains one raw byte snapshot. Later queries
    /// on the same immutable document can omit the source.
    pub source: Option<WorkerSurfaceSearchSource>,
    #[serde(with = "serde_bytes")]
    pub pattern: Vec<u8>,
    pub ascii_insensitive: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkerHexSearchResponse {
    pub result: HexSearchResult,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkerReleaseDocumentRequest {
    pub document_id: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkerReleaseDocumentResponse;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum WorkerBatchSource {
    DocumentId(u64),
    Bytes {
        #[serde(with = "serde_bytes")]
        bytes: Vec<u8>,
        format: Option<TextFormat>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkerBatchJob {
    pub index: usize,
    pub source: WorkerBatchSource,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkerBatchRequest {
    pub jobs: Vec<WorkerBatchJob>,
    pub mode: BatchExportMode,
    pub encode_options: EncodeOptions,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkerBatchItemResponse {
    pub index: usize,
    #[serde(with = "serde_bytes")]
    pub bytes: Vec<u8>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkerBatchResponse {
    pub results: Vec<WorkerBatchItemResponse>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct WorkerBatchZipStart {
    pub mode: BatchExportMode,
    pub encode_options: EncodeOptions,
}

#[derive(Serialize, Deserialize)]
pub struct WorkerBatchZipEntry {
    pub path: String,
    pub source: WorkerBatchSource,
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

#[derive(Debug)]
pub struct WorkerModeSwitchOutcome {
    pub response: WorkerModeSwitchResponse,
    pub document: DecodedDocument,
}

#[derive(Debug)]
pub struct WorkerParseOutcome {
    pub response: WorkerParseResponse,
    pub document: DecodedDocument,
}

#[derive(Debug)]
pub struct WorkerOpenTextOutcome {
    pub response: WorkerOpenTextResponse,
    pub document: Option<DecodedDocument>,
}

pub fn perform_worker_mode_switch(
    request: WorkerModeSwitchRequest,
) -> Result<WorkerModeSwitchOutcome> {
    let source = request.source.ok_or_else(|| {
        crate::CoreError::InvalidWorkerRequest("document source is unavailable".to_string())
    })?;
    let doc = decode_worker_document_source(source)?;
    let response = perform_worker_mode_switch_for_document(
        &doc,
        request.target_mode,
        request.encode_options,
        request.search_query,
    )?;

    Ok(WorkerModeSwitchOutcome {
        response,
        document: doc,
    })
}

pub fn perform_worker_mode_switch_for_document(
    doc: &DecodedDocument,
    target_mode: WorkerEditorMode,
    encode_options: EncodeOptions,
    search_query: String,
) -> Result<WorkerModeSwitchResponse> {
    let (surface, (tree_rows, search_result)) =
        worker_mode_switch_parts(doc, target_mode, encode_options, &search_query)?;
    Ok(WorkerModeSwitchResponse {
        worker_document_id: None,
        stats: doc.stats.clone(),
        surface,
        tree_rows,
        search_result,
        search_query,
    })
}

pub fn perform_worker_parse(request: WorkerParseRequest) -> Result<WorkerParseOutcome> {
    let source = request.source.ok_or_else(|| {
        crate::CoreError::InvalidWorkerRequest("document source is unavailable".to_string())
    })?;
    let doc = decode_worker_document_source(source)?;
    let response = perform_worker_parse_for_document(&doc, request.search_query);

    Ok(WorkerParseOutcome {
        response,
        document: doc,
    })
}

pub fn perform_worker_parse_for_document(
    doc: &DecodedDocument,
    search_query: String,
) -> WorkerParseResponse {
    let (tree_rows, search_result) = worker_document_metadata(doc, &search_query);
    WorkerParseResponse {
        worker_document_id: None,
        stats: doc.stats.clone(),
        tree_rows,
        search_result,
        search_query,
    }
}

pub fn perform_worker_rton_size(request: WorkerRtonSizeRequest) -> Result<WorkerRtonSizeResponse> {
    let source = request.source.ok_or_else(|| {
        crate::CoreError::InvalidWorkerRequest("document source is unavailable".to_string())
    })?;
    let doc = decode_worker_document_source(source)?;
    perform_worker_rton_size_for_document(&doc, request.encode_options)
}

pub fn perform_worker_rton_size_for_document(
    doc: &DecodedDocument,
    encode_options: EncodeOptions,
) -> Result<WorkerRtonSizeResponse> {
    let bytes = encode_rton_bytes(&doc.value, encode_options)?;
    Ok(WorkerRtonSizeResponse {
        byte_len: bytes.len(),
    })
}

pub fn perform_worker_text_search(
    text: &str,
    request: &WorkerTextSearchRequest,
) -> WorkerTextSearchResponse {
    WorkerTextSearchResponse {
        result: find_text_search_result(text, &request.query, request.case_sensitive),
    }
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

pub fn perform_worker_open_text(request: WorkerOpenTextRequest) -> Result<WorkerOpenTextOutcome> {
    let text = String::from_utf8_lossy(&request.bytes).to_string();
    #[cfg(not(target_arch = "wasm32"))]
    let (line_count, parsed) = rayon::join(
        || text_line_count(&text),
        || parse_text(&text, request.format).ok(),
    );
    #[cfg(target_arch = "wasm32")]
    let (line_count, parsed) = (
        text_line_count(&text),
        parse_text(&text, request.format).ok(),
    );
    let byte_count = text.len();
    let (tree_rows, search_result) = parsed.as_ref().map_or_else(
        || {
            (
                TreeRows {
                    rows: Vec::new(),
                    truncated: false,
                },
                None,
            )
        },
        |doc| worker_document_metadata(doc, &request.search_query),
    );

    Ok(WorkerOpenTextOutcome {
        response: WorkerOpenTextResponse {
            worker_document_id: None,
            stats: parsed.as_ref().map(|doc| doc.stats.clone()),
            surface: WorkerSurface::Text {
                text,
                byte_count,
                line_count,
                format: request.format,
            },
            tree_rows,
            search_result,
            search_query: request.search_query,
        },
        document: parsed,
    })
}

pub fn perform_worker_locate_text(
    document: &DecodedDocument,
    text: &str,
    request: &WorkerLocateTextRequest,
) -> WorkerLocateTextResponse {
    WorkerLocateTextResponse {
        position: locate_value_path_in_text(&document.value, &request.path, text, request.format),
    }
}

pub fn decode_worker_document_source(source: WorkerDocumentSource) -> Result<DecodedDocument> {
    match source {
        WorkerDocumentSource::RtonBytes(bytes) => decode_rton_bytes(&bytes),
        WorkerDocumentSource::Text { text, format } => parse_text(&text, format),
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

fn worker_mode_switch_parts(
    doc: &DecodedDocument,
    mode: WorkerEditorMode,
    encode_options: EncodeOptions,
    search_query: &str,
) -> Result<(WorkerSurface, (TreeRows, Option<ValueSearchResult>))> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let (surface, metadata) = rayon::join(
            || worker_surface_for_document(doc, mode, encode_options),
            || worker_document_metadata(doc, search_query),
        );
        Ok((surface?, metadata))
    }
    #[cfg(target_arch = "wasm32")]
    {
        Ok((
            worker_surface_for_document(doc, mode, encode_options)?,
            worker_document_metadata(doc, search_query),
        ))
    }
}

fn worker_document_metadata(
    doc: &DecodedDocument,
    search_query: &str,
) -> (TreeRows, Option<ValueSearchResult>) {
    let tree = || inspector_tree_rows(doc, &default_worker_expanded_paths());
    let search = || {
        (!search_query.trim().is_empty())
            .then(|| search_value_tree(&doc.value, search_query, usize::MAX))
    };
    #[cfg(not(target_arch = "wasm32"))]
    {
        rayon::join(tree, search)
    }
    #[cfg(target_arch = "wasm32")]
    {
        (tree(), search())
    }
}

fn default_worker_expanded_paths() -> HashSet<String> {
    HashSet::from(["$".to_string()])
}

fn text_line_count(text: &str) -> usize {
    text.lines().count()
}
