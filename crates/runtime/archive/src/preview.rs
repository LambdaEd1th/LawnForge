//! PNG data and preview URL ownership shared by archive tools.
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Debug, Serialize, Deserialize)]
pub struct PreviewPng {
    #[serde(with = "serde_bytes")]
    pub bytes: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

#[derive(Clone)]
pub struct PreviewAsset(Arc<PreviewAssetInner>);

struct PreviewAssetInner {
    url: Arc<str>,
}

impl PreviewAsset {
    pub fn from_png(bytes: &[u8]) -> Result<Self, String> {
        preview_url(bytes).map(Self::new)
    }

    fn new(url: String) -> Self {
        Self(Arc::new(PreviewAssetInner {
            url: Arc::from(url),
        }))
    }

    pub fn url(&self) -> Arc<str> {
        Arc::clone(&self.0.url)
    }
}

impl PartialEq for PreviewAsset {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl std::fmt::Debug for PreviewAsset {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("PreviewAsset")
            .field("url", &self.0.url.split(':').next().unwrap_or_default())
            .finish()
    }
}

impl Drop for PreviewAssetInner {
    fn drop(&mut self) {
        release_preview_url(&self.url);
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn preview_url(bytes: &[u8]) -> Result<String, String> {
    use base64::Engine;

    Ok(format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(bytes)
    ))
}

#[cfg(target_arch = "wasm32")]
fn preview_url(bytes: &[u8]) -> Result<String, String> {
    let array = js_sys::Uint8Array::from(bytes);
    let parts = js_sys::Array::new();
    parts.push(array.as_ref());
    let options = web_sys::BlobPropertyBag::new();
    options.set_type("image/png");
    let blob = web_sys::Blob::new_with_u8_array_sequence_and_options(&parts, &options)
        .map_err(|error| format!("{error:?}"))?;
    web_sys::Url::create_object_url_with_blob(&blob).map_err(|error| format!("{error:?}"))
}

#[cfg(not(target_arch = "wasm32"))]
fn release_preview_url(_url: &str) {}

#[cfg(target_arch = "wasm32")]
fn release_preview_url(url: &str) {
    if url.starts_with("blob:") {
        let _ = web_sys::Url::revoke_object_url(url);
    }
}

const MAX_READ_BYTES: usize = 256 * 1024 * 1024;

pub fn check_read_size(length: usize) -> Result<(), String> {
    if length > MAX_READ_BYTES {
        return Err("此操作需要一次读取超过 256 MiB，已停止以避免浏览器内存耗尽；请使用桌面版处理。归档仍可按需浏览。".into());
    }
    Ok(())
}
