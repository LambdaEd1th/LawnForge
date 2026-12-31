//! Thin Wasm entry points. The tool owns the protocol and conversion logic.
#![cfg(target_arch = "wasm32")]

use wasm_bindgen::prelude::*;
use wem_tool::codec;

#[wasm_bindgen]
pub fn prepare_audio(request: JsValue) -> Result<JsValue, JsValue> {
    lawnforge_worker::dispatch(request, codec::prepare)
}

#[wasm_bindgen]
pub fn convert_audio(request: JsValue) -> Result<JsValue, JsValue> {
    lawnforge_worker::dispatch(request, codec::convert)
}
