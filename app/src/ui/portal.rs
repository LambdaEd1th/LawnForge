//! Shared type and links for the dashboard, developer catalog and About.
use nsh_core::prelude::*;

use super::{Palette, button, icon, label};

pub(crate) const EXTERNAL: &str =
    "M13 5h6v6m0-6-9 9M10 6H6a1 1 0 0 0-1 1v11a1 1 0 0 0 1 1h11a1 1 0 0 0 1-1v-4";

/// The library and About pages share breakpoints. Keep their scroll views
/// and the library search mounted while only the available width changes.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Layout {
    pub width: Memo<f32>,
    pub phone: bool,
    pub columns: u16,
}

pub(crate) fn layout(content: Memo<f32>, phone: Memo<bool>) -> Memo<Layout> {
    let width = computed(move || (content.get() - if phone.get() { 24.0 } else { 40.0 }).max(0.0));
    computed(move || Layout {
        width,
        phone: phone.get(),
        columns: if width.get() < 600.0 {
            1
        } else if width.get() < 840.0 {
            2
        } else {
            3
        },
    })
}

pub(crate) fn wordmark(p: Palette, title: String, size: f32) -> View {
    view()
        .self_start()
        .max_w_full()
        .child(
            view()
                .absolute()
                .left(px(1.0))
                .right(px(-2.0))
                .bottom(px(size * 0.1))
                .h(px(size * 0.27))
                .rounded(px(3.0))
                .bg(rgb(p.marker())),
        )
        .child(
            label(title, size, 800, p.ink)
                .role(AccessibilityRole::Header)
                .accessibility_level(1)
                .line_height(px(size * 1.16))
                .letter_spacing(px(-size * 0.047)),
        )
}

pub(crate) fn heading(p: Palette, title: String) -> Text {
    label(title, 21.0, 650, p.ink)
        .line_height(px(28.0))
        .role(AccessibilityRole::Header)
        .accessibility_level(2)
}

pub(crate) fn body(p: Palette, title: String) -> Text {
    label(title, 14.0, 400, p.muted).line_height(px(22.0))
}

pub(crate) fn chip(p: Palette, title: impl Into<SharedString>, accent: bool) -> View {
    let (fill, ink) = if accent {
        (p.accent_soft, p.on_soft)
    } else {
        (p.control, p.muted)
    };
    view()
        .rounded(px(9.0))
        .bg(rgb(fill))
        .px(px(10.0))
        .py(px(5.0))
        .child(label(title, 12.0, 550, ink))
}

pub(crate) fn external(name: String, url: &'static str) -> View {
    button(name, move || drop(open_url(url)))
        .role(AccessibilityRole::Link)
        .focusable(true)
}

pub(crate) fn repository(p: Palette, name: String) -> View {
    external(name.clone(), crate::REPOSITORY)
        .self_start()
        .min_h(px(42.0))
        .px(px(16.0))
        .py(px(6.0))
        .rounded_full()
        .bg(rgb(p.ink))
        .hover(move |s| s.bg(rgb(p.on_soft)))
        .child(label(name, 13.0, 600, p.tool_surface()))
        .child(icon(EXTERNAL, p.tool_surface(), 17.0))
}

pub(crate) fn footer(p: Palette, narrow: bool, caption: String, end: &'static str) -> View {
    view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(px(16.0))
        .px(px(6.0))
        .child(label(crate::APP_NAME, 13.0, 650, p.muted))
        .child((!narrow).then(|| label(caption, 12.0, 400, p.muted)))
        .child(label(end, 12.0, 500, p.muted))
}
