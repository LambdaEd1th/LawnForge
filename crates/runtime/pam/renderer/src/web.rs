use futures_util::future::{Either, select};

use crate::color::srgb_view_format;
use crate::{GpuRenderer, RenderTarget, RendererError, StageScene};

pub struct WebStageRenderer {
    _instance: wgpu::Instance,
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    renderer: GpuRenderer,
    config: wgpu::SurfaceConfiguration,
    render_format: wgpu::TextureFormat,
    canvas: web_sys::HtmlCanvasElement,
    stage: StageScene,
}

impl WebStageRenderer {
    pub async fn new(
        canvas: web_sys::HtmlCanvasElement,
        [width, height]: [u32; 2],
        allow_webgpu: bool,
    ) -> crate::Result<Self> {
        console_error_panic_hook::set_once();
        let width = width.max(1);
        let height = height.max(1);
        canvas.set_width(width);
        canvas.set_height(height);
        let mut instance_descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
        if !allow_webgpu {
            instance_descriptor
                .backends
                .remove(wgpu::Backends::BROWSER_WEBGPU);
        } else if instance_descriptor
            .backends
            .contains(wgpu::Backends::BROWSER_WEBGPU)
        {
            let detection = wgpu::util::is_browser_webgpu_supported();
            let timeout = gloo_timers::future::TimeoutFuture::new(2_000);
            futures_util::pin_mut!(detection);
            futures_util::pin_mut!(timeout);
            let supported = matches!(select(detection, timeout).await, Either::Left((true, _)));
            if !supported {
                instance_descriptor
                    .backends
                    .remove(wgpu::Backends::BROWSER_WEBGPU);
            }
        }
        let instance = wgpu::Instance::new(instance_descriptor);
        let surface = instance
            .create_surface(wgpu::SurfaceTarget::Canvas(canvas.clone()))
            .map_err(|error| RendererError::WebCanvas(format!("{error:?}")))?;
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: Some(&surface),
                force_fallback_adapter: false,
                apply_limit_buckets: false,
            })
            .await
            .map_err(|_| RendererError::NoAdapter)?;
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("pam-editor web device"),
                required_features: wgpu::Features::empty(),
                required_limits: wgpu::Limits::downlevel_webgl2_defaults()
                    .using_resolution(adapter.limits()),
                experimental_features: wgpu::ExperimentalFeatures::disabled(),
                memory_hints: wgpu::MemoryHints::MemoryUsage,
                default_queue: Default::default(),
                trace: wgpu::Trace::Off,
            })
            .await?;
        let capabilities = surface.get_capabilities(&adapter);
        let surface_format = capabilities
            .formats
            .iter()
            .copied()
            .find(wgpu::TextureFormat::has_srgb_suffix)
            .or_else(|| capabilities.formats.first().copied())
            .ok_or(RendererError::NoAdapter)?;
        let render_format = srgb_view_format(surface_format).ok_or_else(|| {
            RendererError::WebCanvas(format!(
                "surface format {surface_format:?} has no sRGB render view"
            ))
        })?;
        let view_formats = (render_format != surface_format)
            .then_some(render_format)
            .into_iter()
            .collect();
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format: surface_format,
            color_space: wgpu::SurfaceColorSpace::Srgb,
            width,
            height,
            present_mode: wgpu::PresentMode::Fifo,
            desired_maximum_frame_latency: 2,
            alpha_mode: capabilities
                .alpha_modes
                .iter()
                .copied()
                .find(|mode| *mode == wgpu::CompositeAlphaMode::PreMultiplied)
                .or_else(|| capabilities.alpha_modes.first().copied())
                .unwrap_or(wgpu::CompositeAlphaMode::Auto),
            view_formats,
        };
        surface.configure(&device, &config);
        let renderer = GpuRenderer::new(&device, &queue, render_format);
        Ok(Self {
            _instance: instance,
            surface,
            device,
            queue,
            renderer,
            config,
            render_format,
            canvas,
            stage: StageScene::default(),
        })
    }

    fn resize(&mut self, width: u32, height: u32) {
        let width = width.max(1);
        let height = height.max(1);
        if self.config.width == width && self.config.height == height {
            return;
        }
        // Assigning even the same HTML canvas size clears its drawing buffer.
        // Window resize and ResizeObserver can report the same dimensions twice.
        self.canvas.set_width(width);
        self.canvas.set_height(height);
        self.config.width = width;
        self.config.height = height;
        self.surface.configure(&self.device, &self.config);
    }

    /// Keep the context for reuse while releasing the hidden document and textures.
    pub fn park(&mut self) {
        self.stage.replace(StageScene::default());
        self.renderer.ensure_document_textures(&self.stage);
        self.resize(1, 1);
    }

    pub fn frame(
        &mut self,
        scene: StageScene,
        [width, height]: [u32; 2],
        scale_factor: f32,
    ) -> crate::Result<()> {
        self.resize(width, height);
        self.stage.replace(scene);
        let frame = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame)
            | wgpu::CurrentSurfaceTexture::Suboptimal(frame) => frame,
            wgpu::CurrentSurfaceTexture::Lost | wgpu::CurrentSurfaceTexture::Outdated => {
                self.surface.configure(&self.device, &self.config);
                return Ok(());
            }
            wgpu::CurrentSurfaceTexture::Timeout
            | wgpu::CurrentSurfaceTexture::Occluded
            | wgpu::CurrentSurfaceTexture::Validation => return Ok(()),
        };
        let view = frame.texture.create_view(&wgpu::TextureViewDescriptor {
            format: Some(self.render_format),
            ..Default::default()
        });
        self.renderer.render_stage(
            RenderTarget {
                view: &view,
                x: 0,
                y: 0,
                width: self.config.width,
                height: self.config.height,
                scale_factor: scale_factor.max(1.0),
                clear: wgpu::Color::TRANSPARENT,
                corner_radii: [0.0; 4],
            },
            &self.stage,
        )?;
        self.queue.present(frame);
        Ok(())
    }
}
