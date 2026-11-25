//! Each export owns its Worker and result. The live preview never waits for
//! an animation to render or for a file to encode there.
use std::{cell::RefCell, rc::Rc, sync::Arc, time::Duration};

use futures_channel::oneshot;
use futures_util::{future::Either, future::select, pin_mut};
use js_sys::{Array, Object, Reflect, Uint8Array};
use nsh_core::prelude::timer;
use pam_editor_core::{
    CompiledAnimation, ExportKind, ExportRequest, PamDocument, PamInfo, Rect, WorkerRequest,
    WorkerResponse,
};
use serde::{Deserialize, Serialize};
use wasm_bindgen::{JsCast, JsValue, closure::Closure};
use web_sys::{ErrorEvent, MessageEvent, Worker, WorkerOptions, WorkerType};

use crate::browser_files::js_error;

const COPY_BUDGET: usize = 4 * 1024 * 1024;

pub(crate) async fn export(
    document: Arc<PamDocument>,
    request: ExportRequest,
    cancellation: oneshot::Receiver<()>,
) -> Result<Option<Vec<u8>>, String> {
    let rendered = match request.kind {
        ExportKind::Png | ExportKind::Apng | ExportKind::Webp => true,
        ExportKind::Json | ExportKind::Yaml | ExportKind::Toml => false,
        _ => {
            return Err("The PAM export Worker does not save PAM or export the Sprites ZIP".into());
        }
    };
    let run = async move {
        let (register, transfers) =
            register_document(&document, request.document_id, rendered).await?;
        let job = WorkerGuard::new()?;
        match job.request(1, &register, Some(&transfers), 60).await? {
            WorkerResponse::Registered => {}
            WorkerResponse::Error { message } => return Err(message),
            _ => return Err("PAM Worker did not register the animation".into()),
        }
        let wire = encode(&WorkerRequest::Export(request))?;
        match job.request(2, &wire, None, 300).await? {
            WorkerResponse::Exported { bytes } => Ok(bytes),
            WorkerResponse::Error { message } => Err(message),
            _ => Err("PAM Worker returned no rendered image".into()),
        }
        // Dropping the Worker releases the registration, GPU state and any
        // remaining buffers, including on error or cancellation.
    };
    pin_mut!(run, cancellation);
    match select(cancellation, run).await {
        Either::Left(_) => Ok(None),
        Either::Right((result, _)) => result.map(Some),
    }
}

// Match the existing RegisterDocument protocol without cloning decoded
// pixels into a second Rust Vec or transferring unused encoded source PNGs.
#[derive(Serialize)]
struct RegisterDocument<'a> {
    #[serde(rename = "type")]
    kind: &'static str,
    document_id: u64,
    document: RegisteredScene<'a>,
}

#[derive(Serialize)]
struct RegisteredScene<'a> {
    source_name: &'a str,
    pam: &'a PamInfo,
    compiled: &'a CompiledAnimation,
    content_bounds: Option<Rect>,
    #[serde(with = "serde_wasm_bindgen::preserve")]
    images: JsValue,
}

async fn register_document(
    document: &PamDocument,
    document_id: u64,
    rendered: bool,
) -> Result<(JsValue, Array), String> {
    let images = Array::new();
    let transfers = Array::new();
    let mut copied = 0;
    for image in document.images.iter().filter(|_| rendered) {
        let Some(image) = image else {
            images.push(&JsValue::NULL);
            continue;
        };
        let length = u32::try_from(image.rgba.len()).map_err(|_| "PAM texture is too large")?;
        let pixels = Uint8Array::new_with_length(length);
        let mut offset = 0;
        while offset < image.rgba.len() {
            if copied == COPY_BUDGET {
                // Let the UI paint and receive Cancel even for a single
                // large texture. The temporary memory is owned by the job.
                timer(Duration::from_millis(1)).await;
                copied = 0;
            }
            let end = offset + (image.rgba.len() - offset).min(COPY_BUDGET - copied);
            pixels
                .subarray(offset as u32, end as u32)
                .copy_from(&image.rgba[offset..end]);
            copied += end - offset;
            offset = end;
        }
        transfers.push(&pixels.buffer());
        let asset = Object::new();
        set(&asset, "name", &JsValue::from_str(&image.name))?;
        set(&asset, "width", &JsValue::from(image.width))?;
        set(&asset, "height", &JsValue::from(image.height))?;
        set(&asset, "rgba", &pixels)?;
        set(&asset, "encoded", &Uint8Array::new_with_length(0))?;
        images.push(&asset);
    }
    let empty_timeline = CompiledAnimation::default();
    let wire = encode(&RegisterDocument {
        kind: "register_document",
        document_id,
        document: RegisteredScene {
            source_name: &document.source_name,
            pam: &document.pam,
            compiled: if rendered {
                &document.compiled
            } else {
                &empty_timeline
            },
            content_bounds: rendered.then(|| document.content_bounds()).flatten(),
            images: images.into(),
        },
    })?;
    Ok((wire, transfers))
}

fn encode(value: &impl Serialize) -> Result<JsValue, String> {
    value
        .serialize(
            &serde_wasm_bindgen::Serializer::new().serialize_large_number_types_as_bigints(true),
        )
        .map_err(|error| error.to_string())
}

fn set(object: &Object, field: &str, value: &JsValue) -> Result<(), String> {
    Reflect::set(object, &JsValue::from_str(field), value).map_err(js_error)?;
    Ok(())
}

#[derive(Deserialize)]
struct Reply {
    id: u32,
    ok: bool,
    response: Option<WorkerResponse>,
    error: Option<String>,
}

struct WorkerGuard(Worker);

impl WorkerGuard {
    fn new() -> Result<Self, String> {
        let options = WorkerOptions::new();
        options.set_type(WorkerType::Module);
        Worker::new_with_options("./assets/pam/worker/pam-worker.js", &options)
            .map(Self)
            .map_err(js_error)
    }

    async fn request(
        &self,
        id: u32,
        request: &JsValue,
        transfer: Option<&Array>,
        timeout_secs: u64,
    ) -> Result<WorkerResponse, String> {
        let envelope = Object::new();
        set(&envelope, "id", &JsValue::from(id))?;
        set(&envelope, "request", request)?;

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
        let on_error = Closure::<dyn FnMut(ErrorEvent)>::new({
            let send = send.clone();
            move |event: ErrorEvent| {
                if let Some(send) = send.borrow_mut().take() {
                    let message = event.message();
                    let _ = send.send(Err(if message.is_empty() {
                        "PAM Worker could not run".to_owned()
                    } else {
                        message
                    }));
                }
            }
        });
        let on_message_error = Closure::<dyn FnMut(MessageEvent)>::new(move |_: MessageEvent| {
            if let Some(send) = send.borrow_mut().take() {
                let _ = send.send(Err("PAM Worker response could not be decoded".to_owned()));
            }
        });
        let _listeners = Listeners(&self.0);
        self.0
            .set_onmessage(Some(on_message.as_ref().unchecked_ref()));
        self.0.set_onerror(Some(on_error.as_ref().unchecked_ref()));
        self.0
            .set_onmessageerror(Some(on_message_error.as_ref().unchecked_ref()));
        if let Some(transfer) = transfer {
            self.0
                .post_message_with_transfer(&envelope, transfer)
                .map_err(js_error)?;
        } else {
            self.0.post_message(&envelope).map_err(js_error)?;
        }
        let timeout = timer(Duration::from_secs(timeout_secs));
        pin_mut!(receive, timeout);
        let value = match select(receive, timeout).await {
            Either::Left((value, _)) => value.map_err(|_| "PAM Worker did not respond")??,
            Either::Right(_) => return Err("PAM Worker did not finish in time".into()),
        };
        let reply: Reply =
            serde_wasm_bindgen::from_value(value).map_err(|error| error.to_string())?;
        if reply.id != id {
            return Err("PAM Worker returned an unexpected response".into());
        }
        if reply.ok
            && let Some(response) = reply.response
        {
            return Ok(response);
        }
        Err(reply
            .error
            .unwrap_or_else(|| "PAM Worker returned no output".to_owned()))
    }
}

struct Listeners<'a>(&'a Worker);

impl Drop for Listeners<'_> {
    fn drop(&mut self) {
        self.0.set_onmessage(None);
        self.0.set_onerror(None);
        self.0.set_onmessageerror(None);
    }
}

impl Drop for WorkerGuard {
    fn drop(&mut self) {
        self.0.terminate();
    }
}
