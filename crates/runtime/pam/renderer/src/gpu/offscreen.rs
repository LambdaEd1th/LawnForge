use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use futures_channel::oneshot;
use pam_editor_core::{PamDocument, SpriteKey};

use crate::{RendererError, Result, StageScene};

use super::geometry::{draw_commands_to_quads, export_camera};
use super::{GpuRenderer, RenderTarget};

const COPY_BYTES_PER_ROW_ALIGNMENT: u32 = 256;
const EXPORT_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
#[cfg(target_arch = "wasm32")]
const MAX_EXPORT_PIXELS: u64 = 16_777_216;
const MAX_STAGED_READBACK_BYTES: u64 = 64 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ExportTarget {
    pub size: [u32; 2],
    pub scale: f32,
}

impl ExportTarget {
    /// Reject sizes that cannot be rendered before opening a device or an
    /// encoder. The selected device may have a lower per-axis limit.
    pub fn validate(self) -> Result<()> {
        let [width, height] = self.size;
        if width == 0 || height == 0 || padded_row(width).is_none() {
            return Err(RendererError::ExportTarget(format!(
                "{width}×{height} is not a valid RGBA image size",
            )));
        }
        #[cfg(target_arch = "wasm32")]
        if u64::from(width) * u64::from(height) > MAX_EXPORT_PIXELS {
            return Err(RendererError::ExportTarget(format!(
                "{width}×{height} exceeds the Web export limit of {MAX_EXPORT_PIXELS} pixels per frame",
            )));
        }
        if !self.scale.is_finite() || self.scale <= 0.0 {
            return Err(RendererError::ExportTarget(
                "render scale must be finite and positive".into(),
            ));
        }
        Ok(())
    }
}

fn padded_row(width: u32) -> Option<u32> {
    width
        .checked_mul(4)?
        .checked_next_multiple_of(COPY_BYTES_PER_ROW_ALIGNMENT)
}

pub async fn render_offscreen_frames(
    document: Arc<PamDocument>,
    sprite: SpriteKey,
    frames: &[usize],
    image_filter: &[bool],
    sprite_filter: &[bool],
    target: ExportTarget,
) -> Result<Vec<Vec<u8>>> {
    render_offscreen_frames_with_cancel(
        document,
        sprite,
        frames,
        image_filter,
        sprite_filter,
        target,
        None,
    )
    .await
}

pub async fn render_offscreen_frames_with_cancel(
    document: Arc<PamDocument>,
    sprite: SpriteKey,
    frames: &[usize],
    image_filter: &[bool],
    sprite_filter: &[bool],
    target: ExportTarget,
    cancelled: Option<&AtomicBool>,
) -> Result<Vec<Vec<u8>>> {
    let mut output = Vec::with_capacity(frames.len());
    let mut consume = |frame| {
        output.push(frame);
        Ok(())
    };
    render_offscreen_frames_into_with_cancel(
        document,
        sprite,
        frames,
        image_filter,
        sprite_filter,
        target,
        cancelled,
        &mut consume,
    )
    .await?;
    Ok(output)
}

#[allow(clippy::too_many_arguments)]
pub async fn render_offscreen_frames_into_with_cancel(
    document: Arc<PamDocument>,
    sprite: SpriteKey,
    frames: &[usize],
    image_filter: &[bool],
    sprite_filter: &[bool],
    target: ExportTarget,
    cancelled: Option<&AtomicBool>,
    consume: &mut impl FnMut(Vec<u8>) -> std::result::Result<(), String>,
) -> Result<()> {
    target.validate()?;
    ensure_not_cancelled(cancelled)?;
    if frames.is_empty() {
        return Ok(());
    }
    let frame_count = document.compiled.timeline(sprite).map_or(0, Vec::len);
    if let Some(&frame) = frames.iter().find(|&&frame| frame >= frame_count) {
        return Err(RendererError::ExportTarget(format!(
            "frame {} is outside the selected sprite's {frame_count} frames",
            frame.saturating_add(1),
        )));
    }
    let gpu = export_gpu().await?;
    ensure_not_cancelled(cancelled)?;
    let device = &gpu.device;
    let queue = &gpu.queue;
    let [width, height] = target.size;
    let unpadded = width * 4;
    let padded = padded_row(width).expect("export dimensions validated before GPU setup");
    let slot_bytes = u64::from(padded) * u64::from(height);
    let limits = device.limits();
    if width.max(height) > limits.max_texture_dimension_2d || slot_bytes > limits.max_buffer_size {
        return Err(RendererError::ExportTarget(format!(
            "{width}×{height} exceeds this GPU's texture or buffer limit",
        )));
    }
    validate_export_assets(&document, limits.max_texture_dimension_2d)?;
    let mut renderer = GpuRenderer::new(device, queue, EXPORT_FORMAT);
    let scene = StageScene {
        document: Some(document.clone()),
        document_revision: 1,
        sprite,
        image_filter: image_filter.to_vec(),
        sprite_filter: sprite_filter.to_vec(),
        boundary: false,
        ..StageScene::default()
    };
    renderer.ensure_document_textures(&scene);
    let camera = export_camera(&document, target.scale);
    let build_quads = |frame: &usize| -> Result<_> {
        ensure_not_cancelled(cancelled)?;
        let commands = document.compiled.flatten_frame(
            &document.pam,
            &document.images,
            sprite,
            *frame,
            image_filter,
            sprite_filter,
        )?;
        Ok(draw_commands_to_quads(&commands, &document.images, camera))
    };

    let pipeline_depth = frames
        .len()
        .min((MAX_STAGED_READBACK_BYTES / slot_bytes).clamp(1, 3) as usize);
    let targets = (0..pipeline_depth)
        .map(|index| ReadbackTarget::new(device, width, height, padded, index))
        .collect::<Vec<_>>();
    let mut pending = VecDeque::<PendingReadback>::with_capacity(pipeline_depth);
    for (index, frame) in frames.iter().enumerate() {
        ensure_not_cancelled(cancelled)?;
        if pending.len() == pipeline_depth {
            let readback = pending.pop_front().expect("full readback pipeline");
            let rgba = finish_readback(
                device,
                &targets[readback.slot],
                readback,
                unpadded,
                padded,
                height,
                cancelled,
            )
            .await?;
            consume(rgba).map_err(RendererError::FrameConsumer)?;
        }
        let quads = build_quads(frame)?;
        let slot = index % pipeline_depth;
        let target = &targets[slot];
        renderer.render_quads(
            RenderTarget {
                view: &target.view,
                x: 0,
                y: 0,
                width,
                height,
                scale_factor: 1.0,
                clear: wgpu::Color::TRANSPARENT,
                corner_radii: [0.0; 4],
            },
            &quads,
        )?;
        pending.push_back(begin_readback(
            device, queue, target, width, height, padded, slot,
        ));
    }
    while let Some(readback) = pending.pop_front() {
        let rgba = finish_readback(
            device,
            &targets[readback.slot],
            readback,
            unpadded,
            padded,
            height,
            cancelled,
        )
        .await?;
        consume(rgba).map_err(RendererError::FrameConsumer)?;
    }
    ensure_not_cancelled(cancelled)?;
    Ok(())
}

fn validate_export_assets(document: &PamDocument, max_dimension: u32) -> Result<()> {
    for asset in document.images.iter().flatten() {
        if asset.width == 0
            || asset.height == 0
            || asset.width.max(asset.height) > max_dimension
            || u64::from(asset.width) * u64::from(asset.height) * 4 != asset.rgba.len() as u64
        {
            return Err(RendererError::ExportTarget(format!(
                "image {:?} ({}×{}) cannot be uploaded to this GPU",
                asset.name, asset.width, asset.height,
            )));
        }
    }
    Ok(())
}

struct ExportGpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
    // WebGL2 creates its device from this context even when all drawing is
    // to textures. Keep the canvas alive until rendering has finished.
    _surface: Option<wgpu::Surface<'static>>,
    _instance: wgpu::Instance,
}

async fn request_export_gpu(
    instance: wgpu::Instance,
    surface: Option<wgpu::Surface<'static>>,
) -> Result<ExportGpu> {
    let adapter = instance
        .request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: surface.as_ref(),
            force_fallback_adapter: false,
            apply_limit_buckets: false,
        })
        .await
        .map_err(|_| RendererError::NoAdapter)?;
    let render_usages = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC;
    if !adapter
        .get_texture_format_features(EXPORT_FORMAT)
        .allowed_usages
        .contains(render_usages)
    {
        return Err(RendererError::ExportTarget(
            "this GPU cannot render to and copy from the sRGB export texture".into(),
        ));
    }
    let (device, queue) = adapter
        .request_device(&wgpu::DeviceDescriptor {
            label: Some("pam-editor export device"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::downlevel_webgl2_defaults()
                .using_resolution(adapter.limits()),
            experimental_features: wgpu::ExperimentalFeatures::disabled(),
            memory_hints: wgpu::MemoryHints::MemoryUsage,
            default_queue: Default::default(),
            trace: wgpu::Trace::Off,
        })
        .await?;
    Ok(ExportGpu {
        device,
        queue,
        _surface: surface,
        _instance: instance,
    })
}

#[cfg(not(target_arch = "wasm32"))]
async fn export_gpu() -> Result<ExportGpu> {
    request_export_gpu(wgpu::Instance::default(), None).await
}

#[cfg(target_arch = "wasm32")]
async fn export_gpu() -> Result<ExportGpu> {
    use futures_util::future::{Either, select};
    use gloo_timers::future::TimeoutFuture;
    use std::pin::pin;

    async fn request(backend: wgpu::Backends, with_canvas: bool) -> Result<ExportGpu> {
        if !wgpu::Instance::enabled_backend_features().contains(backend) {
            return Err(RendererError::NoAdapter);
        }
        let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
        descriptor.backends = backend;
        let instance = wgpu::Instance::new(descriptor);
        let surface = if with_canvas {
            // A WebGL2 adapter cannot be requested without a compatible
            // surface. A 1×1 worker-owned canvas supplies the context; frame
            // dimensions are set independently on the readback textures.
            let canvas = web_sys::OffscreenCanvas::new(1, 1)
                .map_err(|error| RendererError::WebCanvas(format!("{error:?}")))?;
            Some(
                instance
                    .create_surface(wgpu::SurfaceTarget::OffscreenCanvas(canvas))
                    .map_err(|error| RendererError::WebCanvas(error.to_string()))?,
            )
        } else {
            None
        };
        match select(
            pin!(request_export_gpu(instance, surface)),
            pin!(TimeoutFuture::new(8_000)),
        )
        .await
        {
            Either::Left((result, _)) => result,
            Either::Right(_) => Err(RendererError::GpuTimeout("requesting a browser GPU device")),
        }
    }

    match request(wgpu::Backends::BROWSER_WEBGPU, false).await {
        Ok(gpu) => Ok(gpu),
        Err(webgpu) => request(wgpu::Backends::GL, true).await.map_err(|webgl| {
            RendererError::WebCanvas(format!("WebGPU: {webgpu}; WebGL2: {webgl}"))
        }),
    }
}

struct ReadbackTarget {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    buffer: wgpu::Buffer,
}

impl ReadbackTarget {
    fn new(device: &wgpu::Device, width: u32, height: u32, padded: u32, index: usize) -> Self {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some(&format!("pam-editor export target {index}")),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: EXPORT_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let view = texture.create_view(&Default::default());
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(&format!("pam-editor export readback {index}")),
            size: padded as u64 * height as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        Self {
            texture,
            view,
            buffer,
        }
    }
}

struct PendingReadback {
    slot: usize,
    receiver: oneshot::Receiver<std::result::Result<(), wgpu::BufferAsyncError>>,
    #[cfg(not(target_arch = "wasm32"))]
    submission: Option<wgpu::SubmissionIndex>,
}

fn begin_readback(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    target: &ReadbackTarget,
    width: u32,
    height: u32,
    padded: u32,
    slot: usize,
) -> PendingReadback {
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("pam-editor export copy"),
    });
    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture: &target.texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &target.buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(padded),
                rows_per_image: Some(height),
            },
        },
        wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );
    let _submission = queue.submit(Some(encoder.finish()));

    let slice = target.buffer.slice(..);
    let (sender, receiver) = oneshot::channel();
    slice.map_async(wgpu::MapMode::Read, move |result| {
        let _ = sender.send(result);
    });
    PendingReadback {
        slot,
        receiver,
        #[cfg(not(target_arch = "wasm32"))]
        submission: _submission,
    }
}

#[allow(clippy::too_many_arguments)]
async fn finish_readback(
    device: &wgpu::Device,
    target: &ReadbackTarget,
    mut readback: PendingReadback,
    unpadded: u32,
    padded: u32,
    height: u32,
    cancelled: Option<&AtomicBool>,
) -> Result<Vec<u8>> {
    wait_readback(device, &mut readback, cancelled).await?;
    collect_rgba(target, unpadded, padded, height)
}

#[cfg(not(target_arch = "wasm32"))]
async fn wait_readback(
    device: &wgpu::Device,
    readback: &mut PendingReadback,
    cancelled: Option<&AtomicBool>,
) -> Result<()> {
    use std::time::{Duration, Instant};

    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        ensure_not_cancelled(cancelled)?;
        if let Some(result) = readback
            .receiver
            .try_recv()
            .map_err(|_| RendererError::CallbackDropped)?
        {
            return result.map_err(RendererError::from);
        }
        if Instant::now() >= deadline {
            return Err(RendererError::GpuTimeout("reading an animation frame"));
        }
        match device.poll(wgpu::PollType::Wait {
            submission_index: readback.submission.clone(),
            timeout: Some(Duration::from_millis(50)),
        }) {
            Ok(_) | Err(wgpu::PollError::Timeout) => {}
            Err(error) => return Err(RendererError::BufferAccess(error.to_string())),
        }
    }
}

#[cfg(target_arch = "wasm32")]
async fn wait_readback(
    device: &wgpu::Device,
    readback: &mut PendingReadback,
    cancelled: Option<&AtomicBool>,
) -> Result<()> {
    let deadline = js_sys::Date::now() + 15_000.0;
    loop {
        ensure_not_cancelled(cancelled)?;
        // Browser WebGPU dispatches callbacks on the Worker event loop;
        // wgpu-core's WebGL2 needs an explicit poll. Service both paths.
        device
            .poll(wgpu::PollType::Poll)
            .map_err(|error| RendererError::BufferAccess(error.to_string()))?;
        if let Some(result) = readback
            .receiver
            .try_recv()
            .map_err(|_| RendererError::CallbackDropped)?
        {
            return result.map_err(RendererError::from);
        }
        if js_sys::Date::now() >= deadline {
            return Err(RendererError::GpuTimeout("reading an animation frame"));
        }
        gloo_timers::future::TimeoutFuture::new(4).await;
    }
}

fn collect_rgba(
    target: &ReadbackTarget,
    unpadded: u32,
    padded: u32,
    height: u32,
) -> Result<Vec<u8>> {
    let mapped = target
        .buffer
        .slice(..)
        .get_mapped_range()
        .map_err(|error| RendererError::BufferAccess(error.to_string()))?;
    let mut rgba = vec![0; unpadded as usize * height as usize];
    for row in 0..height as usize {
        let source = &mapped[row * padded as usize..row * padded as usize + unpadded as usize];
        let destination = &mut rgba[row * unpadded as usize..(row + 1) * unpadded as usize];
        destination.copy_from_slice(source);
    }
    drop(mapped);
    target.buffer.unmap();
    Ok(rgba)
}

// A hosted GTK widget doesn't own a swap-chain surface, so stage preview
// uses the same WGPU renderer and a single reusable readback target.
#[cfg(target_os = "linux")]
mod stage {
    use std::time::Duration;

    use super::*;

    const MAX_PIXELS: f32 = 16_777_216.0; // At most 64 MiB of RGBA per preview.
    const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

    pub struct StageReadback {
        _instance: wgpu::Instance,
        device: wgpu::Device,
        queue: wgpu::Queue,
        renderer: GpuRenderer,
        target: Option<([u32; 2], ReadbackTarget)>,
    }

    pub struct StagePixels {
        pub size: [u32; 2],
        pub rgba: Vec<u8>,
    }

    impl StageReadback {
        /// Called on the native host's render thread, not on GTK's main loop.
        pub fn new() -> Result<Self> {
            let instance = wgpu::Instance::default();
            let adapter =
                pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                    power_preference: wgpu::PowerPreference::HighPerformance,
                    compatible_surface: None,
                    force_fallback_adapter: false,
                    apply_limit_buckets: false,
                }))
                .map_err(|_| RendererError::NoAdapter)?;
            let (device, queue) =
                pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
                    label: Some("pam-editor GTK stage device"),
                    required_features: wgpu::Features::empty(),
                    required_limits:
                        wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits()),
                    experimental_features: wgpu::ExperimentalFeatures::disabled(),
                    memory_hints: wgpu::MemoryHints::MemoryUsage,
                    default_queue: Default::default(),
                    trace: wgpu::Trace::Off,
                }))?;
            let renderer = GpuRenderer::new(&device, &queue, FORMAT);
            Ok(Self {
                _instance: instance,
                device,
                queue,
                renderer,
                target: None,
            })
        }

        pub fn frame(
            &mut self,
            scene: &StageScene,
            points: [f32; 2],
            scale: f32,
        ) -> Result<StagePixels> {
            let (size, scale) =
                preview_size(points, scale, self.device.limits().max_texture_dimension_2d)?;
            let [width, height] = size;
            let unpadded = 4 * width;
            let padded = unpadded.next_multiple_of(COPY_BYTES_PER_ROW_ALIGNMENT);
            if self.target.as_ref().is_none_or(|(old, _)| *old != size) {
                self.target = Some((
                    size,
                    ReadbackTarget::new(&self.device, width, height, padded, 0),
                ));
            }
            let (_, target) = self.target.as_ref().expect("stage readback target");
            self.renderer.render_stage(
                RenderTarget {
                    view: &target.view,
                    x: 0,
                    y: 0,
                    width,
                    height,
                    scale_factor: scale,
                    clear: wgpu::Color::TRANSPARENT,
                    corner_radii: [0.0; 4],
                },
                scene,
            )?;
            let mut pending =
                begin_readback(&self.device, &self.queue, target, width, height, padded, 0);
            self.device
                .poll(wgpu::PollType::Wait {
                    submission_index: None,
                    timeout: Some(Duration::from_secs(5)),
                })
                .map_err(|error| RendererError::BufferAccess(error.to_string()))?;
            pending
                .receiver
                .try_recv()
                .map_err(|_| RendererError::CallbackDropped)?
                .ok_or(RendererError::CallbackDropped)??;
            let rgba = collect_rgba(target, unpadded, padded, height)?;
            Ok(StagePixels { size, rgba })
        }
    }

    fn preview_size(points: [f32; 2], scale: f32, device_max: u32) -> Result<([u32; 2], f32)> {
        let [w, h] = points;
        if ![w, h, scale]
            .iter()
            .all(|value| value.is_finite() && *value > 0.0)
        {
            return Err(RendererError::NativeSurface(
                "invalid GTK stage dimensions".into(),
            ));
        }
        let scale = scale
            .min(device_max as f32 / w.max(h))
            .min((MAX_PIXELS / w / h).sqrt());
        let size = points.map(|value| (value * scale).floor().clamp(1.0, device_max as f32) as u32);
        Ok((size, scale))
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn preview_caps_pixel_memory_and_keeps_camera_scale() {
            assert_eq!(
                preview_size([960.0, 540.0], 2.0, 8192).unwrap(),
                ([1920, 1080], 2.0)
            );
            let ([w, h], scale) = preview_size([10_000.0, 5_000.0], 3.0, 8192).unwrap();
            assert!((w as u64 * h as u64) <= MAX_PIXELS as u64);
            assert!((w as f32 - 10_000.0 * scale).abs() < 1.0);
            assert!((h as f32 - 5_000.0 * scale).abs() < 1.0);
            assert!(preview_size([1.0, f32::NAN], 1.0, 8192).is_err());
        }

        #[test]
        fn stage_readback_preserves_rows_and_dark_light_background() {
            let mut stage = match StageReadback::new() {
                Ok(stage) => stage,
                Err(RendererError::NoAdapter) if std::env::var_os("PAM_REQUIRE_WGPU").is_none() => {
                    return;
                }
                Err(error) => panic!("{error}"),
            };
            let scene = StageScene::default();
            let dark = stage.frame(&scene, [71.0, 43.0], 1.0).unwrap();
            assert_eq!(dark.size, [71, 43], "exercise non-aligned row stride");
            assert_eq!(dark.rgba.len(), 71 * 43 * 4);
            let (pixels, _) = dark.rgba.as_chunks::<4>();
            assert!(pixels.iter().all(|pixel| pixel[3] == 255));
            let light = stage
                .frame(
                    &StageScene {
                        dark_background: false,
                        ..scene
                    },
                    [71.0, 43.0],
                    1.0,
                )
                .unwrap();
            assert!(light.rgba[0] > dark.rgba[0]);
            assert_eq!(
                stage
                    .frame(&StageScene::default(), [32.0, 12.0], 2.0)
                    .unwrap()
                    .size,
                [64, 24]
            );
        }
    }
}

#[cfg(target_os = "linux")]
pub use stage::{StagePixels, StageReadback};

fn ensure_not_cancelled(cancelled: Option<&AtomicBool>) -> Result<()> {
    if cancelled.is_some_and(|cancelled| cancelled.load(Ordering::Relaxed)) {
        Err(RendererError::Cancelled)
    } else {
        Ok(())
    }
}
