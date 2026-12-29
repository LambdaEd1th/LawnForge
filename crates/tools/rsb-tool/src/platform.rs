//! Platform adapters for preview URLs and image clipboard transfers.

#[cfg(not(target_arch = "wasm32"))]
pub fn preview_url(bytes: &[u8]) -> Result<String, String> {
    use base64::Engine;

    Ok(format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(bytes)
    ))
}

#[cfg(target_arch = "wasm32")]
pub fn preview_url(bytes: &[u8]) -> Result<String, String> {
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
pub fn release_preview_url(_url: &str) {}

#[cfg(target_arch = "wasm32")]
pub fn release_preview_url(url: &str) {
    if url.starts_with("blob:") {
        let _ = web_sys::Url::revoke_object_url(url);
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn copy_preview_image(url: &str) -> Result<(), String> {
    use base64::Engine;
    use std::borrow::Cow;

    let encoded = url
        .strip_prefix("data:image/png;base64,")
        .ok_or_else(|| "预览图像不是可复制的 PNG Data URL".to_string())?;
    let png = base64::engine::general_purpose::STANDARD
        .decode(encoded)
        .map_err(|error| format!("无法读取预览 PNG：{error}"))?;
    let image = image::load_from_memory_with_format(&png, image::ImageFormat::Png)
        .map_err(|error| format!("无法解码预览 PNG：{error}"))?
        .into_rgba8();
    let width = usize::try_from(image.width()).map_err(|_| "图像宽度超出范围".to_string())?;
    let height = usize::try_from(image.height()).map_err(|_| "图像高度超出范围".to_string())?;
    set_clipboard_image(arboard::ImageData {
        width,
        height,
        bytes: Cow::Owned(image.into_raw()),
    })
}

#[cfg(not(target_arch = "wasm32"))]
fn set_clipboard_image(image: arboard::ImageData<'_>) -> Result<(), String> {
    // On X11/Wayland the clipboard contents belong to this process; the
    // last handle must stay open after the background copy completes.
    #[cfg(target_os = "linux")]
    let result = {
        static CLIPBOARD: std::sync::Mutex<Option<arboard::Clipboard>> =
            std::sync::Mutex::new(None);
        let mut clipboard = CLIPBOARD.lock().unwrap_or_else(|error| error.into_inner());
        if clipboard.is_none() {
            *clipboard = Some(
                arboard::Clipboard::new()
                    .map_err(|error| format!("无法访问系统剪贴板：{error}"))?,
            );
        }
        clipboard
            .as_mut()
            .expect("clipboard initialized")
            .set_image(image)
    };
    #[cfg(not(target_os = "linux"))]
    let result = arboard::Clipboard::new()
        .map_err(|error| format!("无法访问系统剪贴板：{error}"))?
        .set_image(image);
    result.map_err(|error| format!("无法复制图像：{error}"))
}

#[cfg(target_arch = "wasm32")]
pub fn begin_copy_preview_image(url: &str) -> Result<wasm_bindgen_futures::JsFuture, String> {
    use js_sys::{Array, Object, Reflect};
    use wasm_bindgen::{JsCast, JsValue};
    use wasm_bindgen_futures::{JsFuture, future_to_promise};
    use web_sys::{ClipboardItem, Response};

    let window = web_sys::window().ok_or("当前环境无法访问浏览器窗口")?;
    let clipboard = window.navigator().clipboard();
    if !window.is_secure_context()
        || !Reflect::get(clipboard.as_ref(), &JsValue::from_str("write"))
            .is_ok_and(|write| write.is_function())
    {
        return Err("当前浏览器不支持写入图像剪贴板".into());
    }

    // WebKit requires `write` in the original click event. Give the browser
    // a promise for the PNG, rather than waiting for the blob before writing.
    let fetch = window.fetch_with_str(url);
    let png = future_to_promise(async move {
        let response: Response = JsFuture::from(fetch).await?.dyn_into()?;
        if !response.ok() {
            return Err(JsValue::from_str("无法读取预览 PNG"));
        }
        JsFuture::from(response.blob()?).await
    });
    let items = Object::new();
    Reflect::set(&items, &JsValue::from_str("image/png"), &png)
        .map_err(|error| format!("无法准备预览图像：{error:?}"))?;
    let item = ClipboardItem::new_with_record_from_str_to_blob_promise(&items)
        .map_err(|error| format!("无法准备剪贴板图像：{error:?}"))?;
    Ok(JsFuture::from(clipboard.write(&Array::of1(&item))))
}
