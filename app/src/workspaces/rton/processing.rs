//! NSH scheduling for desktop RTON operations. No editor signals cross threads.
use rton_editor_core::{
    BatchExportMode, ByteDocument, ENCRYPTED_RTON_PREFIX, EncodeOptions, HexSearchResult,
    TextFormat, WorkerInspectRequest, WorkerInspectResponse, WorkerModeSwitchRequest,
    WorkerModeSwitchResponse, WorkerParseRequest, WorkerParseResponse, WorkerRtonSizeRequest,
    WorkerRtonSizeResponse, WorkerSurface, WorkerTextSurfaceResponse,
};
use rton_tool::batch::{self, BatchArchive, BatchPushError, BatchSource};
use std::sync::Arc;

pub(crate) async fn inspect(
    request: WorkerInspectRequest,
) -> Result<WorkerInspectResponse, String> {
    cpu(move || rton_editor_core::perform_worker_inspect(request)).await
}

pub(crate) async fn find_bytes(
    document: ByteDocument,
    pattern: Vec<u8>,
    folded: bool,
) -> Result<HexSearchResult, String> {
    cpu(move || {
        Ok(rton_editor_core::find_hex_search_result(
            &document, &pattern, folded,
        ))
    })
    .await
}

pub(crate) async fn convert(
    request: WorkerModeSwitchRequest,
) -> Result<WorkerModeSwitchResponse, String> {
    cpu(move || {
        rton_editor_core::perform_worker_mode_switch(request).map(|outcome| outcome.response)
    })
    .await
}

pub(crate) async fn parse(request: WorkerParseRequest) -> Result<WorkerParseResponse, String> {
    cpu(move || rton_editor_core::perform_worker_parse(request).map(|outcome| outcome.response))
        .await
}

pub(crate) async fn rton_size(request: WorkerRtonSizeRequest) -> Result<usize, String> {
    let result: WorkerRtonSizeResponse =
        cpu(move || rton_editor_core::perform_worker_rton_size(request)).await?;
    Ok(result.byte_len)
}

pub(crate) async fn text(bytes: Vec<u8>, format: TextFormat) -> Result<WorkerSurface, String> {
    let request = rton_editor_core::WorkerTextSurfaceRequest { bytes, format };
    let result: WorkerTextSurfaceResponse =
        cpu(move || rton_editor_core::perform_worker_text_surface(request)).await?;
    Ok(result.surface)
}

async fn cpu<T: Send + 'static>(
    job: impl FnOnce() -> rton_editor_core::Result<T> + Send + 'static,
) -> Result<T, String> {
    nsh_core::prelude::blocking(job)
        .await
        .map_err(|error| error.to_string())?
        .map_err(|error| error.to_string())
}

pub(crate) async fn open_encrypted(bytes: Arc<[u8]>) -> Result<Option<Vec<u8>>, String> {
    if !bytes.starts_with(ENCRYPTED_RTON_PREFIX) {
        return Ok(None);
    }
    cpu(move || Ok(rton_editor_core::open_encrypted_rton_hex(&bytes))).await
}

pub(crate) async fn wrap_hex(document: ByteDocument) -> Result<Vec<u8>, String> {
    cpu(move || {
        use rton_editor_core::wrap_rton_hex;
        let mut slices = document.byte_slices();
        match (slices.next(), slices.next()) {
            (None, _) => wrap_rton_hex(&[]),
            (Some(slice), None) => wrap_rton_hex(slice),
            (Some(_), Some(_)) => wrap_rton_hex(&document.to_vec()),
        }
    })
    .await
}

/// Move the writer to the blocking pool for one entry at a time. A cancelled
/// task drops the in-flight writer instead of publishing a partial archive.
pub(super) struct BatchExport(Option<batch::BatchExport>);

impl BatchExport {
    pub(super) fn new(mode: BatchExportMode, options: EncodeOptions) -> Result<Self, String> {
        Ok(Self(Some(batch::BatchExport::new(mode, options)?)))
    }

    pub(super) async fn push(
        &mut self,
        path: String,
        source: BatchSource,
    ) -> Result<(), BatchPushError> {
        let mut archive = self
            .0
            .take()
            .ok_or_else(|| BatchPushError::Session("RTON batch ZIP is no longer open".into()))?;
        let (archive, result) = nsh_core::prelude::blocking(move || {
            let result = archive.push(path, source);
            (archive, result)
        })
        .await
        .map_err(|error| BatchPushError::Session(error.to_string()))?;
        self.0 = Some(archive);
        result
    }

    pub(super) async fn finish(self) -> Result<BatchArchive, String> {
        let archive = self.0.ok_or("RTON batch ZIP is no longer open")?;
        nsh_core::prelude::blocking(move || archive.finish())
            .await
            .map_err(|error| error.to_string())?
    }
}
