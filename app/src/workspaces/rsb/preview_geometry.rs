//! Pan, zoom and fit geometry shared by RSB image preview surfaces.

const MIN_ZOOM: f32 = 0.05;
pub(super) const MAX_ZOOM: f32 = 16.0;
const INSET: f32 = 48.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Viewport {
    pub size: [f32; 2],
    image: [f32; 2],
    pub pan: [f32; 2],
    manual_zoom: Option<f32>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct ImageFrame {
    pub origin: [f32; 2],
    pub size: [f32; 2],
}

impl Viewport {
    pub fn new(image: [f32; 2]) -> Self {
        Self {
            size: [0.0; 2],
            image,
            pan: [0.0; 2],
            manual_zoom: None,
        }
    }

    fn available(self) -> [f32; 2] {
        self.size.map(|value| (value - INSET).max(1.0))
    }

    fn fit_zoom(self) -> f32 {
        if self.size.iter().any(|&value| value <= 1.0) {
            return 1.0;
        }
        let [width, height] = self.available();
        (width / self.image[0].max(1.0))
            .min(height / self.image[1].max(1.0))
            .min(MAX_ZOOM)
    }

    pub fn min_zoom(self) -> f32 {
        // A large atlas may need less than 5% to fit on a small screen.
        MIN_ZOOM.min(self.fit_zoom())
    }

    pub fn zoom(self) -> f32 {
        self.manual_zoom.unwrap_or_else(|| self.fit_zoom())
    }

    pub fn frame(self) -> ImageFrame {
        let size = self.image.map(|axis| axis * self.zoom());
        ImageFrame {
            origin: std::array::from_fn(|axis| {
                (self.size[axis] - size[axis]) / 2.0 + self.pan[axis]
            }),
            size,
        }
    }

    fn pan_limits(self) -> [f32; 2] {
        let available = self.available();
        let zoom = self.zoom();
        std::array::from_fn(|axis| ((self.image[axis] * zoom - available[axis]) / 2.0).max(0.0))
    }

    pub fn can_pan(self) -> bool {
        self.pan_limits().into_iter().any(|limit| limit > 0.01)
    }

    pub fn set_pan(&mut self, pan: [f32; 2]) {
        let limits = self.pan_limits();
        self.pan = std::array::from_fn(|axis| pan[axis].clamp(-limits[axis], limits[axis]));
    }

    pub fn resize(&mut self, size: [f32; 2]) {
        self.size = size;
        self.set_pan(self.pan);
    }

    pub fn set_image(&mut self, size: [f32; 2]) {
        self.image = size;
        self.set_pan(self.pan);
    }

    pub fn is_fit(self) -> bool {
        self.manual_zoom.is_none()
    }

    pub fn is_actual(self) -> bool {
        self.manual_zoom
            .is_some_and(|zoom| (zoom - 1.0).abs() < 0.0001)
    }

    pub fn fit(&mut self) {
        self.manual_zoom = None;
        self.pan = [0.0; 2];
    }

    pub fn actual(&mut self) {
        self.manual_zoom = Some(1.0);
        self.pan = [0.0; 2];
    }

    pub fn toggle_size(&mut self) {
        if self.is_fit() {
            self.actual();
        } else {
            self.fit();
        }
    }

    pub fn zoom_by(&mut self, multiplier: f32, anchor: Option<[f32; 2]>) {
        if !multiplier.is_finite() || multiplier <= 0.0 {
            return;
        }
        let old = self.zoom();
        let new = (old * multiplier).clamp(self.min_zoom().min(old), MAX_ZOOM);
        if old == new {
            return;
        }
        let center = self.size.map(|axis| axis / 2.0);
        let anchor = anchor.unwrap_or(center);
        self.manual_zoom = Some(new);
        self.set_pan(std::array::from_fn(|axis| {
            let relative = anchor[axis] - center[axis];
            relative - (relative - self.pan[axis]) * (new / old)
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fit_and_actual_size_use_decoded_pixels_and_leave_the_canvas_in_place() {
        let mut viewport = Viewport::new([1024.0, 400.0]);
        viewport.resize([960.0, 580.0]);
        assert_eq!(viewport.frame().size[0], 912.0);
        assert_eq!(viewport.frame().origin[0], 24.0);
        assert!(viewport.is_fit());
        viewport.toggle_size();
        assert!(viewport.is_actual());
        assert_eq!(viewport.frame().size, [1024.0, 400.0]);
        viewport.toggle_size();
        assert!(viewport.is_fit());
        viewport.set_image([512.0, 200.0]);
        assert_eq!(viewport.frame().size[0], 912.0);
    }

    #[test]
    fn a_large_atlas_fits_on_a_phone_and_zooms_without_jumping() {
        let mut viewport = Viewport::new([8192.0, 4096.0]);
        viewport.resize([320.0, 460.0]);
        assert_eq!(viewport.frame().size, [272.0, 136.0]);
        assert!(!viewport.can_pan());
        viewport.zoom_by(0.8, None);
        assert!(viewport.is_fit());
        viewport.zoom_by(1.25, None);
        assert_eq!(viewport.frame().size, [340.0, 170.0]);
        viewport.zoom_by(0.01, None);
        assert_eq!(viewport.frame().size, [272.0, 136.0]);
    }

    #[test]
    fn wheel_anchor_stays_over_the_same_texel_and_pan_is_bounded_on_resize() {
        let mut viewport = Viewport::new([1200.0, 800.0]);
        viewport.resize([600.0, 400.0]);
        viewport.actual();
        let anchor = [100.0, 220.0];
        let texel = |view: Viewport, axis| (anchor[axis] - view.frame().origin[axis]) / view.zoom();
        let before = [texel(viewport, 0), texel(viewport, 1)];
        viewport.zoom_by(1.25, Some(anchor));
        assert_eq!([texel(viewport, 0), texel(viewport, 1)], before);
        viewport.set_pan([99_999.0, -99_999.0]);
        assert_eq!(viewport.pan, [474.0, -324.0]);
        viewport.resize([2000.0, 2000.0]);
        assert_eq!(viewport.pan, [0.0; 2]);
        assert!(!viewport.can_pan());
        viewport.zoom_by(100.0, None);
        assert_eq!(viewport.zoom(), MAX_ZOOM);
        viewport.zoom_by(0.001, None);
        assert_eq!(viewport.zoom(), MIN_ZOOM);
    }
}
