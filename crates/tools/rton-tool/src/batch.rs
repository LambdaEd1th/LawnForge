//! One ZIP writer per export. A single unreadable input does not abort the batch.
use rton_editor_core::{
    BATCH_SOURCE_LIMIT, BatchExportMode, ByteDocument, EncodeOptions, TextFormat,
};

#[cfg(not(target_arch = "wasm32"))]
use rton_editor_core::{BatchZipBuilder, WorkerBatchZipEntry};
#[cfg(target_arch = "wasm32")]
use rton_editor_core::{WorkerBatchZipEntryResponse, WorkerBatchZipStart};

#[cfg(target_arch = "wasm32")]
use super::transport as web;

mod paths;
pub use paths::ArchivePaths;

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct BatchProgress {
    pub completed: usize,
    pub total: usize,
    pub mode: BatchExportMode,
}

pub enum BatchSource {
    Bytes(ByteDocument),
    Text {
        text: String,
        format: TextFormat,
        original: Option<ByteDocument>,
    },
    #[cfg(not(target_arch = "wasm32"))]
    Path(std::path::PathBuf, Option<TextFormat>),
    #[cfg(target_arch = "wasm32")]
    File(web_sys::File, Option<TextFormat>),
}

#[derive(Debug)]
pub enum BatchPushError {
    /// Only this source failed. Earlier entries remain in the ZIP.
    Entry(String),
    /// The writer or its Worker can no longer be used.
    Session(String),
}

impl std::fmt::Display for BatchPushError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Entry(error) | Self::Session(error) => f.write_str(error),
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub type BatchArchive = Vec<u8>;
#[cfg(target_arch = "wasm32")]
pub type BatchArchive = web_sys::Blob;

pub struct BatchExport {
    #[cfg(not(target_arch = "wasm32"))]
    archive: BatchZipBuilder,
    #[cfg(target_arch = "wasm32")]
    worker: web::WorkerGuard,
    #[cfg(target_arch = "wasm32")]
    start: Option<WorkerBatchZipStart>,
}

impl BatchExport {
    pub fn new(mode: BatchExportMode, options: EncodeOptions) -> Result<Self, String> {
        Ok(Self {
            #[cfg(not(target_arch = "wasm32"))]
            archive: BatchZipBuilder::new(mode, options),
            #[cfg(target_arch = "wasm32")]
            worker: web::WorkerGuard::new()?,
            #[cfg(target_arch = "wasm32")]
            start: Some(WorkerBatchZipStart {
                mode,
                encode_options: options,
            }),
        })
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn push(&mut self, path: String, source: BatchSource) -> Result<(), BatchPushError> {
        native_input(path, source)
            .and_then(|entry| {
                self.archive.push_with_original(
                    &entry.path,
                    entry.bytes,
                    entry.format,
                    entry.original,
                )
            })
            .map_err(BatchPushError::Entry)
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn finish(self) -> Result<BatchArchive, String> {
        self.archive.finish()
    }

    #[cfg(target_arch = "wasm32")]
    async fn ensure_started(&mut self) -> Result<(), String> {
        if let Some(start) = self.start.take() {
            let message = web::request_message("batch-zip-start", &start)?;
            let ready: bool = web::send(&self.worker, message, None).await?;
            if !ready {
                return Err("RTON batch ZIP did not open".into());
            }
        }
        Ok(())
    }

    #[cfg(target_arch = "wasm32")]
    pub async fn push(&mut self, path: String, source: BatchSource) -> Result<(), BatchPushError> {
        use js_sys::{Array, Uint8Array};
        use wasm_bindgen::JsValue;

        self.ensure_started()
            .await
            .map_err(BatchPushError::Session)?;
        let message = web::message("batch-zip-push").map_err(BatchPushError::Session)?;
        let field = |key, value: &JsValue| {
            web::field(&message, key, value).map_err(BatchPushError::Session)
        };
        field("path", &JsValue::from_str(&path))?;
        let transfer = Array::new();
        let snapshot = |document: ByteDocument| -> Result<Uint8Array, BatchPushError> {
            check_source_size(document.len() as u64).map_err(BatchPushError::Entry)?;
            let buffer = Uint8Array::new_with_length(document.len() as u32);
            let mut start = 0;
            for slice in document.byte_slices() {
                let end = start + slice.len() as u32;
                buffer.subarray(start, end).copy_from(slice);
                start = end;
            }
            Ok(buffer)
        };
        let (format, bytes) = match source {
            // Structured-clone only the File handle. All reads happen after
            // the Worker checks its size and before that entry is encoded.
            BatchSource::File(file, format) => {
                field("file", file.as_ref())?;
                (format, None)
            }
            BatchSource::Bytes(document) => (None, Some(snapshot(document)?)),
            BatchSource::Text {
                text,
                format,
                original,
            } => {
                check_source_size(text.len() as u64).map_err(BatchPushError::Entry)?;
                if let Some(original) = original {
                    let buffer = snapshot(original)?;
                    field("original", buffer.as_ref())?;
                    transfer.push(buffer.buffer().as_ref());
                }
                (Some(format), Some(Uint8Array::from(text.as_bytes())))
            }
        };
        let format = serde_wasm_bindgen::to_value(&format)
            .map_err(|error| BatchPushError::Session(error.to_string()))?;
        field("format", &format)?;
        let transfer = if let Some(bytes) = bytes {
            // Transfer just the new JavaScript buffer, never the backing
            // store of the original editable snapshot or its undo history.
            field("bytes", bytes.as_ref())?;
            transfer.push(bytes.buffer().as_ref());
            Some(transfer)
        } else {
            None
        };
        let response: WorkerBatchZipEntryResponse =
            web::send(&self.worker, message, transfer.as_ref())
                .await
                .map_err(BatchPushError::Session)?;
        response
            .error
            .map_or(Ok(()), |error| Err(BatchPushError::Entry(error)))
    }

    #[cfg(target_arch = "wasm32")]
    pub async fn finish(mut self) -> Result<BatchArchive, String> {
        self.ensure_started().await?;
        web::send_blob(&self.worker, web::message("batch-zip-finish")?).await
    }
}

fn check_source_size(size: u64) -> Result<(), String> {
    if size > BATCH_SOURCE_LIMIT as u64 {
        Err("RTON batch source exceeds 32 MiB".into())
    } else {
        Ok(())
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn native_input(entry_path: String, source: BatchSource) -> Result<WorkerBatchZipEntry, String> {
    use std::io::Read;

    match source {
        BatchSource::Bytes(document) => {
            check_source_size(document.len() as u64)?;
            Ok(WorkerBatchZipEntry {
                path: entry_path,
                bytes: document.to_vec(),
                format: None,
                original: None,
            })
        }
        BatchSource::Text {
            text,
            format,
            original,
        } => {
            check_source_size(text.len() as u64)?;
            if let Some(snapshot) = &original {
                check_source_size(snapshot.len() as u64)?;
            }
            Ok(WorkerBatchZipEntry {
                path: entry_path,
                bytes: text.into_bytes(),
                format: Some(format),
                original: original.map(|bytes| bytes.to_vec()),
            })
        }
        BatchSource::Path(path, format) => {
            let info = std::fs::metadata(&path).map_err(|error| error.to_string())?;
            if !info.is_file() {
                return Err("RTON batch source is not a regular file".into());
            }
            check_source_size(info.len())?;
            let mut bytes = Vec::new();
            std::fs::File::open(path)
                .map_err(|error| error.to_string())?
                .take(BATCH_SOURCE_LIMIT as u64 + 1)
                .read_to_end(&mut bytes)
                .map_err(|error| error.to_string())?;
            check_source_size(bytes.len() as u64)?;
            Ok(WorkerBatchZipEntry {
                path: entry_path,
                bytes,
                format,
                original: None,
            })
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_limit_accepts_exact_boundary_and_rejects_one_more_byte() {
        assert!(check_source_size(BATCH_SOURCE_LIMIT as u64).is_ok());
        assert!(check_source_size(BATCH_SOURCE_LIMIT as u64 + 1).is_err());
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn entry_failures_leave_writer_available_and_output_path_unreserved() {
        let mode = BatchExportMode::Json;
        let mut paths = ArchivePaths::default();
        let mut archive = BatchExport::new(mode, EncodeOptions::default()).unwrap();
        let path = paths.next_path("data/plant.yaml", mode).unwrap();
        let directory = BatchSource::Path(std::path::PathBuf::from("."), None);
        assert!(matches!(
            archive.push(path.clone(), directory),
            Err(BatchPushError::Entry(_))
        ));
        assert_eq!(paths.exported(), 0);
        assert_eq!(paths.next_path("data/plant.toml", mode).unwrap(), path);
        let input = BatchSource::Text {
            text: r#"{"seed": 42}"#.into(),
            format: TextFormat::Json,
            original: None,
        };
        archive.push(path.clone(), input).unwrap();
        paths.record(&path);
        assert_eq!(paths.exported(), 1);
        assert_eq!(
            paths.next_path("data/plant.rton", mode).unwrap(),
            "data/plant-2.json"
        );
        assert!(archive.finish().unwrap().starts_with(b"PK"));
    }
}
