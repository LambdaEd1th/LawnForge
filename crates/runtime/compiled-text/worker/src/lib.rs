//! Thin Wasm entry points. The tool owns the protocol and conversion logic.
#![cfg(target_arch = "wasm32")]

use compiled_text_tool::codec;
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub fn decode_compiled_text(request: JsValue) -> Result<JsValue, JsValue> {
    lawnforge_worker::dispatch(request, codec::decode)
}

#[wasm_bindgen]
pub fn encode_compiled_text(request: JsValue) -> Result<JsValue, JsValue> {
    lawnforge_worker::dispatch(request, codec::encode)
}
