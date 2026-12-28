//! Compact, tonal controls shared by PAM playback and file commands.
use nsh_core::prelude::*;

use crate::ui::{Palette, icon_with_stroke};

pub(super) const POINTER_GROUP: &str = "pam-command-hit";

/// Retain the pointer target when a command is disabled.
pub(super) fn hit_target(control: View) -> View {
    view()
        .group_named(POINTER_GROUP)
        .flex_row()
        .flex_shrink_0()
        .child(control)
}

pub(super) fn surface(action: View, p: Palette, primary: bool) -> View {
    let base = if primary { p.accent } else { p.control };
    let hover = if primary {
        crate::ui::mix(p.accent, Palette::ON_ACCENT, 9)
    } else {
        p.control_hover
    };
    action
        .focusable(true)
        .rounded_full()
        .bg(rgb(base))
        .transition_colors()
        .duration(160.0)
        .style_when(reduce_motion, |s| s.transition_none())
        .group_hover_named(POINTER_GROUP, move |s| s.bg(rgb(hover)))
        .active(|s| s.opacity(0.8))
        .focus_visible(move |s| {
            s.outline(px(2.0))
                .outline_offset(px(2.0))
                .outline_color(rgb(p.accent_text))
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
        return frame.child(icon_with_stroke(path, Palette::ON_ACCENT, size, 2.0));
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
