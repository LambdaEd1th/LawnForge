use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use pam_editor_core::{ExportKind, ExportRequest, PamDocument};
use pam_editor_formats::TextFormat;

mod images_export;
#[cfg(any(target_arch = "wasm32", test))]
mod session;

pub use images_export::export_images;

/// Exports an already-loaded document without copying assets through a worker
/// payload. The caller owns the snapshot and runs this away from its UI loop.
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

#[cfg(test)]
mod tests {
    use pam_editor_core::{PamDocumentPayload, PamInfo, SpriteKey};
    use pam_editor_formats::InputFile;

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

    fn export_request(kind: ExportKind) -> ExportRequest {
        ExportRequest {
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
    fn text_exports_reopen_with_the_same_animation() {
        let document = animated_document();
        for kind in [ExportKind::Json, ExportKind::Yaml, ExportKind::Toml] {
            let bytes = pollster::block_on(export_document(
                document.clone(),
                export_request(kind),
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
        let mut request = export_request(ExportKind::Apng);
        request.frame_range = [0, usize::MAX];
        let error = pollster::block_on(export_document(document.clone(), request, &not_cancelled))
            .unwrap_err();
        assert!(
            error.contains("exceed the selected sprite's 3 frames"),
            "{error}"
        );

        let mut request = export_request(ExportKind::Png);
        request.size = [u32::MAX, 2];
        let error = pollster::block_on(export_document(document.clone(), request, &not_cancelled))
            .unwrap_err();
        assert!(error.contains("not a valid RGBA image size"), "{error}");

        let mut request = export_request(ExportKind::Png);
        request.render_scale = 0;
        let error = pollster::block_on(export_document(document.clone(), request, &not_cancelled))
            .unwrap_err();
        assert!(
            error.contains("scale must be finite and positive"),
            "{error}"
        );

        let error = pollster::block_on(export_document(
            document,
            export_request(ExportKind::Png),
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
            let mut request = export_request(kind);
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
    fn export_session_consumes_its_document_once() {
        use pam_editor_core::{WorkerRequest, WorkerResponse};
        let mut session = session::ExportSession::default();
        let export = || WorkerRequest::Export(export_request(ExportKind::Json));
        assert!(pollster::block_on(session.run(export())).is_err());
        let document = document_payload();
        let expected = document.pam.clone();
        let reply = pollster::block_on(session.run(WorkerRequest::RegisterDocument { document }));
        assert!(matches!(reply, Ok(WorkerResponse::Registered)));
        let result = pollster::block_on(session.run(export())).unwrap();
        let WorkerResponse::Exported { bytes } = result else {
            panic!("expected exported bytes");
        };
        assert_eq!(serde_json::from_slice::<PamInfo>(&bytes).unwrap(), expected);
        assert!(pollster::block_on(session.run(export())).is_err());
    }

    #[test]
    fn simultaneous_export_sessions_keep_their_own_documents() {
        use pam_editor_core::{WorkerRequest, WorkerResponse};
        let mut sessions = [
            session::ExportSession::default(),
            session::ExportSession::default(),
        ];
        for (session, rate) in sessions.iter_mut().zip([12, 24]) {
            let mut document = document_payload();
            document.pam.frame_rate = rate;
            pollster::block_on(session.run(WorkerRequest::RegisterDocument { document })).unwrap();
        }
        for (session, rate) in sessions.iter_mut().zip([12, 24]) {
            let result = pollster::block_on(
                session.run(WorkerRequest::Export(export_request(ExportKind::Pam))),
            )
            .unwrap();
            let WorkerResponse::Exported { bytes } = result else {
                panic!("expected PAM export")
            };
            assert_eq!(
                pam_editor_core::decode_pam_bytes(&bytes)
                    .unwrap()
                    .frame_rate,
                rate
            );
        }
    }
}
