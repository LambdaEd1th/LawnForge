//! Clipboard transfers and cancellable archive raster previews.
#[cfg(not(target_arch = "wasm32"))]
use crate::i18n::{Message, message};
use lawnforge_archive::preview::PreviewPng;
use lawnforge_handoff::EntryFile;

#[cfg(not(target_arch = "wasm32"))]
pub(crate) async fn render(file: EntryFile) -> Result<PreviewPng, String> {
    nsh_core::prelude::blocking(move || {
        lawnforge_archive::raster::render(file.bytes()).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(target_arch = "wasm32")]
pub(crate) async fn render(file: EntryFile) -> Result<PreviewPng, String> {
    use lawnforge_worker::{Connection, response};
    // The preview owns this connection. Closing it terminates a pending decode.
    lawnforge_archive::preview::check_read_size(file.bytes().len())?;
    let mut worker = Connection::open(
        lawnforge_worker::assets::IMAGE,
        "Image worker could not load",
        "Image worker disconnected",
    )?;
    let promise = worker.request("raster", js_sys::Uint8Array::from(file.bytes()).into())?;
    let png = response(promise, "Image decoding failed").await?;
    serde_wasm_bindgen::from_value(png).map_err(|error| error.to_string())
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn copy_preview_image(url: &str) -> Result<(), Message> {
    use base64::Engine;
    use std::borrow::Cow;

    let encoded = url
        .strip_prefix("data:image/png;base64,")
        .ok_or_else(|| message!("processing.preview-png"))?;
    let png = base64::engine::general_purpose::STANDARD
        .decode(encoded)
        .map_err(|error| message!("processing.decode", format = "PNG", error = error))?;
    let image = image::load_from_memory_with_format(&png, image::ImageFormat::Png)
        .map_err(|error| message!("processing.decode", format = "PNG", error = error))?
        .into_rgba8();
    let width = usize::try_from(image.width()).map_err(|_| message!("processing.preview-png"))?;
    let height = usize::try_from(image.height()).map_err(|_| message!("processing.preview-png"))?;
    set_clipboard_image(arboard::ImageData {
        width,
        height,
        bytes: Cow::Owned(image.into_raw()),
    })
    .map_err(|error| Message::Detail(error.to_string()))
}

#[cfg(not(target_arch = "wasm32"))]
fn set_clipboard_image(image: arboard::ImageData<'_>) -> Result<(), arboard::Error> {
    // On X11/Wayland the clipboard contents belong to this process; the
    // last handle must stay open after the background copy completes.
    #[cfg(target_os = "linux")]
    {
        static CLIPBOARD: std::sync::Mutex<Option<arboard::Clipboard>> =
            std::sync::Mutex::new(None);
        let mut clipboard = CLIPBOARD.lock().unwrap_or_else(|error| error.into_inner());
        if clipboard.is_none() {
            *clipboard = Some(arboard::Clipboard::new()?);
        }
        clipboard
            .as_mut()
            .expect("clipboard initialized")
            .set_image(image)
    }
    #[cfg(not(target_os = "linux"))]
    arboard::Clipboard::new()?.set_image(image)
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn begin_copy_preview_image(
    url: &str,
) -> Result<wasm_bindgen_futures::JsFuture, String> {
    use js_sys::{Array, Object, Reflect};
    use wasm_bindgen::{JsCast, JsValue};
    use wasm_bindgen_futures::{JsFuture, future_to_promise};
    use web_sys::{ClipboardItem, Response};

    let window =
        web_sys::window().ok_or_else(|| nsh_core::t!("processing.clipboard-unavailable"))?;
    let clipboard = window.navigator().clipboard();
    if !window.is_secure_context()
        || !Reflect::get(clipboard.as_ref(), &JsValue::from_str("write"))
            .is_ok_and(|write| write.is_function())
    {
        return Err(nsh_core::t!("processing.clipboard-unavailable"));
    }

    // WebKit requires `write` in the original click event. Give the browser
    // a promise for the PNG, rather than waiting for the blob before writing.
    let fetch = window.fetch_with_str(url);
    let read_error = nsh_core::t!("processing.preview-png");
    let png = future_to_promise(async move {
        let response: Response = JsFuture::from(fetch).await?.dyn_into()?;
        if !response.ok() {
            return Err(JsValue::from_str(&read_error));
        }
        JsFuture::from(response.blob()?).await
    });
    let items = Object::new();
    Reflect::set(&items, &JsValue::from_str("image/png"), &png)
        .map_err(crate::platform::js_error)?;
    let item = ClipboardItem::new_with_record_from_str_to_blob_promise(&items)
        .map_err(crate::platform::js_error)?;
    Ok(JsFuture::from(clipboard.write(&Array::of1(&item))))
}
