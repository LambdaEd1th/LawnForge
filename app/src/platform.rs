//! Platform I/O shared by LawnForge's workspaces.
pub(crate) mod files;
pub(crate) mod image;

#[cfg(target_arch = "wasm32")]
pub(crate) fn js_error(error: wasm_bindgen::JsValue) -> String {
    error.as_string().unwrap_or_else(|| format!("{error:?}"))
}
