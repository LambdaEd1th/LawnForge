//! RTON Worker requests for browser file handles and document data.
mod hex_search;
pub use crate::batch::BatchExport;
use crate::transport as web;
pub use hex_search::HexSearch;
use rton_editor_core::{
    ByteDocument, ENCRYPTED_RTON_PREFIX, TextFormat, WorkerInspectRequest, WorkerInspectResponse,
    WorkerModeSwitchRequest, WorkerModeSwitchResponse, WorkerParseRequest, WorkerParseResponse,
    WorkerRtonCryptoOperation, WorkerRtonCryptoResponse, WorkerRtonSizeRequest,
    WorkerRtonSizeResponse, WorkerSurface, WorkerTextSurfaceResponse, check_web_rton_crypto_size,
};
use std::sync::Arc;

pub async fn inspect(request: WorkerInspectRequest) -> Result<WorkerInspectResponse, String> {
    request.validate().map_err(|error| error.to_string())?;
    web::request("inspect", &request).await
}

pub async fn convert(request: WorkerModeSwitchRequest) -> Result<WorkerModeSwitchResponse, String> {
    web::request("mode-switch", &request).await
}

pub async fn parse(request: WorkerParseRequest) -> Result<WorkerParseResponse, String> {
    web::request("parse", &request).await
}

pub async fn rton_size(request: WorkerRtonSizeRequest) -> Result<usize, String> {
    let result: WorkerRtonSizeResponse = web::request("rton-size", &request).await?;
    Ok(result.byte_len)
}

pub async fn text(bytes: Vec<u8>, format: TextFormat) -> Result<WorkerSurface, String> {
    let request = rton_editor_core::WorkerTextSurfaceRequest { bytes, format };
    let result: WorkerTextSurfaceResponse = web::request("text-surface", &request).await?;
    Ok(result.surface)
}

pub async fn text_file(file: web_sys::File, format: TextFormat) -> Result<WorkerSurface, String> {
    let result: WorkerTextSurfaceResponse = web::text_file(file, format).await?;
    Ok(result.surface)
}

pub async fn open_encrypted(bytes: Arc<[u8]>) -> Result<Option<Vec<u8>>, String> {
    if !bytes.starts_with(ENCRYPTED_RTON_PREFIX) {
        return Ok(None);
    }
    check_web_rton_crypto_size(WorkerRtonCryptoOperation::OpenEncrypted, bytes.len())
        .map_err(|error| error.to_string())?;
    let input = js_sys::Uint8Array::from(bytes.as_ref());
    web_crypto(WorkerRtonCryptoOperation::OpenEncrypted, input).await
}

pub async fn wrap_hex(document: ByteDocument) -> Result<Vec<u8>, String> {
    check_web_rton_crypto_size(WorkerRtonCryptoOperation::WrapHex, document.len())
        .map_err(|error| error.to_string())?;
    web_crypto(
        WorkerRtonCryptoOperation::WrapHex,
        snapshot_bytes(&document),
    )
    .await?
    .ok_or_else(|| "RTON worker did not return encrypted bytes".into())
}

/// Fill independent JS storage directly from the piece table. This avoids
/// flattening the document into a temporary Rust Vec before transferring it.
fn snapshot_bytes(document: &ByteDocument) -> js_sys::Uint8Array {
    let input = js_sys::Uint8Array::new_with_length(document.len() as u32);
    let mut offset = 0;
    for slice in document.byte_slices() {
        let end = offset + slice.len() as u32;
        input.subarray(offset, end).copy_from(slice);
        offset = end;
    }
    input
}

async fn web_crypto(
    operation: WorkerRtonCryptoOperation,
    bytes: js_sys::Uint8Array,
) -> Result<Option<Vec<u8>>, String> {
    let worker = web::WorkerGuard::new()?;
    let message = web::message("crypto")?;
    let request = js_sys::Object::new();
    let operation = serde_wasm_bindgen::to_value(&operation).map_err(|error| error.to_string())?;
    web::field(&request, "operation", &operation)?;
    web::field(&request, "bytes", bytes.as_ref())?;
    web::field(&message, "request", request.as_ref())?;
    let transfer = js_sys::Array::of1(bytes.buffer().as_ref());
    let response: WorkerRtonCryptoResponse = web::send(&worker, message, Some(&transfer)).await?;
    match response.surface {
        Some(WorkerSurface::RtonBytes(bytes)) => Ok(Some(bytes)),
        None => Ok(None),
        _ => Err("RTON worker returned an unexpected transformed surface".into()),
    }
}
