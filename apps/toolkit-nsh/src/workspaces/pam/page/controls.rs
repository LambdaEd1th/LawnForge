use nsh_base::{SelectItem, SelectValue, SwitchElement, input, switch};
use nsh_core::prelude::*;

use crate::ui::{
    Palette, label,
    select::{SelectAppearance, select_control, select_trigger},
};

pub(super) fn styled_switch(palette: Palette, title: String) -> SwitchElement {
    switch()
        .accessibility_label(title.clone())
        // Switch places the track before its content; the PAM controls show
        // the label first without moving the thumb's direction inside it.
        .flex_row_reverse()
        .items_center()
        .justify_center()
        .cursor(Cursor::Pointer)
        .active(|style| style.opacity(0.75))
        .h(px(28.0))
        .px(px(7.0))
        .gap(px(5.0))
        .rounded(px(20.0))
        .border_1()
        .border_color(rgb(palette.border))
        .bg(rgb(palette.control))
        .track_class(format!(
            "bg-[#{:06x}] checked:bg-[#{:06x}]",
            palette.border, palette.accent
        ))
        .track_style(|style| {
            style
                .w(px(28.0))
                .h(px(16.0))
                .rounded(px(8.0))
                .p(px(2.0))
                .flex_row()
        })
        .thumb_class("checked:ml-[12px]")
        .thumb_style(|style| {
            style
                .w(px(12.0))
                .h(px(12.0))
                .rounded(px(6.0))
                .bg(rgb(0xffffff))
        })
        .child(label(title, 11.0, 550, palette.ink).number_of_lines(1))
}

pub(super) fn number_field(
    palette: Palette,
    title: impl Into<SharedString>,
    value: impl Fn() -> String + 'static,
    commit: impl Fn(&str) + 'static,
) -> Input {
    input()
        .value(value)
        .label(title.into())
        .w(px(48.0))
        .h(px(32.0))
        .rounded(px(10.0))
        .px(px(6.0))
        .border_1()
        .border_color(rgb(palette.border))
        .bg(rgb(palette.card))
        .text_color(rgb(palette.ink))
        .text_size(px(11.0))
        .on_submit(commit)
}

pub(super) fn pam_select_field(palette: Palette, title: String, control: impl IntoElement) -> View {
    view()
        .min_w(px(0.0))
        .gap(px(3.0))
        .child(label(title, 11.0, 600, palette.muted))
        .child(control)
}

pub(super) fn pam_select(
    palette: Palette,
    title: String,
    id: &'static str,
    items: Memo<Vec<SelectItem>>,
    selected: Memo<Option<SharedString>>,
    disabled: impl Fn() -> bool + 'static,
    change: impl Fn(&str) + 'static,
) -> impl IntoElement {
    select_control(palette)
        .accessibility_label(title)
        .items(move || items.get())
        .value(move || SelectValue::from(selected.get()))
        .disabled(disabled)
        .popup_style(|style| style.min_w(px(180.0)))
        .trigger(
            select_trigger(palette, SelectAppearance::Compact, move || {
                let value = selected.get();
                items.with(|items| {
                    items
                        .iter()
                        .find(|item| value.as_ref() == Some(&item.value))
                        .map_or_else(|| SharedString::from("—"), |item| item.title.clone())
                })
            })
            .test_id(id)
            .h(px(32.0))
            // Leave room for values such as 0.25x in the 65px speed control.
            .gap(px(4.0)),
        )
        .on_change(move |value: &Option<SharedString>| {
            if let Some(value) = value.as_deref() {
                change(value);
            }
        })
}

/// Keep local text while typing, but commit a single document edit on Enter
/// or leaving the field. History stays document-based instead of per-key.
pub(super) fn inspector_input(
    palette: Palette,
    title: impl Into<SharedString>,
    value: impl Fn() -> String + 'static,
    commit: impl Fn(&str) + 'static,
) -> Input {
    let draft = signal(None::<String>);
    let commit = stored(commit);
    let finish = move || {
        if let Some(text) = draft.get_untracked() {
            batch(|| {
                draft.set(None);
                commit.with(|commit| commit(&text));
            });
        }
    };
    input()
        .label(title.into())
        .value(move || draft.get().unwrap_or_else(&value))
        .on_change(move |text: &str| draft.set(Some(text.to_owned())))
        .on_submit(move |_: &str| finish())
        .on_blur(finish)
        .min_w(px(0.0))
        .h(px(30.0))
        .px(px(6.0))
        .rounded(px(6.0))
        .border_1()
        .border_color(rgb(palette.border))
        .bg(rgb(palette.card))
        .text_color(rgb(palette.ink))
        .text_size(px(11.0))
}
