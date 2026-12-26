use nsh_core::prelude::*;

use crate::{i18n::RtonI18n as I18n, ui::Palette};

pub(super) const DEFAULT_WIDTH: f32 = 310.0;
const MIN_WIDTH: f32 = 220.0;
const MAX_WIDTH: f32 = 620.0;

pub(super) fn handle(width: Signal<f32>, palette: Palette, i18n: I18n) -> View {
    let start_width = signal(None::<f32>);
    let hover_fill = mix_accent(palette);
    let resize = move |event: &ResponderEvent| {
        if let Some(start) = start_width.get_untracked() {
            let next = width_after_drag(start, event.gesture.delta.x.0);
            if next != width.get_untracked() {
                width.set(next);
            }
        }
    };

    view()
        .test_id("rton-hex-inspector-splitter")
        .role(AccessibilityRole::Adjustable)
        .label(i18n.t("hex-inspector-resize"))
        .relative()
        .self_stretch()
        .w(px(8.0))
        .min_w(px(8.0))
        .min_h(px(0.0))
        .flex_shrink_0()
        .cursor(Cursor::ColResize)
        .select_none()
        .bg(move || {
            rgb(if start_width.get().is_some() {
                hover_fill
            } else {
                palette.background
            })
        })
        .hover(move |s| s.bg(rgb(hover_fill)))
        .claim_touches(TouchClaim::on_start().ask(move |request: &ClaimRequest| {
            if request.event.gesture.active_touches == 1 {
                request.claim();
            }
        }))
        .keep_touches(true)
        .on_responder_grant(move |_: &ResponderEvent| start_width.set(Some(width.get_untracked())))
        .on_responder_move(resize)
        .on_responder_release(move |event: &ResponderEvent| {
            resize(event);
            start_width.set(None);
        })
        .on_responder_terminate(move |_: &ResponderEvent| start_width.set(None))
        .child(
            view()
                .absolute()
                .top_0()
                .bottom_0()
                .left(px(3.0))
                .w(px(1.0))
                .bg(rgb(palette.border))
                .pointer_events(PointerEvents::None),
        )
}

fn width_after_drag(start: f32, delta_x: f32) -> f32 {
    (start - delta_x).round().clamp(MIN_WIDTH, MAX_WIDTH)
}

fn mix_accent(palette: Palette) -> u32 {
    // Match the legacy accent-to-background mix on both themes.
    let channel = |shift: u32| {
        let background = (palette.background >> shift) & 0xff;
        let accent = (palette.accent >> shift) & 0xff;
        ((78 * background + 22 * accent + 50) / 100) << shift
    };
    channel(16) | channel(8) | channel(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inspector_resize_rounds_and_respects_legacy_limits() {
        assert_eq!(width_after_drag(DEFAULT_WIDTH, -102.6), 413.0);
        assert_eq!(width_after_drag(DEFAULT_WIDTH, 79.9), 230.0);
        assert_eq!(width_after_drag(DEFAULT_WIDTH, -600.0), MAX_WIDTH);
        assert_eq!(width_after_drag(DEFAULT_WIDTH, 600.0), MIN_WIDTH);
    }
}
