use nsh_base::{SelectItem, SelectValue, SliderValue};
use nsh_core::prelude::*;

use super::{
    Palette, icon, icons, label,
    select::{SelectAppearance, select_control, select_trigger},
};

/// Native and browser defaults for placeholder ink differ, even on the same
/// surface. Set both text roles before any field-specific customization.
pub(crate) fn text_input(p: Palette) -> Input {
    nsh_base::input()
        .min_w(px(0.0))
        .text_color(rgb(p.ink))
        .caret_color(rgb(p.accent_text))
        .placeholder_color(rgb(p.muted))
}

pub(crate) fn field_label(p: Palette, title: impl Into<SharedString>) -> Text {
    label(title, 12.0, 560, p.muted).line_height(px(16.0))
}

/// One discrete compression scale for SMF containers and compiled text.
/// Only the track grows on touch. The thumb stays distinct at both ends.
pub(crate) fn compression_level(
    p: Palette,
    title: String,
    value: impl Fn() -> u32 + Copy + 'static,
    disabled: impl Fn() -> bool + 'static,
    change: impl Fn(u32) + 'static,
) -> View {
    view()
        .gap(px(4.0))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(10.0))
                .child(label(title.clone(), 13.0, 600, p.ink).flex_1())
                .child(
                    view()
                        .w(px(28.0))
                        .h(px(22.0))
                        .rounded(px(8.0))
                        .items_center()
                        .justify_center()
                        .bg(rgb(p.accent_soft))
                        .child(dynamic(move || {
                            label(value().to_string(), 13.0, 650, p.on_soft).tabular_nums()
                        })),
                ),
        )
        .child(
            nsh_base::slider()
                .min(0.0)
                .max(9.0)
                .step(1.0)
                .value(move || SliderValue::Single(f64::from(value())))
                .disabled(disabled)
                .accessibility_label(title)
                .track_style(|s| {
                    s.h(px(super::target_size(32.0)))
                        .px(px(8.0))
                        .justify_center()
                })
                .indicator_style(move |s| s.h(px(10.0)).rounded_full().bg(rgb(p.control_hover)))
                .range_style(move |s| s.rounded_full().bg(rgb(p.accent)))
                .thumb_class("focus-visible:outline-2 focus-visible:outline-offset-1")
                .thumb_style(move |s| {
                    s.w(px(10.0))
                        .h(px(28.0))
                        .rounded_full()
                        .border(px(2.0))
                        .border_color(rgb(p.tool_surface()))
                        .bg(rgb(p.accent_text))
                        .outline_color(rgb(p.focus()))
                })
                .on_change(move |current: &SliderValue| {
                    if let SliderValue::Single(level) = current {
                        change(level.round().clamp(0.0, 9.0) as u32);
                    }
                }),
        )
}

/// Keep coordinates and dimensions in pairs even in a narrow dialog.
pub(crate) fn paired_fields() -> View {
    view()
        .min_w(px(0.0))
        .grid()
        .grid_template_columns(SharedString::from("repeat(2, minmax(0, 1fr))"))
        .gap(px(12.0))
}

pub(crate) fn property_input(p: Palette) -> Input {
    property_field(p, text_input(p))
}

/// The inspector decides when to commit. Styling a field must not replace
/// its input node, change callbacks or interrupt a composition.
fn property_field(p: Palette, field: Input) -> Input {
    field
        .min_w(px(0.0))
        .h(px(40.0))
        .px(px(9.0))
        .rounded(px(12.0))
        .border_1()
        .border_color(rgb(p.border))
        .bg(rgb(p.control))
        .text_size(px(13.0))
        .font_weight(FontWeight(510))
        .focus(move |style| {
            style.border_color(rgb(p.accent_text)).shadow([BoxShadow {
                spread: px(3.0),
                color: rgb(p.accent_soft).into(),
                ..Default::default()
            }])
        })
        .focus_visible(move |style| {
            style
                .outline(px(2.0))
                .outline_offset(px(1.0))
                .outline_color(rgb(p.focus()))
        })
}

pub(crate) fn bound_input(
    palette: Palette,
    caption: impl Into<String>,
    value: Signal<String>,
    changed: impl Fn() + 'static,
) -> Input {
    let caption = caption.into();
    text_input(palette)
        .placeholder(caption.clone())
        .label(caption)
        .value(move || value.get())
        .on_change(move |text: &str| {
            batch(|| {
                value.set(text.to_owned());
                changed();
            });
        })
}

pub(crate) fn input_field(
    p: Palette,
    caption: impl Into<String>,
    value: Signal<String>,
    changed: impl Fn() + 'static,
) -> Input {
    property_field(p, bound_input(p, caption, value, changed))
}

/// One focus stop and one outline, including the icon and optional trailing
/// count or clear action. Keep the native input in charge of keyboard events.
pub(crate) fn search_box(p: Palette, focus: ElementRef, field: Input) -> View {
    view()
        .role(AccessibilityRole::Group)
        .focusable(false)
        .on_press(move || focus.focus())
        .min_w(px(0.0))
        .h(px(40.0))
        .flex_row()
        .items_center()
        .pl(px(10.0))
        .rounded(px(14.0))
        .bg(rgb(p.control))
        // Keep validation ink visible while the field has keyboard focus.
        .outline_color(rgb(p.focus()))
        .focus_within(|style| style.outline(px(2.0)).outline_offset(px(1.0)))
        .child(icon(icons::SEARCH, p.muted, 16.0).flex_shrink_0())
        .child(
            field
                .element_ref(&focus)
                .flex_1()
                .h_full()
                .border(px(0.0))
                .px(px(10.0))
                .bg(rgba(0))
                .text_size(px(13.0))
                .focus_visible(|s| s.outline(px(0.0))),
        )
}

pub(crate) fn select_field(
    palette: Palette,
    title: impl Into<SharedString>,
    value: impl Fn() -> String + Clone + 'static,
    items: Vec<SelectItem>,
    change: impl Fn(String) + 'static,
) -> View {
    select_field_with_disabled(palette, title, value, items, || false, change)
}

pub(crate) fn select_field_with_disabled(
    palette: Palette,
    title: impl Into<SharedString>,
    value: impl Fn() -> String + Clone + 'static,
    items: Vec<SelectItem>,
    disabled: impl Fn() -> bool + 'static,
    change: impl Fn(String) + 'static,
) -> View {
    let title = title.into();
    let caption = value.clone();
    let titles = items
        .iter()
        .map(|item| (item.value.clone(), item.title.clone()))
        .collect::<Vec<_>>();
    view()
        .min_w(px(0.0))
        .gap(px(4.0))
        .child(label(title.clone(), 11.0, 620, palette.muted))
        .child(
            select_control(palette)
                .accessibility_label(title)
                .items(items)
                .value(move || SelectValue::from(value()))
                .disabled(disabled)
                .trigger(select_trigger(palette, SelectAppearance::Form, move || {
                    let current = caption();
                    titles
                        .iter()
                        .find(|(value, _)| value.as_ref() == current)
                        .map_or_else(|| SharedString::from(current), |(_, label)| label.clone())
                }))
                .on_change(move |selected: &Option<SharedString>| {
                    if let Some(selected) = selected {
                        change(selected.to_string());
                    }
                }),
        )
}
