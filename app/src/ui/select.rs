//! LawnForge styling for NSH's Select. NSH owns the list, keys, and focus.

use nsh_base::{SelectElement, SelectEntry, SelectEvent, select};
use nsh_core::prelude::*;

use super::{Palette, card, icon_with_stroke, label, mix};

#[derive(Clone, Copy)]
pub(crate) enum SelectAppearance {
    Form,
    Compact,
}

const MENU_ROW_HEIGHT: f32 = 36.0;

pub(crate) fn select_control(palette: Palette) -> SelectElement {
    menu(palette, false)
}

pub(crate) fn searchable_select(palette: Palette) -> SelectElement {
    let hint = SharedString::from(nsh_core::t!("common-search-options"));
    select_control(palette)
        .searchable(true)
        .search_placeholder(Some(hint.clone()))
        .search_accessibility_label(Some(hint))
        .search_test_id(Some(SharedString::from("lawnforge-select-search")))
        .search_class(format!(
            "border border-[#{:06x}] focus:border-[#{:06x}]",
            palette.border, palette.accent_text,
        ))
        .search_style(move |style| {
            style
                .h(px(38.0))
                .min_w(px(0.0))
                .flex_shrink_0()
                .mx(px(6.0))
                .mt(px(6.0))
                .px(px(10.0))
                .rounded(px(11.0))
                .bg(rgb(palette.background))
                .text_size(px(13.0))
                .text_color(rgb(palette.ink))
                .placeholder_color(rgb(palette.muted))
                .caret_color(rgb(palette.accent_text))
                .selection_color(rgb(palette.accent_soft))
        })
        // Keep the search field above the scroll area and show whole rows.
        .list_style(|style| {
            style
                .px(px(5.0))
                .my(px(5.0))
                .max_h(px(7.0 * MENU_ROW_HEIGHT))
        })
        .empty(
            label(nsh_core::t!("desk-no-results"), 13.0, 500, palette.muted)
                .px(px(14.0))
                .pb(px(12.0)),
        )
}

/// Full-width form fields share a surface, an opening indicator and NSH's
/// keyboard and touch behavior. Dense toolbars use the same menu with a cap.
pub(crate) fn field_select(
    palette: Palette,
    height: f32,
    caption: impl Fn() -> SharedString + 'static,
) -> SelectElement {
    let open = signal(false);
    menu(palette, true)
        .open(move || Some(open.get()))
        .on_open_change(move |event: &SelectEvent| {
            if let SelectEvent::OpenChange(next, _) = event {
                open.set(*next);
            }
        })
        .trigger(
            select_trigger_frame(palette, SelectAppearance::Form)
                .w_full()
                .h(px(height))
                .rounded(px(12.0))
                .px(px(12.0))
                .style_when(
                    move || open.get(),
                    move |s| s.border_color(rgb(palette.accent_text)),
                )
                .child(dynamic(move || {
                    label(caption(), 14.0, 500, palette.ink).flex_1().truncate()
                }))
                .child(
                    select_caret(palette)
                        .size(px(18.0))
                        .rotate(move || deg(if open.get() { 180.0 } else { 0.0 }))
                        .transition_transform()
                        .duration(160.0)
                        .style_when(reduce_motion, |s| s.transition_none()),
                ),
        )
}

fn menu(palette: Palette, full_width: bool) -> SelectElement {
    // A touch sheet uses the full viewport width for its entrance motion.
    let desktop_geometry = if is_desktop() && !full_width {
        " min-w-[168px] max-w-[280px]"
    } else {
        ""
    };
    select()
        .cover(false)
        .offset(px(6.0))
        .backdrop_style(|s| s.bg(super::dialog::scrim()))
        .popup_class(format!(
            "rounded-[16px] border border-[#{:06x}] bg-[#{:06x}] shadow-lg{desktop_geometry}",
            palette.border,
            palette.strong_surface(),
        ))
        .list_style(|style| style.p(px(5.0)).max_h(px(280.0)))
        // aria-selected takes precedence over focus in NSH. The current
        // choice keeps its tone as the keyboard highlight moves.
        .item_class(format!(
            "group focus:bg-[#{:06x}] aria-selected:bg-[#{:06x}] disabled:opacity-[0.38]",
            mix(palette.strong_surface(), palette.ink, 8),
            palette.accent_soft,
        ))
        .item_style(move |style| {
            style
                .min_h(px(super::target_size(if full_width {
                    44.0
                } else {
                    MENU_ROW_HEIGHT
                })))
                .px(px(if full_width { 12.0 } else { 9.0 }))
                .rounded(px(11.0))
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
                        .text_size(px(13.0))
                        .app_class(format!(
                            "text-[#{:06x}] group-selected:text-[#{:06x}]",
                            palette.ink, palette.on_soft,
                        )),
                )
                .child(
                    view()
                        .test_id("lawnforge-select-check")
                        .accessibility_elements_hidden(true)
                        .flex_shrink_0()
                        .app_class("opacity-0 group-selected:opacity-100")
                        .child(icon_with_stroke(
                            "m5 12 4 4L19 6",
                            palette.on_soft,
                            16.0,
                            2.2,
                        )),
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
            label(caption(), 12.0, 500, palette.ink)
                .flex_grow(1.0)
                .flex_shrink(1.0)
                .truncate()
        }))
        .child(select_caret(palette))
}

fn select_trigger_frame(palette: Palette, appearance: SelectAppearance) -> View {
    let (height, inset) = match appearance {
        SelectAppearance::Form => (32.0, 10.0),
        SelectAppearance::Compact => (30.0, 8.0),
    };
    card(palette, 11.0)
        .h(px(height))
        .bg(rgb(palette.control))
        .border_color(rgb(mix(palette.border, palette.muted, 35)))
        .px(px(inset))
        .gap(px(8.0))
        .flex_row()
        .items_center()
        .justify_between()
        .cursor(Cursor::Pointer)
        .hover(move |style| {
            style
                .bg(rgb(palette.control_hover))
                .border_color(rgb(palette.muted))
        })
        .focus_visible(move |s| {
            s.outline(px(2.0))
                .outline_offset(px(1.0))
                .outline_color(rgb(palette.accent_text))
        })
        .transition_colors()
        .duration(150.0)
        .style_when(reduce_motion, |s| s.transition_none())
        .disabled_style(|style| style.opacity(0.45).cursor(Cursor::Default))
}

fn select_caret(palette: Palette) -> Svg {
    icon_with_stroke("m6 9 6 6 6-6", palette.muted, 12.0, 2.0).flex_shrink_0()
}
