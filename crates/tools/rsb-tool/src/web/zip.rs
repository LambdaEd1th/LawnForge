//! One ZIP part owns a worker. Only bounded entry slices enter it and only
//! the browser-owned Blob comes back; cancellation can drop the whole part.
use crate::{
    processing::{open_worker, web_worker_response},
    web::zip_plan::ZIP_CHUNK_BYTES,
};
use js_sys::{Array, Uint8Array};
use lawnforge_worker::Connection;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{Blob, FileSystemDirectoryHandle, Url};

const SCRATCH_DIR: &str = "rsb-zip-exports";

pub struct ZipClient {
    worker: Connection,
    scratch: Option<Scratch>,
    opened: bool,
}

impl ZipClient {
    pub fn new() -> Result<Self, String> {
        Ok(Self {
            worker: open_worker("./assets/rsb/worker/rsb-zip-worker.js?v=7")?,
            scratch: Scratch::new(),
            opened: false,
        })
    }

    pub async fn add(&mut self, name: &str, data: &[u8]) -> Result<(), String> {
        if !self.opened {
            let options = self.scratch.as_ref().map_or(JsValue::NULL, |scratch| {
                Array::of2(
                    &JsValue::from_str(SCRATCH_DIR),
                    &JsValue::from_str(&scratch.0),
                )
                .into()
            });
            let staged = web_worker_response(self.worker.request("zip_open", options)?).await?;
            if staged.as_bool() != Some(true) {
                self.scratch = None;
            }
            self.opened = true;
        }
        let args = Array::of2(&JsValue::from_str(name), &JsValue::from(data.len() as u32));
        web_worker_response(self.worker.request("zip_begin", args.into())?).await?;
        for bytes in data.chunks(ZIP_CHUNK_BYTES) {
            let bytes = Uint8Array::from(bytes);
            web_worker_response(self.worker.request("zip_chunk", bytes.into())?).await?;
        }
        Ok(())
    }

    pub async fn finish(mut self) -> Result<ZipDownload, String> {
        let blob = web_worker_response(self.worker.request("zip_finish", JsValue::NULL)?)
            .await?
            .dyn_into::<Blob>()
            .map_err(|_| "ZIP 后台任务未返回下载文件".to_string())?;
        Ok(ZipDownload {
            blob,
            scratch: self.scratch.take(),
        })
    }
}

pub struct ZipDownload {
    pub blob: Blob,
    scratch: Option<Scratch>,
}

impl ZipDownload {
    /// Let the browser take its own reference, then release the page's URL.
    /// Only the underlying disk file needs a longer grace period.
    pub fn release_after_download(self, url: String) {
        let scratch = self.scratch;
        spawn_local(async move {
            gloo_timers::future::TimeoutFuture::new(1_000).await;
            let _ = Url::revoke_object_url(&url);
            if let Some(scratch) = scratch {
                gloo_timers::future::TimeoutFuture::new(119_000).await;
                drop(scratch);
            }
        });
    }
}

struct Scratch(String);

impl Scratch {
    fn new() -> Option<Self> {
        let window = web_sys::window()?;
        if !window.is_secure_context() {
            return None;
        }
        let storage = window.navigator().storage();
        if !js_sys::Reflect::get(storage.as_ref(), &JsValue::from_str("getDirectory"))
            .is_ok_and(|method| method.is_function())
        {
            return None;
        }
        let mut token = [0; 16];
        window
            .crypto()
            .ok()?
            .get_random_values_with_u8_array(&mut token)
            .ok()?;
        Some(Self(format!(
            "{}-{:032x}.zip",
            js_sys::Date::now() as u64,
            u128::from_be_bytes(token)
        )))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let name = std::mem::take(&mut self.0);
        spawn_local(async move {
            let Some(window) = web_sys::window() else {
                return;
            };
            let Ok(root) = JsFuture::from(window.navigator().storage().get_directory()).await
            else {
                return;
            };
            let Ok(root) = root.dyn_into::<FileSystemDirectoryHandle>() else {
                return;
            };
            let Ok(directory) = JsFuture::from(root.get_directory_handle(SCRATCH_DIR)).await else {
                return;
            };
            let Ok(directory) = directory.dyn_into::<FileSystemDirectoryHandle>() else {
                return;
            };
            // Terminating the worker can close a sync access handle just
            // after our first attempt to remove its private scratch file.
            for delay in [0, 100, 500] {
                gloo_timers::future::TimeoutFuture::new(delay).await;
                match JsFuture::from(directory.remove_entry(&name)).await {
                    Ok(_) => break,
                    Err(error)
                        if js_sys::Reflect::get(&error, &JsValue::from_str("name"))
                            .ok()
                            .and_then(|name| name.as_string())
                            .as_deref()
                            == Some("NotFoundError") =>
                    {
                        break;
                    }
                    Err(_) => {}
                }
            }
        });
    }
}
