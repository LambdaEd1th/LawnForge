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

/// An output keeps its position and caption as its emphasis changes.
#[derive(Clone, Copy)]
pub(crate) enum Action {
    First,
    Middle,
    Primary,
    PrimaryWhen(Memo<bool>),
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
    let text = text.into();
    command_in(|| window().width.0, p, id, text.clone(), glyph, style, run)
        .tooltip(crate::ui::tooltip(text))
}

/// A file strip can share a row with other controls in a short window.
/// The caller supplies a single, possibly state-dependent tooltip.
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
    let edge = match style {
        Action::First => Edge::First,
        Action::Middle => Edge::Middle,
        Action::Primary | Action::PrimaryWhen(_) => Edge::Last,
    };
    let prominent = move || match style {
        Action::PrimaryWhen(needed) => needed.get(),
        Action::Primary => true,
        _ => false,
    };
    let fg = move || {
        if prominent() {
            Palette::ON_ACCENT
        } else {
            p.on_soft
        }
    };
    let bg = move || if prominent() { p.accent } else { p.accent_soft };
    let expanded = move || width() >= if edge == Edge::Last { 660.0 } else { 940.0 };
    let height = super::target_size(32.0);
    let button = button(title.clone(), run)
        .test_id(id)
        .focusable(true)
        .flex_shrink_0()
        .h(px(height))
        .min_w(move || {
            px(super::target_size(if width() < 370.0 {
                36.0
            } else {
                40.0
            }))
        })
        .px(move || px(if expanded() { 13.0 } else { 6.0 }))
        .gap(px(6.0))
        .bg(move || rgb(bg()))
        .focus_visible(move |s| s.outline_color(move || rgb(fg())))
        .hover(move |s| s.bg(move || rgb(mix(bg(), fg(), 9))))
        .active(move |s| s.bg(move || rgb(mix(bg(), fg(), 15))))
        .disabled_style(|s| s.opacity(0.38).cursor(Cursor::Default))
        .child(dynamic(move || icon(glyph, fg(), 18.0)))
        .child(when(expanded, move || {
            label(title.clone(), 13.0, 620, p.on_soft)
                .text_color(move || rgb(fg()))
                .number_of_lines(1)
        }));
    edge.shape(button, height)
}
