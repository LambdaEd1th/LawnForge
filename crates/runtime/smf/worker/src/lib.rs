//! Thin Wasm entry points. The tool owns the protocol and conversion logic.
#![cfg(target_arch = "wasm32")]

use smf_tool::codec;
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub fn prepare_smf(request: JsValue) -> Result<JsValue, JsValue> {
    lawnforge_worker::dispatch(request, codec::prepare)
}

#[wasm_bindgen]
pub fn rebuild_smf(request: JsValue) -> Result<JsValue, JsValue> {
    lawnforge_worker::dispatch(request, codec::rebuild)
}
