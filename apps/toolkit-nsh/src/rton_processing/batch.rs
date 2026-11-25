use rton_editor_core::{
    BATCH_SOURCE_LIMIT, BatchExportMode, ByteDocument, EncodeOptions, TextFormat,
};

#[cfg(not(target_arch = "wasm32"))]
use rton_editor_core::BatchZipBuilder;
#[cfg(target_arch = "wasm32")]
use rton_editor_core::{WorkerBatchZipEntryResponse, WorkerBatchZipStart};

#[cfg(target_arch = "wasm32")]
use super::web;

pub(crate) enum BatchSource {
    Bytes(ByteDocument),
    Text(String, TextFormat),
    #[cfg(not(target_arch = "wasm32"))]
    Path(std::path::PathBuf, Option<TextFormat>),
    #[cfg(target_arch = "wasm32")]
    File(web_sys::File, Option<TextFormat>),
}

#[derive(Debug)]
pub(crate) enum BatchPushError {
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
pub(crate) type BatchArchive = Vec<u8>;
#[cfg(target_arch = "wasm32")]
pub(crate) type BatchArchive = web_sys::Blob;

pub(crate) struct BatchExport {
    #[cfg(not(target_arch = "wasm32"))]
    archive: Option<BatchZipBuilder>,
    #[cfg(target_arch = "wasm32")]
    worker: web::WorkerGuard,
    #[cfg(target_arch = "wasm32")]
    start: Option<WorkerBatchZipStart>,
}

impl BatchExport {
    pub(crate) fn new(mode: BatchExportMode, options: EncodeOptions) -> Result<Self, String> {
        Ok(Self {
            #[cfg(not(target_arch = "wasm32"))]
            archive: Some(BatchZipBuilder::new(mode, options)),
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
    pub(crate) async fn push(
        &mut self,
        path: String,
        source: BatchSource,
    ) -> Result<(), BatchPushError> {
        let mut archive = self
            .archive
            .take()
            .ok_or_else(|| BatchPushError::Session("RTON batch ZIP is no longer open".into()))?;
        let (archive, outcome) = nsh_core::prelude::blocking(move || {
            let outcome =
                native_input(source).and_then(|(bytes, format)| archive.push(&path, bytes, format));
            (archive, outcome)
        })
        .await
        .map_err(|error| BatchPushError::Session(error.to_string()))?;
        self.archive = Some(archive);
        outcome.map_err(BatchPushError::Entry)
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) async fn finish(mut self) -> Result<BatchArchive, String> {
        let archive = self
            .archive
            .take()
            .ok_or("RTON batch ZIP is no longer open")?;
        nsh_core::prelude::blocking(move || archive.finish())
            .await
            .map_err(|error| error.to_string())?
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
    pub(crate) async fn push(
        &mut self,
        path: String,
        source: BatchSource,
    ) -> Result<(), BatchPushError> {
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
        let (format, bytes) = match source {
            // Structured-clone only the File handle. All reads happen after
            // the Worker checks its size and before that entry is encoded.
            BatchSource::File(file, format) => {
                field("file", file.as_ref())?;
                (format, None)
            }
            BatchSource::Bytes(document) => {
                check_source_size(document.len() as u64).map_err(BatchPushError::Entry)?;
                let buffer = Uint8Array::new_with_length(document.len() as u32);
                let mut start = 0;
                for slice in document.byte_slices() {
                    let end = start + slice.len() as u32;
                    buffer.subarray(start, end).copy_from(slice);
                    start = end;
                }
                (None, Some(buffer))
            }
            BatchSource::Text(text, format) => {
                check_source_size(text.len() as u64).map_err(BatchPushError::Entry)?;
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
            Some(Array::of1(bytes.buffer().as_ref()))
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
    pub(crate) async fn finish(mut self) -> Result<BatchArchive, String> {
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
fn native_input(source: BatchSource) -> Result<(Vec<u8>, Option<TextFormat>), String> {
    use std::io::Read;

    match source {
        BatchSource::Bytes(document) => {
            check_source_size(document.len() as u64)?;
            Ok((document.to_vec(), None))
        }
        BatchSource::Text(text, format) => {
            check_source_size(text.len() as u64)?;
            Ok((text.into_bytes(), Some(format)))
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
            Ok((bytes, format))
        }
    }
}
