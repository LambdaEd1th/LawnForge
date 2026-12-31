//! Conversion and inspection run on snapshots supplied with each request.
//! Only a dedicated Hex search or ZIP export spans multiple requests.
use std::cell::RefCell;

use rton_editor_core::{
    BATCH_SOURCE_LIMIT, BatchZipBuilder, WorkerBatchZipEntry, WorkerBatchZipEntryResponse,
    WorkerBatchZipResponse, WorkerBatchZipStart, WorkerHexSearchRequest, WorkerHexSearchResponse,
    WorkerRtonCryptoOperation, perform_worker_hex_search, perform_worker_inspect,
    perform_worker_mode_switch, perform_worker_parse, perform_worker_rton_crypto,
    perform_worker_rton_size, perform_worker_text_surface,
};
use serde::{Serialize, de::DeserializeOwned};
use wasm_bindgen::prelude::*;

thread_local! {
    static HEX_BYTES: RefCell<Option<Vec<u8>>> = const { RefCell::new(None) };
    static BATCH_ZIP: RefCell<Option<BatchZipBuilder>> = const { RefCell::new(None) };
}

fn to_js_value<T: Serialize + ?Sized>(value: &T) -> Result<JsValue, JsValue> {
    value
        .serialize(
            &serde_wasm_bindgen::Serializer::new().serialize_large_number_types_as_bigints(true),
        )
        .map_err(|error| JsValue::from_str(&error.to_string()))
}

fn handle<T: DeserializeOwned, R: Serialize>(
    request: JsValue,
    perform: fn(T) -> rton_editor_core::Result<R>,
) -> Result<JsValue, JsValue> {
    console_error_panic_hook::set_once();
    let request = serde_wasm_bindgen::from_value(request)?;
    let response = perform(request).map_err(|error| JsValue::from_str(&error.to_string()))?;
    to_js_value(&response)
}

#[wasm_bindgen]
pub fn rton_worker_mode_switch(request: JsValue) -> Result<JsValue, JsValue> {
    handle(request, perform_worker_mode_switch)
}

#[wasm_bindgen]
pub fn rton_worker_parse(request: JsValue) -> Result<JsValue, JsValue> {
    handle(request, perform_worker_parse)
}

#[wasm_bindgen]
pub fn rton_worker_rton_size(request: JsValue) -> Result<JsValue, JsValue> {
    handle(request, perform_worker_rton_size)
}

#[wasm_bindgen]
pub fn rton_worker_text_surface(request: JsValue) -> Result<JsValue, JsValue> {
    handle(request, perform_worker_text_surface)
}

#[wasm_bindgen]
pub fn rton_worker_inspect(request: JsValue) -> Result<JsValue, JsValue> {
    handle(request, perform_worker_inspect)
}

#[wasm_bindgen]
pub fn rton_worker_crypto(request: JsValue) -> Result<JsValue, JsValue> {
    handle(request, perform_worker_rton_crypto)
}

#[wasm_bindgen]
pub fn rton_worker_crypto_limit(operation: JsValue) -> Result<u32, JsValue> {
    let operation: WorkerRtonCryptoOperation = serde_wasm_bindgen::from_value(operation)?;
    Ok(operation.web_input_limit() as u32)
}

#[wasm_bindgen]
pub fn rton_worker_hex_search(request: JsValue) -> Result<JsValue, JsValue> {
    console_error_panic_hook::set_once();
    let request = serde_wasm_bindgen::from_value(request)?;
    let response = hex_search(request).map_err(JsValue::from_str)?;
    to_js_value(&response)
}

fn hex_search(
    mut request: WorkerHexSearchRequest,
) -> Result<WorkerHexSearchResponse, &'static str> {
    HEX_BYTES.with_borrow_mut(|snapshot| {
        if let Some(bytes) = request.source.take() {
            *snapshot = Some(bytes);
        }
        let bytes = snapshot
            .as_deref()
            .ok_or("Hex search has no byte snapshot")?;
        Ok(perform_worker_hex_search(bytes, &request))
    })
}

#[wasm_bindgen]
pub fn rton_worker_batch_zip_source_limit() -> u32 {
    BATCH_SOURCE_LIMIT as u32
}

#[wasm_bindgen]
pub fn rton_worker_batch_zip_start(request: JsValue) -> Result<bool, JsValue> {
    console_error_panic_hook::set_once();
    let request: WorkerBatchZipStart = serde_wasm_bindgen::from_value(request)?;
    BATCH_ZIP.with(|cell| {
        let mut session = cell.borrow_mut();
        if session.is_some() {
            return Err(JsValue::from_str("RTON batch ZIP is already open"));
        }
        *session = Some(BatchZipBuilder::new(request.mode, request.encode_options));
        Ok(true)
    })
}

#[wasm_bindgen]
pub fn rton_worker_batch_zip_push(request: JsValue) -> Result<JsValue, JsValue> {
    let request: WorkerBatchZipEntry = serde_wasm_bindgen::from_value(request)?;
    BATCH_ZIP.with(|cell| {
        let mut session = cell.borrow_mut();
        let archive = session
            .as_mut()
            .ok_or_else(|| JsValue::from_str("RTON batch ZIP is not open"))?;
        to_js_value(&WorkerBatchZipEntryResponse {
            error: archive
                .push_with_original(
                    &request.path,
                    request.bytes,
                    request.format,
                    request.original,
                )
                .err(),
        })
    })
}

#[wasm_bindgen]
pub fn rton_worker_batch_zip_finish() -> Result<JsValue, JsValue> {
    let archive = BATCH_ZIP
        .with(|cell| cell.borrow_mut().take())
        .ok_or_else(|| JsValue::from_str("RTON batch ZIP is not open"))?;
    let bytes = archive
        .finish()
        .map_err(|error| JsValue::from_str(&error))?;
    to_js_value(&WorkerBatchZipResponse { bytes })
}

#[cfg(test)]
#[test]
fn hex_search_reuses_raw_edits_and_replaces_snapshots_without_parsing() {
    let find = |source, pattern: &[u8], ascii_insensitive| {
        hex_search(WorkerHexSearchRequest {
            source,
            pattern: pattern.to_vec(),
            ascii_insensitive,
        })
        .map(|response| response.result.matches)
    };
    assert!(find(None, b"ab", false).is_err());
    let first = find(Some(b"Ab\xffab".to_vec()), b"ab", false).unwrap();
    assert_eq!(first[0].offset, 3);
    assert_eq!(find(None, b"ab", true).unwrap().len(), 2);
    assert_eq!(find(None, &[0xff], false).unwrap()[0].offset, 2);
    assert!(find(Some(vec![]), &[0xff], false).unwrap().is_empty());
    assert!(find(None, &[0xff], false).unwrap().is_empty());
}
