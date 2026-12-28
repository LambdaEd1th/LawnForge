use nsh_base::{SelectItem, SelectValue, input};
use nsh_core::prelude::*;

use super::{
    Palette, label,
    select::{SelectAppearance, select_control, select_trigger},
};

pub(crate) fn input_field(
    palette: Palette,
    caption: impl Into<String>,
    value: Signal<String>,
    changed: impl Fn() + 'static,
) -> Input {
    let caption = caption.into();
    input()
        .placeholder(caption.clone())
        .label(caption)
        .value(move || value.get())
        .on_change(move |text: &str| {
            batch(|| {
                value.set(text.to_owned());
                changed();
            });
        })
        .h(px(32.0))
        .min_w(px(0.0))
        .px(px(9.0))
        .rounded(px(11.0))
        .border_1()
        .border_color(rgb(palette.border))
        .bg(rgb(palette.surface))
        .focus(move |s| s.border_color(rgb(palette.accent_text)))
        .text_color(rgb(palette.ink))
        .text_size(px(13.0))
}

pub(crate) fn select_field(
    palette: Palette,
    title: &'static str,
    value: impl Fn() -> String + Clone + 'static,
    items: Vec<SelectItem>,
    change: impl Fn(String) + 'static,
) -> View {
    select_field_with_disabled(palette, title, value, items, || false, change)
}

pub(crate) fn select_field_with_disabled(
    palette: Palette,
    title: &'static str,
    value: impl Fn() -> String + Clone + 'static,
    items: Vec<SelectItem>,
    disabled: impl Fn() -> bool + 'static,
    change: impl Fn(String) + 'static,
) -> View {
    let caption = value.clone();
    let titles = items
        .iter()
        .map(|item| (item.value.clone(), item.title.clone()))
        .collect::<Vec<_>>();
    view()
        .min_w(px(0.0))
        .gap(px(4.0))
        .child(label(title, 11.0, 620, palette.muted))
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
