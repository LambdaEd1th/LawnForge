use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use pam_editor_core::{
    ExportKind, ExportRequest, LoadedPamPayload, PamDocument, PamDocumentPayload, WorkerRequest,
    WorkerResponse,
};
use pam_editor_formats::{InputFile, TextFormat};

mod images_export;

pub use images_export::export_images;

static DOCUMENTS: OnceLock<Mutex<HashMap<u64, Arc<PamDocument>>>> = OnceLock::new();
static EXPORTS: OnceLock<Mutex<HashMap<u64, Arc<AtomicBool>>>> = OnceLock::new();

fn documents() -> &'static Mutex<HashMap<u64, Arc<PamDocument>>> {
    DOCUMENTS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn with_documents<T>(operation: impl FnOnce(&mut HashMap<u64, Arc<PamDocument>>) -> T) -> T {
    let mut documents = documents()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    operation(&mut documents)
}

fn with_exports<T>(operation: impl FnOnce(&mut HashMap<u64, Arc<AtomicBool>>) -> T) -> T {
    let mut exports = EXPORTS
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    operation(&mut exports)
}

pub async fn perform_worker_request(request: WorkerRequest) -> WorkerResponse {
    match request {
        WorkerRequest::Batch { requests } => {
            #[cfg(not(target_arch = "wasm32"))]
            {
                use rayon::prelude::*;

                let responses = requests
                    .into_par_iter()
                    .map(|request| {
                        if matches!(request, WorkerRequest::Batch { .. }) {
                            WorkerResponse::Error {
                                message: "Nested Worker batches are not supported".to_string(),
                            }
                        } else {
                            pollster::block_on(perform_single_request(request))
                        }
                    })
                    .collect();
                WorkerResponse::Batch { responses }
            }
            #[cfg(target_arch = "wasm32")]
            {
                let mut responses = Vec::with_capacity(requests.len());
                for request in requests {
                    if matches!(request, WorkerRequest::Batch { .. }) {
                        responses.push(WorkerResponse::Error {
                            message: "Nested Worker batches are not supported".to_string(),
                        });
                    } else {
                        responses.push(perform_single_request(request).await);
                    }
                }
                WorkerResponse::Batch { responses }
            }
        }
        request => perform_single_request(request).await,
    }
}

async fn perform_single_request(request: WorkerRequest) -> WorkerResponse {
    let result = match request {
        WorkerRequest::Ping => return WorkerResponse::Pong,
        WorkerRequest::Load { document_id, files } => {
            let files = files
                .into_iter()
                .map(|file| InputFile::new(file.path, Arc::<[u8]>::from(file.bytes)))
                .collect::<Vec<_>>();
            pam_editor_formats::load_pam_document(&files)
                .map_err(|error| error.to_string())
                .map(|loaded| {
                    let document = Arc::new(loaded.document);
                    let payload = LoadedPamPayload {
                        document: PamDocumentPayload::from(document.as_ref()),
                        loaded_images: loaded.loaded_images,
                        missing_images: loaded.missing_images,
                        original_pam_bytes: loaded.original_pam_bytes.unwrap_or_default(),
                    };
                    with_documents(|documents| {
                        documents.insert(document_id, document);
                    });
                    WorkerResponse::Loaded {
                        loaded: Box::new(payload),
                    }
                })
        }
        WorkerRequest::RegisterDocument {
            document_id,
            document,
        } => document
            .into_document()
            .map_err(|error| error.to_string())
            .map(|document| {
                with_documents(|documents| {
                    documents.insert(document_id, Arc::new(document));
                });
                WorkerResponse::Registered
            }),
        WorkerRequest::Export(request) => {
            let operation_id = request.operation_id;
            let cancelled = Arc::new(AtomicBool::new(false));
            with_exports(|exports| {
                exports.insert(operation_id, Arc::clone(&cancelled));
            });
            let result = export_registered_document(request, &cancelled)
                .await
                .map(|bytes| WorkerResponse::Exported { bytes });
            with_exports(|exports| {
                if exports
                    .get(&operation_id)
                    .is_some_and(|current| Arc::ptr_eq(current, &cancelled))
                {
                    exports.remove(&operation_id);
                }
            });
            result
        }
        WorkerRequest::CancelExport { operation_id, .. } => {
            with_exports(|exports| {
                if let Some(cancelled) = exports.get(&operation_id) {
                    cancelled.store(true, Ordering::Relaxed);
                }
            });
            Ok(WorkerResponse::Cancelled)
        }
        WorkerRequest::ReleaseDocument { document_id } => {
            with_documents(|documents| {
                documents.remove(&document_id);
            });
            Ok(WorkerResponse::Released)
        }
        WorkerRequest::Batch { .. } => unreachable!("batches are handled by the outer dispatcher"),
    };

    result.unwrap_or_else(|message| WorkerResponse::Error { message })
}

async fn export_registered_document(
    request: ExportRequest,
    cancelled: &AtomicBool,
) -> Result<Vec<u8>, String> {
    let document = with_documents(|documents| documents.get(&request.document_id).cloned())
        .ok_or_else(|| format!("Worker document {} is not registered", request.document_id))?;
    export_document(document, request, cancelled).await
}

/// Exports an already-loaded document without copying assets through a worker
/// payload. The caller owns the snapshot and runs this away from its UI loop.
/// The document and operation IDs are used by the worker registry only.
pub async fn export_document(
    document: Arc<PamDocument>,
    request: ExportRequest,
    cancelled: &AtomicBool,
) -> Result<Vec<u8>, String> {
    ensure_not_cancelled(cancelled)?;
    let bytes = match request.kind {
        ExportKind::Json => pam_editor_core::encode_json(&document.pam)
            .map(String::into_bytes)
            .map_err(|error| error.to_string()),
        ExportKind::Yaml => pam_editor_formats::encode_text(&document.pam, TextFormat::Yaml)
            .map(String::into_bytes)
            .map_err(|error| error.to_string()),
        ExportKind::Toml => pam_editor_formats::encode_text(&document.pam, TextFormat::Toml)
            .map(String::into_bytes)
            .map_err(|error| error.to_string()),
        ExportKind::Pam => {
            pam_editor_core::encode_pam_bytes(&document.pam).map_err(|error| error.to_string())
        }
        ExportKind::ImagesZip => images_export::export_images(&document, cancelled).await,
        ExportKind::Png | ExportKind::Apng | ExportKind::Webp => {
            export_frames(document, &request, cancelled).await
        }
    }?;
    ensure_not_cancelled(cancelled)?;
    Ok(bytes)
}

fn export_frames_selection(
    document: &PamDocument,
    request: &ExportRequest,
) -> Result<std::ops::RangeInclusive<usize>, String> {
    let [first, last] = if request.kind == ExportKind::Png {
        [request.current_frame, request.current_frame]
    } else {
        request.frame_range
    };
    if first > last {
        return Err("Animation export requires at least one frame".to_string());
    }
    let count = document
        .compiled
        .timeline(request.sprite)
        .map_or(0, Vec::len);
    if last >= count {
        return Err(format!(
            "Export frames {}–{} exceed the selected sprite's {count} frames",
            first.saturating_add(1),
            last.saturating_add(1),
        ));
    }
    Ok(first..=last)
}

async fn export_frames(
    document: Arc<PamDocument>,
    request: &ExportRequest,
    cancelled: &AtomicBool,
) -> Result<Vec<u8>, String> {
    let frames = export_frames_selection(&document, request)?.collect::<Vec<_>>();
    let [width, height] = request.size;
    let target = pam_editor_renderer::ExportTarget {
        size: request.size,
        scale: request.render_scale as f32,
    };
    target.validate().map_err(|error| error.to_string())?;
    match request.kind {
        ExportKind::Png => {
            let rendered = pam_editor_renderer::render_offscreen_frames_with_cancel(
                document,
                request.sprite,
                &frames,
                &request.image_filter,
                &request.sprite_filter,
                target,
                Some(cancelled),
            )
            .await
            .map_err(|error| error.to_string())?;
            pam_editor_formats::encode_png(&rendered[0], width, height)
                .map_err(|error| error.to_string())
        }
        ExportKind::Apng => {
            let mut encoder =
                pam_editor_formats::ApngEncoder::new(width, height, request.fps, frames.len())
                    .map_err(|error| error.to_string())?;
            {
                let mut consume = |frame: Vec<u8>| {
                    encoder
                        .write_frame(&frame, Some(cancelled))
                        .map_err(|error| error.to_string())
                };
                pam_editor_renderer::render_offscreen_frames_into_with_cancel(
                    document,
                    request.sprite,
                    &frames,
                    &request.image_filter,
                    &request.sprite_filter,
                    target,
                    Some(cancelled),
                    &mut consume,
                )
                .await
                .map_err(|error| error.to_string())?;
            }
            encoder.finish().map_err(|error| error.to_string())
        }
        ExportKind::Webp => {
            // Small frames can be compressed in parallel on native. Keep
            // this staging allocation bounded for higher export scales.
            const MAX_STAGED_RGBA: u64 = 64 * 1024 * 1024;
            let frame_bytes = u64::from(width) * u64::from(height) * 4;
            let batch_size = (MAX_STAGED_RGBA / frame_bytes).clamp(1, 8) as usize;
            let mut encoder = pam_editor_formats::AnimatedWebpEncoder::new(
                width,
                height,
                request.fps,
                frames.len(),
            )
            .map_err(|error| error.to_string())?;
            let mut batch = Vec::with_capacity(batch_size);
            {
                let mut consume = |frame: Vec<u8>| {
                    batch.push(frame);
                    if batch.len() == batch_size {
                        encoder
                            .write_frames(&batch, Some(cancelled))
                            .map_err(|error| error.to_string())?;
                        batch.clear();
                    }
                    Ok(())
                };
                pam_editor_renderer::render_offscreen_frames_into_with_cancel(
                    document,
                    request.sprite,
                    &frames,
                    &request.image_filter,
                    &request.sprite_filter,
                    target,
                    Some(cancelled),
                    &mut consume,
                )
                .await
                .map_err(|error| error.to_string())?;
            }
            if !batch.is_empty() {
                encoder
                    .write_frames(&batch, Some(cancelled))
                    .map_err(|error| error.to_string())?;
            }
            encoder.finish().map_err(|error| error.to_string())
        }
        _ => unreachable!(),
    }
}

fn ensure_not_cancelled(cancelled: &AtomicBool) -> Result<(), String> {
    if cancelled.load(Ordering::Relaxed) {
        Err("export was cancelled".to_string())
    } else {
        Ok(())
    }
}

#[cfg(target_arch = "wasm32")]
mod wasm {
    use serde::Serialize;
    use wasm_bindgen::prelude::*;

    use super::*;

    #[wasm_bindgen]
    pub async fn perform(request: JsValue) -> Result<JsValue, JsValue> {
        console_error_panic_hook::set_once();
        let request = serde_wasm_bindgen::from_value(request)
            .map_err(|error| JsValue::from_str(&error.to_string()))?;
        let response = perform_worker_request(request).await;
        let serializer =
            serde_wasm_bindgen::Serializer::new().serialize_large_number_types_as_bigints(true);
        response
            .serialize(&serializer)
            .map_err(|error| JsValue::from_str(&error.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use pam_editor_core::{ExportRequest, PamInfo, SpriteKey};

    use super::*;

    fn document_payload() -> PamDocumentPayload {
        PamDocumentPayload {
            source_name: "worker-test.pam".to_string(),
            pam: PamInfo {
                version: 6,
                frame_rate: 30,
                position: [0.0, 0.0],
                size: [64.0, 64.0],
                image: Vec::new(),
                sprite: Vec::new(),
                main_sprite: None,
            },
            images: Vec::new(),
            compiled: Default::default(),
            content_bounds: None,
        }
    }

    fn export_request(document_id: u64, kind: ExportKind) -> ExportRequest {
        ExportRequest {
            document_id,
            operation_id: document_id,
            kind,
            sprite: SpriteKey::Main,
            current_frame: 0,
            frame_range: [0, 0],
            image_filter: Vec::new(),
            sprite_filter: Vec::new(),
            size: [64, 64],
            render_scale: 1,
            fps: 30,
        }
    }

    fn animated_document() -> Arc<PamDocument> {
        let pam = serde_json::from_value(serde_json::json!({
            "version": 6, "frame_rate": 30, "position": [0, 0], "size": [16, 8],
            "image": [{"name": "square", "size": [2, 2], "transform": [1, 0, 0, 1, 0, 0]}],
            "sprite": [],
            "main_sprite": { "name": "main", "frame_rate": 30, "work_area": [0, 3], "frame": [
                {"append": [{"index": 1, "resource": 0}], "change": [{"index": 1, "transform": [1, 1]}]},
                {"change": [{"index": 1, "transform": [5, 1]}]},
                {"change": [{"index": 1, "transform": [9, 1]}]}
            ] }
        }))
        .unwrap();
        let image = pam_editor_core::ImageAsset::new(
            "square",
            2,
            2,
            Arc::<[u8]>::from([255, 0, 0, 255].repeat(4)),
            Arc::<[u8]>::from([]),
        );
        Arc::new(PamDocument::new("worker-animation.pam", pam, vec![Some(image)]).unwrap())
    }

    #[test]
    fn direct_serializer_uses_the_passed_snapshot_without_a_registry_entry() {
        let document = animated_document();
        for kind in [ExportKind::Json, ExportKind::Yaml, ExportKind::Toml] {
            let bytes = pollster::block_on(export_document(
                document.clone(),
                export_request(0, kind),
                &AtomicBool::new(false),
            ))
            .unwrap();
            let suffix = match kind {
                ExportKind::Json => "json",
                ExportKind::Yaml => "yaml",
                ExportKind::Toml => "toml",
                _ => unreachable!(),
            };
            let file = InputFile::new(format!("snapshot.pam.{suffix}"), Arc::<[u8]>::from(bytes));
            let reopened = pam_editor_formats::load_pam_document(&[file]).unwrap();
            assert_eq!(reopened.document.pam, document.pam);
        }
    }

    #[test]
    fn rejects_impossible_requests_before_gpu_or_encoder_allocation() {
        let document = animated_document();
        let not_cancelled = AtomicBool::new(false);
        let mut request = export_request(0, ExportKind::Apng);
        request.frame_range = [0, usize::MAX];
        let error = pollster::block_on(export_document(document.clone(), request, &not_cancelled))
            .unwrap_err();
        assert!(
            error.contains("exceed the selected sprite's 3 frames"),
            "{error}"
        );

        let mut request = export_request(0, ExportKind::Png);
        request.size = [u32::MAX, 2];
        let error = pollster::block_on(export_document(document.clone(), request, &not_cancelled))
            .unwrap_err();
        assert!(error.contains("not a valid RGBA image size"), "{error}");

        let mut request = export_request(0, ExportKind::Png);
        request.render_scale = 0;
        let error = pollster::block_on(export_document(document.clone(), request, &not_cancelled))
            .unwrap_err();
        assert!(
            error.contains("scale must be finite and positive"),
            "{error}"
        );

        let error = pollster::block_on(export_document(
            document,
            export_request(0, ExportKind::Png),
            &AtomicBool::new(true),
        ))
        .unwrap_err();
        assert!(error.contains("cancelled"), "{error}");
    }

    fn chunks(mut data: &[u8], riff: bool) -> Vec<(&[u8], &[u8])> {
        let mut chunks = Vec::new();
        while data.len() >= 8 {
            let (name, size) = if riff {
                (
                    &data[..4],
                    u32::from_le_bytes(data[4..8].try_into().unwrap()),
                )
            } else {
                (
                    &data[4..8],
                    u32::from_be_bytes(data[..4].try_into().unwrap()),
                )
            };
            let size = size as usize;
            chunks.push((name, &data[8..8 + size]));
            data = &data[8 + size + if riff { size % 2 } else { 4 }..];
        }
        chunks
    }

    #[test]
    #[ignore = "requires a real WGPU adapter; run explicitly on the desktop test host"]
    fn directly_exports_rendered_png_apng_and_webp() {
        let document = animated_document();
        let encode = |kind| {
            let mut request = export_request(0, kind);
            request.size = [32, 16];
            request.render_scale = 2;
            request.current_frame = 1;
            request.frame_range = [1, 2];
            request.fps = 25;
            pollster::block_on(export_document(
                document.clone(),
                request,
                &AtomicBool::new(false),
            ))
            .unwrap()
        };

        let png = image::load_from_memory(&encode(ExportKind::Png))
            .unwrap()
            .to_rgba8();
        assert_eq!(png.dimensions(), (32, 16));
        assert_eq!(png.get_pixel(11, 3).0, [255, 0, 0, 255]);
        assert_eq!(png.get_pixel(3, 3).0, [0, 0, 0, 0]);
        assert_eq!(png.get_pixel(19, 3).0, [0, 0, 0, 0]);

        let apng = encode(ExportKind::Apng);
        let sections = chunks(&apng[8..], false);
        let animation = sections
            .iter()
            .find(|(name, _)| *name == b"acTL")
            .unwrap()
            .1;
        assert_eq!(u32::from_be_bytes(animation[..4].try_into().unwrap()), 2);
        let frames: Vec<_> = sections
            .iter()
            .filter(|(name, _)| *name == b"fcTL")
            .collect();
        assert_eq!(frames.len(), 2);
        for (_, frame) in frames {
            assert_eq!(&frame[20..24], &[0, 1, 0, 25], "APNG frame delay");
        }

        let webp = encode(ExportKind::Webp);
        assert_eq!(&webp[0..4], b"RIFF");
        assert_eq!(&webp[8..12], b"WEBP");
        let sections = chunks(&webp[12..], true);
        let frames: Vec<_> = sections
            .iter()
            .filter(|(name, _)| *name == b"ANMF")
            .collect();
        assert_eq!(frames.len(), 2);
        for (_, frame) in frames {
            assert_eq!(&frame[6..12], &[31, 0, 0, 15, 0, 0], "WebP frame size");
            assert_eq!(&frame[12..15], &[40, 0, 0], "WebP frame duration (ms)");
        }
    }

    #[test]
    fn registered_documents_are_exported_and_released() {
        let document_id = 0xA11CE;
        let registered =
            pollster::block_on(perform_worker_request(WorkerRequest::RegisterDocument {
                document_id,
                document: document_payload(),
            }));
        assert!(matches!(registered, WorkerResponse::Registered));

        let exported = pollster::block_on(perform_worker_request(WorkerRequest::Export(
            export_request(document_id, ExportKind::Json),
        )));
        let WorkerResponse::Exported { bytes } = exported else {
            panic!("unexpected export response: {exported:?}");
        };
        let decoded: PamInfo = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(decoded, document_payload().pam);

        let released = pollster::block_on(perform_worker_request(WorkerRequest::ReleaseDocument {
            document_id,
        }));
        assert!(matches!(released, WorkerResponse::Released));
        let missing = pollster::block_on(perform_worker_request(WorkerRequest::Export(
            export_request(document_id, ExportKind::Json),
        )));
        assert!(matches!(missing, WorkerResponse::Error { .. }));
    }

    #[test]
    fn replacing_a_document_exports_edited_pam_bytes() {
        let document_id = 0xED17;
        let mut payload = document_payload();
        pollster::block_on(perform_worker_request(WorkerRequest::RegisterDocument {
            document_id,
            document: payload.clone(),
        }));
        payload.pam.size = [320.0, 240.0];
        payload.pam.frame_rate = 24;
        payload.pam.main_sprite = Some(pam_editor_core::SpriteInfo {
            name: Some("edited".into()),
            frame_rate: Some(24.0),
            work_area: Some([0, 1]),
            frame: vec![pam_editor_core::FrameInfo {
                label: Some("start".into()),
                stop: true,
                ..Default::default()
            }],
        });
        let expected = payload.pam.clone();
        pollster::block_on(perform_worker_request(WorkerRequest::RegisterDocument {
            document_id,
            document: payload,
        }));
        let result = pollster::block_on(perform_worker_request(WorkerRequest::Export(
            export_request(document_id, ExportKind::Pam),
        )));
        let WorkerResponse::Exported { bytes } = result else {
            panic!("{result:?}");
        };
        assert_eq!(pam_editor_core::decode_pam_bytes(&bytes).unwrap(), expected);
        pollster::block_on(perform_worker_request(WorkerRequest::ReleaseDocument {
            document_id,
        }));
    }

    #[test]
    fn cancellation_request_sets_the_active_export_token() {
        let operation_id = 0xCA11CE;
        let cancelled = Arc::new(AtomicBool::new(false));
        with_exports(|exports| {
            exports.insert(operation_id, Arc::clone(&cancelled));
        });
        let response = pollster::block_on(perform_worker_request(WorkerRequest::CancelExport {
            document_id: 1,
            operation_id,
        }));
        assert!(matches!(response, WorkerResponse::Cancelled));
        assert!(cancelled.load(Ordering::Relaxed));
        with_exports(|exports| {
            exports.remove(&operation_id);
        });
    }
}
