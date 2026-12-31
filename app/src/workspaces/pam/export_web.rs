//! Each export owns its Worker and result. The live preview never waits for
//! an animation to render or for a file to encode there.
use std::{sync::Arc, time::Duration};

use futures_channel::oneshot;
use futures_util::{future::Either, future::select, pin_mut};
use js_sys::{Array, Object, Reflect, Uint8Array};
use lawnforge_worker::{Connection, response};
use nsh_core::prelude::timer;
use pam_editor_core::{
    CompiledAnimation, ExportKind, ExportRequest, PamDocument, PamInfo, Rect, WorkerRequest,
    WorkerResponse,
};
use serde::Serialize;
use wasm_bindgen::JsValue;

use crate::platform::js_error;

const COPY_BUDGET: usize = 4 * 1024 * 1024;

pub(super) async fn export(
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
        let (register, transfers) = register_document(&document, rendered).await?;
        // A cancelled or timed-out export drops the connection and terminates
        // its Worker, releasing the document, GPU state and any remaining buffers.
        let mut worker = Connection::open(
            lawnforge_worker::assets::PAM_EXPORT,
            "PAM Worker could not run",
            "PAM export closed",
        )?;
        if !matches!(
            send(&mut worker, register, transfers, 60).await?,
            WorkerResponse::Registered
        ) {
            return Err("PAM Worker did not register the animation".into());
        }
        let wire = encode(&WorkerRequest::Export(request))?;
        match send(&mut worker, wire, Array::new(), 300).await? {
            WorkerResponse::Exported { bytes } => Ok(bytes),
            WorkerResponse::Registered => Err("PAM Worker returned no output".into()),
        }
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
        images.push(&asset);
    }
    let empty_timeline = CompiledAnimation::default();
    let wire = encode(&RegisterDocument {
        kind: "register_document",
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

async fn send(
    worker: &mut Connection,
    request: JsValue,
    transfers: Array,
    timeout_secs: u64,
) -> Result<WorkerResponse, String> {
    let envelope = Object::new();
    set(&envelope, "request", &request)?;
    let reply = response(
        worker.post(envelope, transfers)?,
        "PAM Worker returned no output",
    );
    let timeout = timer(Duration::from_secs(timeout_secs));
    pin_mut!(reply, timeout);
    match select(reply, timeout).await {
        Either::Left((value, _)) => {
            serde_wasm_bindgen::from_value(value?).map_err(|error| error.to_string())
        }
        Either::Right(_) => Err("PAM Worker did not finish in time".into()),
    }
}
