//! LawnForge styling for NSH's Select. NSH owns the list, keys, and focus.

use nsh_base::{SelectElement, SelectEntry, select};
use nsh_core::prelude::*;

use super::{Palette, card, icon_with_stroke, label};

#[derive(Clone, Copy)]
pub(crate) enum SelectAppearance {
    Form,
    Compact,
}

pub(crate) fn select_control(palette: Palette) -> SelectElement {
    // The desktop popup follows its trigger. The touch sheet keeps the
    // full viewport width and the geometry that NSH uses for its motion.
    let desktop_geometry = if is_desktop() {
        " min-w-[168px] max-w-[280px]"
    } else {
        ""
    };
    let highlight = if palette.dark { 0x55e4d2 } else { 0x005d54 };
    select()
        .cover(false)
        .offset(px(6.0))
        .popup_class(format!(
            "rounded-[12px] border border-[#{:06x}] bg-[#{:06x}] shadow-lg{desktop_geometry}",
            palette.border, palette.control_hover,
        ))
        .list_style(|style| style.p(px(5.0)).max_h(px(280.0)))
        .item_class(format!(
            "group focus:bg-[#{0:06x}] selected:bg-[#{0:06x}] disabled:opacity-[0.4]",
            palette.accent_soft,
        ))
        .item_style(|style| {
            style
                .min_h(px(34.0))
                .px(px(9.0))
                .rounded(px(7.0))
                .flex_row()
                .items_center()
                .cursor(Cursor::Pointer)
        })
        .render_item(move |entry: &SelectEntry| {
            view()
                .flex_1()
                .min_w(px(0.0))
                .flex_row()
                .items_center()
                .gap(px(10.0))
                .child(
                    text(entry.title.clone())
                        .flex_grow(1.0)
                        .flex_shrink(1.0)
                        .min_w(px(0.0))
                        .truncate()
                        .text_size(px(11.0))
                        .app_class(format!(
                            "text-[#{:06x}] group-focus:text-[#{highlight:06x}] group-selected:text-[#{highlight:06x}]",
                            palette.ink,
                        )),
                )
                .child(
                    view()
                        .test_id("lawnforge-select-check")
                        .flex_shrink_0()
                        .app_class("opacity-0 group-selected:opacity-100")
                        .child(icon_with_stroke("m5 12 4 4L19 6", palette.accent, 13.0, 2.2)),
                )
        })
}

pub(crate) fn select_trigger(
    palette: Palette,
    appearance: SelectAppearance,
    caption: impl Fn() -> SharedString + 'static,
) -> View {
    select_trigger_frame(palette, appearance)
        .child(dynamic(move || {
            label(caption(), 11.0, 590, palette.ink)
                .flex_grow(1.0)
                .flex_shrink(1.0)
                .truncate()
        }))
        .child(select_caret(palette))
}

pub(crate) fn select_trigger_frame(palette: Palette, appearance: SelectAppearance) -> View {
    let (height, inset) = match appearance {
        SelectAppearance::Form => (32.0, 10.0),
        SelectAppearance::Compact => (30.0, 8.0),
    };
    card(palette, 8.0)
        .h(px(height))
        .px(px(inset))
        .gap(px(8.0))
        .flex_row()
        .items_center()
        .justify_between()
        .cursor(Cursor::Pointer)
        .hover(move |style| style.bg(rgb(palette.control)))
        .disabled_style(|style| style.opacity(0.45).cursor(Cursor::Default))
}

pub(crate) fn select_caret(palette: Palette) -> Svg {
    icon_with_stroke("m6 9 6 6 6-6", palette.muted, 12.0, 2.0).flex_shrink_0()
}
