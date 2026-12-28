//! Export panels share a simple rule: settings stay in the panel, choosing a
//! file format performs the export and closes it.
use nsh_base::{PopoverEvent, popover};
use nsh_core::{
    overlay::{Align, Placement},
    prelude::*,
};

use super::{
    Palette, button,
    commands::DOWNLOAD,
    expressive::{self, Edge},
    icon, label, mix,
    workspace::document_shadow,
};

pub(crate) fn panel(
    p: Palette,
    id: &'static str,
    open: Signal<bool>,
    trigger: impl IntoElement,
    first: View,
    last: View,
) -> impl IntoElement {
    let card = move |section: View, upper: bool| {
        section
            .rounded_t(px(if upper { 19.0 } else { 6.0 }))
            .rounded_b(px(if upper { 6.0 } else { 19.0 }))
            .bg(rgb(if upper {
                mix(p.control, p.accent, 6)
            } else {
                p.control
            }))
            .p(px(14.0))
            .gap(px(12.0))
            .flex_shrink_0()
    };
    popover()
        .placement(Placement::Bottom)
        .align(Align::End)
        .margin(px(8.0))
        .offset(px(8.0))
        .open(move || Some(open.get()))
        .on_open_change(move |event: &PopoverEvent| {
            if let PopoverEvent::OpenChange(next, _) = event {
                open.set(*next);
            }
        })
        .trigger(trigger)
        .child(
            view()
                .test_id(id)
                .w(|| px((window().width.0 - 20.0).clamp(260.0, 344.0)))
                .max_h(|| px((window().height.0 - 24.0).max(100.0)))
                .shadow(document_shadow(p.dark))
                .rounded(px(26.0))
                .bg(rgb(p.tool_surface()))
                .p(px(7.0))
                .child(
                    scroll().min_h(px(0.0)).flex_shrink_1().child(
                        view()
                            .gap(px(3.0))
                            .child(card(first, true))
                            .child(card(last, false)),
                    ),
                ),
        )
}

pub(crate) fn section(p: Palette, title: impl Into<SharedString>, glyph: &str) -> View {
    let title = title.into();
    view()
        .role(AccessibilityRole::Group)
        .label(title.clone())
        .child(
            view()
                .flex_row()
                .gap(px(9.0))
                .items_center()
                .child(icon(glyph, p.accent_text, 19.0))
                .child(
                    label(title, 15.0, 640, p.ink)
                        .role(AccessibilityRole::Header)
                        .truncate(),
                ),
        )
}

/// A row of one-shot actions with no fictitious toggle state.
pub(crate) fn formats<T: Copy + 'static, const N: usize>(
    p: Palette,
    prefix: &str,
    choices: [(&'static str, T); N],
    busy: impl Fn() -> bool + Copy + 'static,
    save: impl Fn(T) + Copy + 'static,
) -> View {
    // The file sheet has four equal-width actions above its virtual tree.
    let height = if N > 3 { 34.0 } else { 40.0 };
    expressive::connected().children(choices.into_iter().enumerate().map(|(i, (title, format))| {
        let control = button(title, move || save(format))
            .test_id(&format!("{prefix}{}", title.to_ascii_lowercase()))
            .h(px(height))
            .min_w(px(0.0))
            .flex_1()
            .focusable(true)
            .gap(px(5.0))
            .bg(rgb(p.tool_surface()))
            .hover(move |s| s.bg(rgb(p.accent_soft)))
            .active(move |s| s.bg(rgb(mix(p.accent_soft, p.accent, 14))))
            .disabled(busy)
            .disabled_style(|s| s.opacity(0.38).cursor(Cursor::Default))
            .child(when(
                || N <= 3 || window().width.0 >= 380.0,
                move || icon(DOWNLOAD, p.accent_text, 15.0),
            ))
            .child(label(title, 13.0, 640, p.on_soft).number_of_lines(1));
        Edge::at(i, N).shape(control, height)
    }))
}
