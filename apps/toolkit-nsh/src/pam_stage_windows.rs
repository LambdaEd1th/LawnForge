//! A WGPU swap chain in NSH's composition tree, rather than a child HWND
//! that would always cover the editor and its overlays.
use std::rc::Rc;

use nsh_platform_windows::{
    ComponentContext, Components, NativeComponent, Placement,
    windows::{
        Win32::Graphics::DirectComposition::{
            IDCompositionDesktopDevice, IDCompositionRectangleClip, IDCompositionVisual,
            IDCompositionVisual2, IDCompositionVisual3,
        },
        core::{Interface, Result as WinResult},
    },
};
use pam_editor_renderer::{NativeStageRenderer, NativeViewport};
use serde_json::Value;

pub(super) use super::desktop::surface;
use super::desktop::{COMPONENT, Paint};

pub(crate) fn register(components: &Components) {
    components.register(
        COMPONENT,
        Rc::new(|ctx| {
            Box::new(Host {
                renderer: None,
                visuals: None,
                requested: None,
                presented: None,
                ctx,
                failed: false,
            })
        }),
    );
}

struct Host {
    // Drop the renderer before the COM visual that owns the swap chain.
    renderer: Option<NativeStageRenderer>,
    visuals: Option<Visuals>,
    requested: Option<Paint>,
    presented: Option<(u64, [u32; 2])>,
    ctx: ComponentContext,
    failed: bool,
}

impl NativeComponent for Host {
    fn composed(&self) -> bool {
        true
    }

    fn visual(&mut self, device: &IDCompositionDesktopDevice) -> Option<IDCompositionVisual2> {
        match Visuals::new(device) {
            Ok(visuals) => {
                let visual = visuals.outer.clone();
                self.visuals = Some(visuals);
                Some(visual)
            }
            Err(error) => {
                self.fail(error.to_string());
                None
            }
        }
    }

    fn placed(&mut self, at: Option<Placement>) {
        if self.failed {
            return;
        }
        let Some(at) = at.filter(|p| p.size.0 > 0 && p.size.1 > 0) else {
            return;
        };
        if let Err(error) = self.render(at) {
            self.fail(error);
        }
    }

    fn set_prop(&mut self, name: &str, value: Option<&Value>) {
        if !self.failed
            && let Some(paint) = Paint::read(name, value)
        {
            self.requested = Some(paint);
            self.ctx.redraw();
        }
    }
}

impl Host {
    fn render(&mut self, at: Placement) -> Result<(), String> {
        let Some(visuals) = &mut self.visuals else {
            return Ok(());
        };
        visuals.place(at).map_err(|error| error.to_string())?;
        let Some(paint) = &self.requested else {
            return Ok(());
        };
        let size = [at.size.0 as u32, at.size.1 as u32];
        let frame = (paint.revision, size);
        if self.presented == Some(frame) {
            return Ok(());
        }
        if self.renderer.is_none() {
            let visual: IDCompositionVisual =
                visuals.inner.cast().map_err(|error| error.to_string())?;
            // SAFETY: the interface is a live IDCompositionVisual on NSH's UI
            // thread. WGPU retains it, and the host keeps the tree alive.
            let renderer = unsafe {
                NativeStageRenderer::new_from_raw_target(
                    wgpu::SurfaceTargetUnsafe::CompositionVisual(visual.as_raw()),
                    size[0],
                    size[1],
                    paint.stage.clone(),
                )
            }
            .map_err(|error| error.to_string())?;
            self.renderer = Some(renderer);
        }
        let renderer = self.renderer.as_mut().expect("initialized PAM renderer");
        let [width, height] = paint.points;
        renderer.set_viewport(NativeViewport {
            width,
            height,
            window_width: width,
            window_height: height,
            ..NativeViewport::default()
        });
        renderer.resize_surface(size[0], size[1]);
        renderer.set_dark_background(paint.stage.snapshot().dark_background);
        renderer.frame().map_err(|error| error.to_string())?;
        if self.presented.replace(frame).is_none() {
            self.ctx.emit("ready", Value::Null);
        }
        Ok(())
    }

    fn fail(&mut self, error: String) {
        self.failed = true;
        self.ctx.emit("error", Value::String(error));
    }
}

struct Visuals {
    // Clips and fades in window coordinates, independently of the inner
    // visual's transform and viewport-sized clip.
    outer: IDCompositionVisual2,
    inner: IDCompositionVisual2,
    corners: IDCompositionRectangleClip,
    placement: Option<Placement>,
}

impl Visuals {
    fn new(device: &IDCompositionDesktopDevice) -> WinResult<Self> {
        // SAFETY: NSH calls this on the COM device's UI thread. The plain
        // COM calls take/return owned interface references.
        unsafe {
            let outer = device.CreateVisual()?;
            let inner = device.CreateVisual()?;
            let corners = device.CreateRectangleClip()?;
            inner.SetClip(&corners)?;
            outer.AddVisual(&inner, true, None)?;
            Ok(Self {
                outer,
                inner,
                corners,
                placement: None,
            })
        }
    }

    fn place(&mut self, at: Placement) -> WinResult<()> {
        if self.placement == Some(at) {
            return Ok(());
        }
        // SAFETY: the frame's coordinates are the NSH device's pixels and
        // all interfaces still belong to this live composition tree.
        unsafe {
            self.outer.SetClip2(&at.clip)?;
            if let Ok(visual) = self.outer.cast::<IDCompositionVisual3>() {
                visual.SetOpacity2(at.alpha.clamp(0.0, 1.0))?;
            }
            self.inner.SetTransform2(&at.matrix)?;
            let c = &self.corners;
            c.SetLeft2(0.0)?;
            c.SetTop2(0.0)?;
            c.SetRight2(at.size.0 as f32)?;
            c.SetBottom2(at.size.1 as f32)?;
            let [tl, tr, br, bl] = at.radii;
            c.SetTopLeftRadiusX2(tl)?;
            c.SetTopLeftRadiusY2(tl)?;
            c.SetTopRightRadiusX2(tr)?;
            c.SetTopRightRadiusY2(tr)?;
            c.SetBottomRightRadiusX2(br)?;
            c.SetBottomRightRadiusY2(br)?;
            c.SetBottomLeftRadiusX2(bl)?;
            c.SetBottomLeftRadiusY2(bl)?;
        }
        self.placement = Some(at);
        Ok(())
    }
}
