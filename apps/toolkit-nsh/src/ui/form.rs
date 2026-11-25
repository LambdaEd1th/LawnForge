use nsh_base::{SelectItem, SelectValue, input, select};
use nsh_core::prelude::*;

use super::{Palette, card, label};

pub(crate) fn input_field(
    palette: Palette,
    caption: &'static str,
    value: Signal<String>,
    changed: impl Fn() + 'static,
) -> Input {
    input()
        .placeholder(caption)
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
        .rounded(px(6.0))
        .border_1()
        .border_color(rgb(palette.border))
        .bg(rgb(palette.surface))
        .text_color(rgb(palette.ink))
        .text_size(px(12.0))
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
            select()
                .accessibility_label(title)
                .items(items)
                .value(move || SelectValue::from(value()))
                .disabled(disabled)
                .trigger(
                    card(palette, 8.0)
                        .min_w(px(0.0))
                        .h(px(33.0))
                        .px(px(8.0))
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .gap(px(6.0))
                        .bg(rgb(palette.surface))
                        .disabled_style(|style| style.opacity(0.50))
                        .child(dynamic(move || {
                            let current = caption();
                            let title = titles
                                .iter()
                                .find(|(value, _)| value.as_ref() == current)
                                .map_or_else(
                                    || SharedString::from(current),
                                    |(_, label)| label.clone(),
                                );
                            label(title, 11.0, 590, palette.ink).number_of_lines(1)
                        }))
                        .child(label("⌄", 13.0, 630, palette.muted)),
                )
                .on_change(move |selected: &Option<SharedString>| {
                    if let Some(selected) = selected {
                        change(selected.to_string());
                    }
                }),
        )
}
