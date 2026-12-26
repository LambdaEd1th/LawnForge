//! The legacy document rail, shared by file workspaces (not panel tabs).
use nsh_core::prelude::*;

use super::{Palette, button, icon_with_stroke};

pub(crate) const GAP: f32 = 1.0;
const HEIGHT: f32 = 33.0;
const PLUS: &str = "M12 5v14m-7-7h14";
const CLOSE: &str = "m6 6 12 12M18 6 6 18";

pub(crate) fn width(viewport: f32) -> f32 {
    (viewport * 0.22).clamp(150.0, 260.0)
}

pub(crate) fn strip(palette: Palette) -> View {
    view()
        .test_id("document-tab-strip")
        .h(px(HEIGHT + 1.0))
        .flex_shrink_0()
        .flex_row()
        .items_end()
        // The scroll viewport starts at the first tab, so TabOrder can map
        // pointer coordinates to a tab without accounting for this inset.
        .px(px(8.0))
        .gap(px(6.0))
        .border_b_1()
        .border_color(rgb(palette.border))
}

pub(crate) fn scroll(label: impl Into<SharedString>) -> Scroll {
    nsh_core::prelude::scroll()
        .horizontal()
        .h(px(HEIGHT))
        .flex_1()
        .min_w(px(0.0))
        .scrollbar(false)
        .role(AccessibilityRole::Tablist)
        .label(label.into())
}

pub(crate) fn list() -> View {
    view().flex_row().items_center().gap(px(GAP))
}

/// The workspace supplies keyboard focus policy and any reorder gesture.
pub(crate) fn tab_label(
    palette: Palette,
    name: impl Fn() -> SharedString + Clone + 'static,
    selected: impl Fn() -> bool + Copy + 'static,
    dirty: impl Fn() -> bool + Copy + 'static,
    activate: impl Fn() + 'static,
) -> View {
    let lit = move || selected() || dirty();
    button("", activate)
        .role(AccessibilityRole::Tab)
        .label(name.clone())
        .accessibility_state(move || AccessibilityState {
            selected: selected(),
            ..Default::default()
        })
        .flex_1()
        .min_w(px(0.0))
        .justify_start()
        .h_full()
        .pl(px(13.0))
        .pr(px(5.0))
        .focus_visible(move |style| {
            style
                .rounded_tl(px(10.0))
                .rounded_tr(px(8.0))
                .inset_ring(px(2.0))
                .inset_ring_color(rgba((palette.accent << 8) | 0x8a))
        })
        .child(
            view()
                .test_id("document-tab-dot")
                .w(px(6.0))
                .h(px(6.0))
                .rounded(px(3.0))
                .flex_shrink_0()
                .bg(move || {
                    if lit() {
                        rgb(palette.accent)
                    } else {
                        rgba((palette.muted << 8) | 0x6b)
                    }
                })
                .style_when(lit, move |style| {
                    style.shadow([BoxShadow {
                        blur: px(8.0),
                        color: rgba((palette.accent << 8) | 0x6b).into(),
                        ..Default::default()
                    }])
                }),
        )
        .child(
            text(name)
                .flex_1()
                .min_w(px(0.0))
                .truncate()
                .text_size(px(11.0))
                .line_height(px(11.0 * 1.35))
                .font_weight(FontWeight(700))
                .text_color(move || {
                    rgb(if selected() {
                        palette.ink
                    } else {
                        palette.muted
                    })
                })
                .group_hover(move |style| style.text_color(rgb(palette.ink))),
        )
}

pub(crate) fn close_button(
    palette: Palette,
    label: impl IntoReactive<SharedString>,
    selected: impl Fn() -> bool + Copy + 'static,
    close: impl Fn() + 'static,
) -> View {
    button("", close)
        .test_id("document-tab-close")
        .label(label)
        .w(px(28.0))
        .h(px(28.0))
        .mr(px(3.0))
        .flex_shrink_0()
        .focusable(true)
        .rounded(px(9.0))
        .opacity(move || if selected() { 1.0_f32 } else { 0.0 })
        .transition()
        .duration(140.0)
        .group_hover(|style| style.opacity(1.0))
        .hover(move |style| style.bg(rgba((palette.control << 8) | 0xcc)))
        .focus_visible(move |style| {
            style
                .opacity(1.0)
                .inset_ring(px(2.0))
                .inset_ring_color(rgb(palette.accent))
        })
        .disabled_style(|style| style.opacity(0.25))
        .child(icon_with_stroke(CLOSE, palette.faint, 13.0, 2.0))
}

pub(crate) fn tab(
    palette: Palette,
    width: f32,
    selected: impl Fn() -> bool + Copy + 'static,
    label: View,
    close: View,
) -> View {
    view()
        .test_id("document-tab-frame")
        .group()
        .relative()
        .min_w(px(0.0))
        .w(px(width))
        .h(px(HEIGHT))
        .rounded_tl(px(8.0))
        .rounded_tr(px(8.0))
        .flex_shrink_0()
        .flex_row()
        .items_center()
        .transition()
        .duration(150.0)
        .bg(move || {
            if selected() {
                rgb(palette.control_hover)
            } else {
                rgba(0)
            }
        })
        .hover(move |style| {
            style.bg(move || {
                rgb(if selected() {
                    palette.control_hover
                } else {
                    palette.control
                })
            })
        })
        .child(label)
        .child(close)
        .child(
            view()
                .test_id("document-tab-accent")
                .absolute()
                .left(px(10.0))
                .right(px(10.0))
                .bottom(px(-1.0))
                .h(px(3.0))
                .rounded_tl(px(3.0))
                .rounded_tr(px(3.0))
                .bg(rgb(if palette.dark {
                    palette.accent
                } else {
                    palette.accent_text
                }))
                .opacity(move || if selected() { 1.0_f32 } else { 0.0 })
                .transition_opacity()
                .duration(150.0)
                .pointer_events(PointerEvents::None),
        )
}

pub(crate) fn add_button(
    palette: Palette,
    label: impl IntoReactive<SharedString>,
    action: impl Fn() + 'static,
) -> View {
    button("", action)
        .label(label)
        .w(px(30.0))
        .h(px(30.0))
        .ml(px(2.0))
        .mb(px(1.0))
        .flex_shrink_0()
        .focusable(true)
        .rounded(px(10.0))
        .bg(rgba((palette.strong_surface() << 8) | 0x94))
        .hover(move |style| style.bg(rgb(palette.accent_soft)))
        .focus_visible(move |style| style.bg(rgb(palette.accent_soft)))
        .child(icon_with_stroke(PLUS, palette.muted, 16.0, 2.0))
}

/// A conversion or export that still needs to run. Unlike a warning badge
/// on the save action, the original tabs use the same gold in both themes.
pub(crate) fn pending_dot() -> View {
    status_dot(0xf0bd55).test_id("document-tab-pending")
}

pub(crate) fn unsaved_dot(palette: Palette) -> View {
    status_dot(palette.warning)
}

fn status_dot(color: u32) -> View {
    view()
        .w(px(6.0))
        .h(px(6.0))
        .flex_shrink_0()
        .rounded(px(3.0))
        .bg(rgb(color))
        .accessible(false)
        .pointer_events(PointerEvents::None)
}
