//! File menus and the equivalent secondary-click / long-press menus.
use nsh_base::{
    ContextMenuElement, MenuElement, MenuEvent, MenuItemElement, context_menu, menu, menu_item,
    menu_separator,
};
use nsh_core::prelude::*;

use super::{Palette, icon_with_stroke, workspace::document_shadow};

pub(crate) const FOLDER_ADD: &str = "M3 6h7l2 2h9v12H3zM9 14h6m-3-3v6";
pub(crate) const ADD: &str = "M13 3H5v18h14V9l-6-6Zm0 0v6h6M9 15h6m-3-3v6";
pub(crate) const REPLACE: &str = "M3 7h17l-4-4m4 14H3l4 4M20 7l-4 4M3 17l4-4";
pub(crate) const EDIT: &str = "m4 16 11-11 4 4L8 20H4v-4Zm9-9 4 4";
pub(crate) const COPY: &str = "M9 8h12v13H9zM5 16H3V3h12v2";
pub(crate) const DELETE: &str = "M4 6h16m-13 0 1 14h8l1-14m-8 0V3h6v3m-4 3v7m4-7v7";

pub(crate) const CUT: &str =
    "M8 8 21 21M8 16l13-13M9 6a3 3 0 1 1-6 0 3 3 0 1 1 6 0ZM9 18a3 3 0 1 1-6 0 3 3 0 1 1 6 0Z";
pub(crate) const PASTE: &str = "M9 5H5v16h14V5h-4M9 3h6v4H9zM9 12h6m-6 4h4";
pub(crate) const SELECT_ALL: &str =
    "M3 7V3h4M17 3h4v4m0 10v4h-4M7 21H3v-4M3 11v2M21 11v2M11 3h2M11 21h2M8 8h8v8H8z";

pub(crate) fn anchored(p: Palette, open: Signal<bool>, trigger: View) -> MenuElement {
    menu()
        .backdrop_style(|s| s.bg(crate::ui::dialog::scrim()))
        .flex_shrink_0()
        .trigger(trigger)
        .open(move || Some(open.get()))
        .on_open_change(move |event: &MenuEvent| {
            if let MenuEvent::OpenChange(next, _) = event {
                open.set(*next);
            }
        })
        .offset(px(8.0))
        .margin(px(8.0))
        .popup_style(move |s| {
            s.w(px(264.0))
                .p(px(8.0))
                .gap(px(2.0))
                .rounded(px(22.0))
                .bg(rgb(p.tool_surface()))
                .shadow(document_shadow(p.dark))
        })
}

pub(crate) fn context(p: Palette) -> ContextMenuElement {
    context_menu().margin(px(8.0)).popup_style(move |s| {
        s.min_w(px(212.0))
            .max_w(px(276.0))
            .p(px(8.0))
            .gap(px(2.0))
            .rounded(px(22.0))
            .bg(rgb(p.tool_surface()))
            .shadow(document_shadow(p.dark))
    })
}

pub(crate) fn divider(p: Palette) -> impl IntoElement {
    menu_separator()
        .h(px(1.0))
        .mx(px(12.0))
        .my(px(4.0))
        .bg(rgb(p.border))
}

pub(crate) fn item(
    p: Palette,
    title: impl Into<SharedString>,
    glyph: &'static str,
    select: impl Fn() + 'static,
) -> MenuItemElement {
    row(p, title.into(), glyph, p.accent_text, p.ink, select)
}

pub(crate) fn remove(
    p: Palette,
    title: impl Into<SharedString>,
    select: impl Fn() + 'static,
) -> MenuItemElement {
    row(p, title.into(), DELETE, p.error, p.error, select)
}

fn row(
    p: Palette,
    title: SharedString,
    glyph: &'static str,
    mark: u32,
    ink: u32,
    select: impl Fn() + 'static,
) -> MenuItemElement {
    menu_item()
        .accessibility_label(title.clone())
        .on_select(select)
        .h(|| {
            px(if window().height.0 < 460.0 {
                38.0
            } else {
                48.0
            })
        })
        .px(px(10.0))
        .flex_row()
        .items_center()
        .justify_start()
        .gap(px(12.0))
        .rounded(px(14.0))
        .cursor(Cursor::Pointer)
        .disabled_style(|s| s.opacity(0.38).cursor(Cursor::Default))
        .hover(move |s| s.bg(rgb(p.accent_soft)))
        .focus(move |s| s.bg(rgb(p.accent_soft)))
        .active(move |s| {
            s.rounded(px(8.0))
                .bg(rgb(super::mix(p.accent_soft, p.accent, 12)))
        })
        .child(icon_with_stroke(glyph, mark, 20.0, 1.8))
        .child(super::label(title, 14.0, 560, ink).flex_1().truncate())
}
