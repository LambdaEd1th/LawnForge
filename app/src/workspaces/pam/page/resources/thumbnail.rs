use nsh_core::{element::ImageSrc, prelude::*};
use pam_editor_core::ImageAsset;

use crate::ui::{Palette, icon};

// At 36pt these only need a small view-sized buffer. Do not make NSH upload
// a full texture to show a resource list row, or encode a new PNG for it.
const MAX_SIDE: u32 = 64;

pub(in crate::workspaces::pam::page) fn thumbnail(
    palette: Palette,
    asset: Option<ImageAsset>,
    fallback: &'static str,
    test_id: impl Into<SharedString>,
) -> View {
    let test_id = test_id.into();
    let image_source = asset.as_ref().and_then(source);
    view()
        .w(px(36.0))
        .h(px(36.0))
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .rounded(px(12.0))
        .border_1()
        .border_color(rgb(palette.border))
        .bg(rgb(palette.control))
        .overflow_hidden()
        .child(match image_source {
            Some(src) => image(src)
                .test_id(test_id.as_str())
                .w_full()
                .h_full()
                .object_fit(ResizeMode::Contain)
                .pointer_events(PointerEvents::None)
                .into_element(),
            None => icon(fallback, palette.faint, 15.0).into_element(),
        })
}

fn source(asset: &ImageAsset) -> Option<ImageSrc> {
    let width = asset.width;
    let height = asset.height;
    if width == 0 || height == 0 {
        return None;
    }
    let expected = usize::try_from(width)
        .ok()?
        .checked_mul(usize::try_from(height).ok()?)?
        .checked_mul(4)?;
    if asset.rgba.len() != expected {
        return None;
    }
    let longest = width.max(height);
    if longest <= MAX_SIDE {
        return Some(ImageSrc::rgba(width, height, asset.rgba.clone()));
    }

    let fit = |side: u32| {
        ((u64::from(side) * u64::from(MAX_SIDE) + u64::from(longest / 2)) / u64::from(longest))
            .max(1) as u32
    };
    let dst_width = fit(width);
    let dst_height = fit(height);
    let pixels = resize(asset, dst_width, dst_height);
    Some(ImageSrc::rgba(dst_width, dst_height, pixels))
}

fn resize(asset: &ImageAsset, width: u32, height: u32) -> Vec<u8> {
    let mut pixels = Vec::with_capacity(width as usize * height as usize * 4);
    let axis = |at: u32, source: u32, dest: u32| {
        let sample = ((f64::from(at) + 0.5) * f64::from(source) / f64::from(dest) - 0.5)
            .clamp(0.0, f64::from(source - 1));
        let start = sample.floor() as u32;
        let t = sample - f64::from(start);
        [(start, 1.0 - t), ((start + 1).min(source - 1), t)]
    };
    for y in 0..height {
        for x in 0..width {
            let mut rgb = [0.0; 3];
            let mut alpha = 0.0;
            // Interpolate in premultiplied space so transparent RGB doesn't
            // give the thumbnail a colored fringe. Return straight RGBA.
            for (sy, ty) in axis(y, asset.height, height) {
                for (sx, tx) in axis(x, asset.width, width) {
                    let index = (sy as usize * asset.width as usize + sx as usize) * 4;
                    let weighted_alpha = f64::from(asset.rgba[index + 3]) * tx * ty;
                    alpha += weighted_alpha;
                    for (channel, value) in rgb.iter_mut().enumerate() {
                        *value += f64::from(asset.rgba[index + channel]) * weighted_alpha;
                    }
                }
            }
            if alpha > 0.0 {
                pixels.extend(rgb.map(|value| (value / alpha).round() as u8));
            } else {
                pixels.extend([0; 3]);
            }
            pixels.push(alpha.round() as u8);
        }
    }
    pixels
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resize_does_not_leak_rgb_from_a_transparent_texel() {
        let asset = ImageAsset::new(
            "fixture",
            2,
            1,
            vec![240, 30, 20, 255, 5, 250, 50, 0],
            Vec::new(),
        );
        assert_eq!(resize(&asset, 1, 1), [240, 30, 20, 128]);
    }

    #[test]
    fn malformed_buffer_does_not_reach_nsh_image_source() {
        let asset = ImageAsset::new("short", 100, 50, vec![0; 2], Vec::new());
        assert!(source(&asset).is_none());
        let asset = ImageAsset::new("empty", 0, 50, Vec::new(), Vec::new());
        assert!(source(&asset).is_none());
    }
}
