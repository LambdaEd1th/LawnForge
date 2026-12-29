//! Standalone requests own their Worker. ZIP batches keep a guard across
//! pushes. Hex search uses a multi-request connection for a single snapshot.
use std::{cell::RefCell, rc::Rc};

use futures_channel::oneshot;
use js_sys::{Array, Object, Reflect};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use wasm_bindgen::{JsCast, JsValue, closure::Closure};
use web_sys::{ErrorEvent, MessageEvent, Worker};

use lawnforge_worker::{js_error_string as js_error, module_worker};

pub(super) const WORKER_URL: &str = "./assets/rton/worker/rton-worker-runtime.js";

#[derive(Deserialize)]
struct Reply<T> {
    ok: bool,
    response: Option<T>,
    error: Option<String>,
}

pub(super) async fn request<T: DeserializeOwned>(
    kind: &str,
    request: &impl Serialize,
) -> Result<T, String> {
    run(request_message(kind, request)?).await
}

pub(super) fn request_message(kind: &str, request: &impl Serialize) -> Result<Object, String> {
    let message = message(kind)?;
    field(
        &message,
        "request",
        &serde_wasm_bindgen::to_value(request).map_err(|error| error.to_string())?,
    )?;
    Ok(message)
}

pub(super) async fn text_file<T: DeserializeOwned>(
    file: web_sys::File,
    format: rton_editor_core::TextFormat,
) -> Result<T, String> {
    let message = message("text-surface-file")?;
    field(&message, "file", file.as_ref())?;
    field(
        &message,
        "format",
        &serde_wasm_bindgen::to_value(&format).map_err(|error| error.to_string())?,
    )?;
    run(message).await
}

pub(super) fn field(message: &Object, name: &str, value: &JsValue) -> Result<(), String> {
    Reflect::set(message, &JsValue::from_str(name), value)
        .map(|_| ())
        .map_err(js_error)
}

pub(super) fn message(kind: &str) -> Result<Object, String> {
    let message = Object::new();
    field(&message, "kind", &JsValue::from_str(kind))?;
    field(&message, "id", &JsValue::from_f64(1.0))?;
    Ok(message)
}

async fn run<T: DeserializeOwned>(message: Object) -> Result<T, String> {
    send(&WorkerGuard::new()?, message, None).await
}

pub(super) async fn send<T: DeserializeOwned>(
    worker: &WorkerGuard,
    message: Object,
    transfer: Option<&Array>,
) -> Result<T, String> {
    let reply: Reply<T> = serde_wasm_bindgen::from_value(receive(worker, message, transfer).await?)
        .map_err(|error| error.to_string())?;
    if reply.ok
        && let Some(response) = reply.response
    {
        return Ok(response);
    }
    Err(reply
        .error
        .unwrap_or_else(|| "RTON worker returned no output".to_owned()))
}

pub(super) async fn send_blob(
    worker: &WorkerGuard,
    message: Object,
) -> Result<web_sys::Blob, String> {
    let reply = receive(worker, message, None).await?;
    let field = |key: &str| Reflect::get(&reply, &JsValue::from_str(key)).map_err(js_error);
    if field("ok")?.as_bool() == Some(true) {
        field("response")?
            .dyn_into::<web_sys::Blob>()
            .map_err(|_| "RTON batch worker returned no ZIP Blob".to_owned())
    } else {
        Err(field("error")?
            .as_string()
            .unwrap_or_else(|| "RTON batch worker returned no output".to_owned()))
    }
}

pub(super) struct WorkerGuard(Worker);

impl WorkerGuard {
    pub(super) fn new() -> Result<Self, String> {
        module_worker(WORKER_URL).map(Self)
    }
}

async fn receive(
    worker: &WorkerGuard,
    message: Object,
    transfer: Option<&Array>,
) -> Result<JsValue, String> {
    let (send, receive) = oneshot::channel();
    let send = Rc::new(RefCell::new(Some(send)));
    let on_message = Closure::<dyn FnMut(MessageEvent)>::new({
        let send = send.clone();
        move |event: MessageEvent| {
            if let Some(send) = send.borrow_mut().take() {
                let _ = send.send(Ok(event.data()));
            }
        }
    });
    let on_error = Closure::<dyn FnMut(ErrorEvent)>::new(move |event: ErrorEvent| {
        if let Some(send) = send.borrow_mut().take() {
            let message = event.message();
            let _ = send.send(Err(if message.is_empty() {
                "RTON Web Worker could not start".to_string()
            } else {
                message
            }));
        }
    });
    // Also clear handlers when an in-flight request is dropped.
    let _listeners = Listeners(&worker.0);
    worker
        .0
        .set_onmessage(Some(on_message.as_ref().unchecked_ref()));
    worker
        .0
        .set_onerror(Some(on_error.as_ref().unchecked_ref()));
    if let Some(transfer) = transfer {
        worker
            .0
            .post_message_with_transfer(&message, transfer)
            .map_err(js_error)?;
    } else {
        worker.0.post_message(&message).map_err(js_error)?;
    }
    receive.await.map_err(|_| "RTON worker did not respond")?
}

struct Listeners<'a>(&'a Worker);
impl Drop for Listeners<'_> {
    fn drop(&mut self) {
        self.0.set_onmessage(None);
        self.0.set_onerror(None);
    }
}

impl Drop for WorkerGuard {
    fn drop(&mut self) {
        self.0.set_onmessage(None);
        self.0.set_onerror(None);
        self.0.terminate();
    }
}
