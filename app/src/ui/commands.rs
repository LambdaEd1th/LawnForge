//! Document actions stay outside the scrolling list of tabs. Reserve space
//! for the active tab on narrow screens and keep the primary action visible.
use super::{
    Palette, button,
    expressive::{self, Edge},
    icon, label, mix,
};
use nsh_core::prelude::*;

pub(crate) const SAVE: &str = "M4 3h12l5 5v13H3V3zM8 3v6h8V3M8 21v-8h8v8";
pub(crate) const SAVE_AS: &str = "M11 20H3V4h12l4 4v2M7 4v5h7V4M13 18l7-7 3 3-7 7h-3Z";
pub(crate) const CHECK: &str = "M12 2 3 6v6c0 5 4 8 9 10 5-2 9-5 9-10V6zM8 12l3 3 5-6";
pub(crate) const LIST: &str = "M4 5h16v14H4ZM9 5v14m4-9h4m-4 4h4";
pub(crate) const INSPECT: &str = "M10 3a7 7 0 1 0 0 14 7 7 0 1 0 0-14M15 15l6 6M10 9v4m0-7v.5";
pub(crate) const RUN: &str = "M7 4l12 8-12 8Z";
pub(crate) use super::workspace::DOWNLOAD;

/// Keep the primary output at the end, even with icon-only actions.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Action {
    First,
    Middle,
    Primary,
}

pub(crate) fn group<T: Copy + 'static>(
    active: Signal<Option<T>>,
    items: impl Fn(T, View) -> View + 'static,
) -> impl IntoElement {
    dynamic(move || {
        active.get().map(|tab| {
            let row = expressive::connected()
                .test_id("workspace-commands")
                .role(AccessibilityRole::Group)
                .label(nsh_core::t!("desk-file-actions"))
                .flex_shrink_0();
            items(tab, row)
        })
    })
}

pub(crate) fn command(
    p: Palette,
    id: &'static str,
    text: impl Into<SharedString>,
    glyph: &'static str,
    style: Action,
    run: impl Fn() + 'static,
) -> View {
    command_in(|| window().width.0, p, id, text, glyph, style, run)
}

/// A file strip can share a row with other controls in a short window.
pub(crate) fn command_in(
    width: impl Fn() -> f32 + Copy + 'static,
    p: Palette,
    id: &'static str,
    text: impl Into<SharedString>,
    glyph: &'static str,
    style: Action,
    run: impl Fn() + 'static,
) -> View {
    let title = text.into();
    let (bg, fg, edge) = match style {
        Action::First => (p.accent_soft, p.on_soft, Edge::First),
        Action::Middle => (p.accent_soft, p.on_soft, Edge::Middle),
        Action::Primary => (p.accent, Palette::ON_ACCENT, Edge::Last),
    };
    let primary = style == Action::Primary;
    let expanded = move || width() >= if primary { 660.0 } else { 940.0 };
    let button = button(title.clone(), run)
        .test_id(id)
        .focusable(true)
        .flex_shrink_0()
        .h(px(32.0))
        .min_w(move || px(if width() < 370.0 { 36.0 } else { 40.0 }))
        .px(move || px(if expanded() { 13.0 } else { 6.0 }))
        .gap(px(6.0))
        .bg(rgb(bg))
        .hover(move |s| s.bg(rgb(mix(bg, fg, 9))))
        .active(move |s| s.bg(rgb(mix(bg, fg, 15))))
        .disabled_style(|s| s.opacity(0.38).cursor(Cursor::Default))
        .tooltip(crate::ui::tooltip(title.clone()))
        .child(icon(glyph, fg, 18.0))
        .child(when(expanded, move || {
            label(title.clone(), 13.0, 620, fg).number_of_lines(1)
        }));
    edge.shape(button, 32.0)
}
