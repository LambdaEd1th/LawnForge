//! Thin Wasm entry points. The tool owns the protocol and conversion logic.
#![cfg(target_arch = "wasm32")]

use rsb_patch_tool::codec;
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub fn inspect_rsb_patch(request: JsValue) -> Result<JsValue, JsValue> {
    lawnforge_worker::dispatch(request, codec::inspect)
}

#[wasm_bindgen]
pub fn create_rsb_patch(request: JsValue) -> Result<JsValue, JsValue> {
    lawnforge_worker::dispatch(request, codec::create)
}

#[wasm_bindgen]
pub fn apply_rsb_patch(request: JsValue) -> Result<JsValue, JsValue> {
    lawnforge_worker::dispatch(request, codec::apply)
}
