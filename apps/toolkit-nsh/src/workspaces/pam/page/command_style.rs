//! Glass buttons shared by the PAM command strip and playback controls.
//! Geometry is supplied by the caller: both bars used the same paint in Dioxus.
use nsh_core::prelude::*;

use crate::ui::{Palette, icon_with_stroke};

pub(super) const POINTER_GROUP: &str = "pam-command-hit";

/// The pointer stays over this stationary area while the inner button lifts.
/// Disabled buttons still get visual feedback without adding an action or a tab stop.
pub(super) fn hit_target(control: View) -> View {
    view()
        .group_named(POINTER_GROUP)
        .flex_row()
        .flex_shrink_0()
        .child(control)
}

fn shadow(y: f32, blur: f32, spread: f32, color: u32) -> BoxShadow {
    BoxShadow {
        offset_y: px(y),
        blur: px(blur),
        spread: px(spread),
        color: rgba(color).into(),
        ..Default::default()
    }
}

pub(super) fn surface(action: View, p: Palette, primary: bool) -> View {
    // PAM mixes its brand teal with white for the primary face (14%) and rim
    // (15%) in *both* themes. The darker light-theme accent is for text only.
    let rim = if p.dark { 0x64666950 } else { 0xdddfe2ec };
    let hover_rim = if p.dark { 0x51cfc270 } else { 0x9cd8d3ef };
    let space_held = signal(false);
    action
        .focusable(true)
        // Paint only: NSH retains its own keyboard activation and disabled semantics.
        .on_key_down(move |e: &KeyEvent| {
            if matches!(e.key.as_str(), " " | "Space") {
                space_held.set(true);
            }
        })
        .on_key_up(move |e: &KeyEvent| {
            if matches!(e.key.as_str(), " " | "Space") {
                space_held.set(false);
            }
        })
        .on_blur(move || space_held.set(false))
        .scale(move || if space_held.get() { 0.965_f32 } else { 1.0 })
        .border_1()
        .border_color(if primary { rgb(0x52d4c5) } else { rgba(rim) })
        .bg(rgb(if primary { 0x50d3c5 } else { p.control }))
        .when(primary, |s| s.shadow([shadow(8.0, 24.0, 0.0, 0x33ccbb47)]))
        .when(!primary, |s| {
            let (edge, contact) = if p.dark {
                (0xffffff14, 0x0000004d)
            } else {
                (0x141a260f, 0x141a260f)
            };
            s.shadow([shadow(0.0, 0.0, 1.0, edge), shadow(1.0, 2.0, 0.0, contact)])
        })
        .transition()
        .duration(220.0)
        .ease_bezier(0.25, 0.1, 0.25, 1.0)
        .style_when(reduce_motion, |s| s.transition_none())
        .group_hover_named(POINTER_GROUP, move |s| {
            let s = s.translate_y(px(-1.0)).scale(1.0);
            if primary {
                s.bg(rgb(p.accent))
                    .shadow([shadow(12.0, 30.0, 0.0, 0x33ccbb61)])
            } else {
                let inset = BoxShadow {
                    inset: true,
                    ..shadow(1.0, 0.0, 0.0, 0xffffff75)
                };
                s.bg(rgb(p.control_hover))
                    .border_color(rgba(hover_rim))
                    .shadow([shadow(8.0, 24.0, 0.0, 0x33ccbb17), inset])
            }
        })
        .active(|s| s.opacity(1.0))
        .focus_visible(move |s| {
            s.outline(px(2.0))
                .outline_offset(px(2.0))
                .outline_color(rgb(p.accent))
        })
        .disabled_style(|s| s.cursor(Cursor::NotAllowed).opacity(0.42))
}

pub(super) fn glyph(path: &str, p: Palette, primary: bool, size: f32) -> View {
    let frame = view()
        .size(px(size))
        .flex_shrink_0()
        .relative()
        .accessibility_elements_hidden(true)
        .pointer_events(PointerEvents::None);
    if primary {
        return frame.child(icon_with_stroke(path, 0xffffff, size, 2.0));
    }
    // Stock SVGs are images on Web. Switch between two pre-tinted paths with the
    // parent group's hover state rather than remounting the focused button.
    frame
        .child(
            icon_with_stroke(path, p.ink, size, 2.0)
                .group_hover_named(POINTER_GROUP, |s| s.opacity(0.0)),
        )
        .child(
            icon_with_stroke(path, p.accent_text, size, 2.0)
                .absolute()
                .inset_0()
                .opacity(0.0)
                .group_hover_named(POINTER_GROUP, |s| s.opacity(1.0)),
        )
}
