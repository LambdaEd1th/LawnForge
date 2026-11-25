use std::sync::Arc;

use rton_editor_core::{ByteDocument, ENCRYPTED_RTON_PREFIX};
#[cfg(target_arch = "wasm32")]
use rton_editor_core::{
    WorkerRtonCryptoOperation, WorkerRtonCryptoResponse, WorkerSurface, check_web_rton_crypto_size,
};

pub(crate) async fn open_encrypted(bytes: Arc<[u8]>) -> Result<Option<Vec<u8>>, String> {
    if !bytes.starts_with(ENCRYPTED_RTON_PREFIX) {
        return Ok(None);
    }
    #[cfg(target_arch = "wasm32")]
    {
        check_web_rton_crypto_size(WorkerRtonCryptoOperation::OpenEncrypted, bytes.len())
            .map_err(|error| error.to_string())?;
        let input = js_sys::Uint8Array::from(bytes.as_ref());
        web_crypto(WorkerRtonCryptoOperation::OpenEncrypted, input).await
    }
    #[cfg(not(target_arch = "wasm32"))]
    super::cpu(move || Ok(rton_editor_core::open_encrypted_rton_hex(&bytes))).await
}

pub(crate) async fn wrap_hex(document: ByteDocument) -> Result<Vec<u8>, String> {
    #[cfg(target_arch = "wasm32")]
    {
        check_web_rton_crypto_size(WorkerRtonCryptoOperation::WrapHex, document.len())
            .map_err(|error| error.to_string())?;
        let input = js_sys::Uint8Array::new_with_length(document.len() as u32);
        let mut offset = 0;
        for slice in document.byte_slices() {
            let end = offset + slice.len() as u32;
            input.subarray(offset, end).copy_from(slice);
            offset = end;
        }
        web_crypto(WorkerRtonCryptoOperation::WrapHex, input)
            .await?
            .ok_or_else(|| "RTON worker did not return encrypted bytes".into())
    }
    #[cfg(not(target_arch = "wasm32"))]
    super::cpu(move || {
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

#[cfg(target_arch = "wasm32")]
async fn web_crypto(
    operation: WorkerRtonCryptoOperation,
    bytes: js_sys::Uint8Array,
) -> Result<Option<Vec<u8>>, String> {
    use super::web;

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
