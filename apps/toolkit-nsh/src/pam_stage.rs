//! WGPU presentation for the NSH PAM workspace. Frame changes update the
//! scene; on Web, the GPU canvas also survives changes to the NSH view.
use nsh_core::prelude::*;
use pam_editor_renderer::StageScene;

#[derive(Clone, PartialEq, Eq)]
pub(crate) enum Status {
    Starting,
    Ready,
    Failed(String),
}

#[derive(Clone, Copy)]
pub(crate) struct Presentation {
    #[cfg(target_arch = "wasm32")]
    canvas: platform::CanvasCache,
}

impl Presentation {
    pub(crate) fn new() -> Self {
        Self {
            #[cfg(target_arch = "wasm32")]
            canvas: stored(None),
        }
    }

    pub(crate) fn surface(
        self,
        scene: impl Fn([f32; 2]) -> StageScene + 'static,
        size: Signal<[f32; 2]>,
        status: Signal<Status>,
    ) -> impl IntoElement {
        status.set(Status::Starting);
        #[cfg(target_arch = "wasm32")]
        let surface = platform::surface(scene, size, status, self.canvas);
        #[cfg(not(target_arch = "wasm32"))]
        let surface = platform::surface(scene, size, status);
        surface
    }

    #[cfg(target_arch = "wasm32")]
    pub(crate) fn park(self) {
        platform::park(self.canvas);
    }
}

#[cfg(target_arch = "wasm32")]
mod platform {
    use pam_editor_renderer::RendererHandle;
    use wasm_bindgen::JsCast;
    use web_sys::{HtmlCanvasElement, HtmlElement};

    use super::*;
    use crate::browser_files::js_error;

    pub(super) type CanvasCache = Stored<Option<CanvasSurface>>;

    pub(super) struct CanvasSurface {
        renderer: RendererHandle,
        canvas: HtmlCanvasElement,
    }

    impl Drop for CanvasSurface {
        fn drop(&mut self) {
            self.renderer.destroy();
            self.canvas.remove();
        }
    }

    impl CanvasSurface {
        fn new(host: &HtmlElement) -> Result<Self, String> {
            let canvas = host
                .owner_document()
                .ok_or("PAM stage is not mounted")?
                .create_element("canvas")
                .map_err(js_error)?
                .dyn_into::<HtmlCanvasElement>()
                .map_err(|_| "Cannot create the PAM canvas")?;
            canvas
                .set_attribute(
                    "style",
                    "position:absolute;inset:0;width:100%;height:100%;pointer-events:none;",
                )
                .map_err(js_error)?;
            canvas
                .set_attribute("data-renderer", "pam-wgpu")
                .map_err(js_error)?;
            host.append_child(&canvas).map_err(js_error)?;
            Ok(Self {
                renderer: RendererHandle::new(),
                canvas,
            })
        }
    }

    fn metrics(host: &HtmlElement) -> ([f32; 2], [u32; 2], f32) {
        let scale = web_sys::window().map_or(1.0, |window| window.device_pixel_ratio()) as f32;
        let logical = [host.client_width() as f32, host.client_height() as f32];
        let physical = logical.map(|size| (size * scale).round().max(1.0) as u32);
        (logical, physical, scale)
    }

    pub(super) fn surface(
        scene: impl Fn([f32; 2]) -> StageScene + 'static,
        size: Signal<[f32; 2]>,
        status: Signal<Status>,
        runtime: CanvasCache,
    ) -> View {
        let host = stored(None::<HtmlElement>);
        let attached = signal(false);
        drop(spawn(async move {
            match attach(runtime).await {
                Ok(mounted) => {
                    host.replace(Some(mounted));
                    attached.set(true);
                }
                Err(error) => status.set(Status::Failed(error)),
            }
        }));
        effect(move || {
            let _ = size.get();
            if !attached.get() {
                return;
            }
            let Some(host) = host.get() else { return };
            runtime.with(|runtime| {
                if let Some(surface) = runtime {
                    let (logical, [width, height], scale) = metrics(&host);
                    if logical[0] <= 0.0 || logical[1] <= 0.0 {
                        return;
                    }
                    surface.renderer.resize(width, height, scale);
                    let result = surface
                        .renderer
                        .sync_scene(scene(logical))
                        .and_then(|()| surface.renderer.frame());
                    status.set(match result {
                        Ok(()) => Status::Ready,
                        Err(error) => Status::Failed(js_error(error)),
                    });
                }
            });
        });
        view()
            .absolute()
            .inset_0()
            .pointer_events(PointerEvents::None)
            .test_id("pam-gpu-surface")
    }

    async fn attach(runtime: CanvasCache) -> Result<HtmlElement, String> {
        let document = web_sys::window()
            .and_then(|window| window.document())
            .ok_or("Cannot access the browser document")?;
        for _ in 0..30 {
            let _ = next_frame().await;
            if let Some(host) = document
                .query_selector("[data-testid='pam-gpu-surface']")
                .map_err(js_error)?
                .and_then(|element| element.dyn_into::<HtmlElement>().ok())
                .filter(|host| host.client_width() > 0 && host.client_height() > 0)
            {
                // Theme, language and responsive layout rebuild the NSH host.
                // Move the live canvas rather than requesting another browser GPU
                // context; this also keeps the stage textures across those changes.
                if let Some(canvas) = runtime.with(|slot| slot.as_ref().map(|s| s.canvas.clone())) {
                    host.append_child(&canvas).map_err(js_error)?;
                    return Ok(host);
                }
                let surface = CanvasSurface::new(&host)?;
                let (_, [width, height], scale) = metrics(&host);
                if surface
                    .renderer
                    .start(surface.canvas.clone(), width, height, scale)
                    .await
                    .is_ok()
                {
                    runtime.replace(Some(surface));
                    return Ok(host);
                }
                // Once a browser canvas has acquired a context, it cannot
                // switch context types. Retry WebGL on a fresh canvas.
                drop(surface);
                let fallback = CanvasSurface::new(&host)?;
                fallback
                    .renderer
                    .start_webgl(fallback.canvas.clone(), width, height, scale)
                    .await
                    .map_err(js_error)?;
                runtime.replace(Some(fallback));
                return Ok(host);
            }
        }
        Err("Cannot find the mounted PAM canvas".into())
    }

    pub(super) fn park(runtime: CanvasCache) {
        runtime.with(|slot| {
            if let Some(surface) = slot {
                surface.canvas.remove();
                surface.renderer.park();
            }
        });
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) use platform::register;

#[cfg(target_os = "windows")]
#[path = "pam_stage_windows.rs"]
mod platform;

#[cfg(target_os = "linux")]
#[path = "pam_stage_linux.rs"]
mod platform;

// NSH's desktop component props are JSON, whereas PAM documents and decoded
// textures stay in Rust. Send only a handle, a version and the layout size.
#[cfg(not(target_arch = "wasm32"))]
mod desktop {
    use std::{
        cell::Cell,
        collections::HashMap,
        sync::{
            LazyLock, Mutex,
            atomic::{AtomicU64, Ordering},
        },
    };

    use pam_editor_renderer::SharedStage;
    use serde_json::{Value, json};

    use super::*;

    pub(super) const COMPONENT: &str = "pvz-toolkit/pam-stage";
    static STAGES: LazyLock<Mutex<HashMap<u64, SharedStage>>> = LazyLock::new(Mutex::default);
    static NEXT_STAGE: AtomicU64 = AtomicU64::new(1);

    pub(super) struct Paint {
        #[cfg(target_os = "windows")]
        pub revision: u64,
        pub points: [f32; 2],
        pub stage: SharedStage,
    }

    impl Paint {
        pub(super) fn read(name: &str, value: Option<&Value>) -> Option<Self> {
            if name != "paint" {
                return None;
            }
            let value = value?.as_array()?;
            let id = value.first()?.as_u64()?;
            #[cfg(target_os = "windows")]
            let revision = value.get(1)?.as_u64()?;
            let points = [
                value.get(2)?.as_f64()? as f32,
                value.get(3)?.as_f64()? as f32,
            ];
            if !points.iter().all(|point| point.is_finite() && *point > 0.0) {
                return None;
            }
            let stage = STAGES.lock().expect("PAM stage registry").get(&id)?.clone();
            Some(Self {
                #[cfg(target_os = "windows")]
                revision,
                points,
                stage,
            })
        }
    }

    pub(super) fn surface(
        scene: impl Fn([f32; 2]) -> StageScene + 'static,
        size: Signal<[f32; 2]>,
        status: Signal<Status>,
    ) -> NativeView {
        let id = NEXT_STAGE.fetch_add(1, Ordering::Relaxed);
        let stage = SharedStage::default();
        STAGES
            .lock()
            .expect("PAM stage registry")
            .insert(id, stage.clone());
        cleanup(move || {
            STAGES.lock().expect("PAM stage registry").remove(&id);
        });
        let revision = Cell::new(0_u64);
        native(COMPONENT)
            .absolute()
            .inset_0()
            .pointer_events(PointerEvents::None)
            .prop("paint", move || {
                let points = size.get();
                stage.update(|stage| stage.replace(scene(points)));
                revision.set(revision.get().wrapping_add(1));
                json!([id, revision.get(), points[0], points[1]])
            })
            .on_native_event(move |event: &NativeEvent| match event.name.as_ref() {
                "ready" => status.set(Status::Ready),
                "error" => status.set(Status::Failed(
                    event
                        .data
                        .as_str()
                        .unwrap_or("WGPU stage failed")
                        .to_owned(),
                )),
                _ => {}
            })
    }
}

#[cfg(target_os = "macos")]
mod platform {
    use std::ptr::NonNull;
    use std::rc::Rc;

    use nsh_platform_macos::{ComponentContext, Components, NativeComponent};
    use objc2::{MainThreadMarker, rc::Retained};
    use objc2_app_kit::NSView;
    use pam_editor_renderer::{NativeStageRenderer, NativeViewport, SharedStage};
    use serde_json::Value;
    use wgpu::rwh::{AppKitDisplayHandle, AppKitWindowHandle};

    pub(super) use super::desktop::surface;
    use super::desktop::{COMPONENT, Paint};

    pub(crate) fn register(components: &Components) {
        components.register(
            COMPONENT,
            Rc::new(|ctx| {
                let main =
                    MainThreadMarker::new().expect("NSH mounts AppKit controls on the main thread");
                Box::new(Host {
                    renderer: None,
                    view: NSView::new(main),
                    ctx,
                    ready: false,
                    inactive: false,
                })
            }),
        );
    }

    struct Host {
        // Must drop the surface before it can lose this retained NSView.
        renderer: Option<(NativeStageRenderer, SharedStage)>,
        view: Retained<NSView>,
        ctx: ComponentContext,
        ready: bool,
        inactive: bool,
    }

    impl NativeComponent for Host {
        fn view(&self) -> Retained<NSView> {
            self.view.clone()
        }

        fn set_prop(&mut self, name: &str, value: Option<&Value>) {
            if self.inactive {
                return;
            }
            let Some(paint) = Paint::read(name, value) else {
                return;
            };
            match self.paint(paint) {
                Ok(true) if !self.ready => {
                    self.ready = true;
                    self.ctx.emit("ready", Value::Null);
                }
                Err(error) => {
                    self.inactive = true;
                    self.ctx.emit("error", Value::String(error));
                }
                _ => {}
            }
        }
    }

    impl Host {
        fn paint(&mut self, paint: Paint) -> Result<bool, String> {
            let [width, height] = paint.points;
            let Some(window) = self.view.window() else {
                return Ok(false);
            };
            let scale = window.backingScaleFactor() as f32;
            let physical = [width, height].map(|value| (value * scale).round().max(1.0) as u32);
            if self.renderer.is_none() {
                let stage = paint.stage;
                let handle = AppKitWindowHandle::new(NonNull::from(&*self.view).cast());
                // SAFETY: all calls are made by NSH on the main thread, and
                // the retained NSView outlives the surface (field drop order).
                let renderer = unsafe {
                    NativeStageRenderer::new_from_raw_target(
                        wgpu::SurfaceTargetUnsafe::RawHandle {
                            raw_display_handle: Some(AppKitDisplayHandle::new().into()),
                            raw_window_handle: handle.into(),
                        },
                        physical[0],
                        physical[1],
                        stage.clone(),
                    )
                }
                .map_err(|error| error.to_string())?;
                self.renderer = Some((renderer, stage));
            }
            if let Some((renderer, stage)) = &mut self.renderer {
                renderer.set_viewport(NativeViewport {
                    width,
                    height,
                    window_width: width,
                    window_height: height,
                    ..NativeViewport::default()
                });
                renderer.resize_surface(physical[0], physical[1]);
                renderer.set_dark_background(stage.snapshot().dark_background);
                renderer.frame().map_err(|error| error.to_string())?;
            }
            Ok(true)
        }
    }
}
