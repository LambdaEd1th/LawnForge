use nsh_base::{SelectItem, SelectValue, SwitchElement, input, switch};
use nsh_core::prelude::*;

use crate::ui::{
    Palette, label, mix,
    select::{SelectAppearance, select_control, select_trigger},
};

pub(super) fn styled_switch(palette: Palette, title: String) -> SwitchElement {
    let off = mix(palette.control, palette.muted, 64);
    switch()
        .accessibility_label(title.clone())
        // Switch places the track before its content; the PAM controls show
        // the label first without moving the thumb's direction inside it.
        .flex_row_reverse()
        .items_center()
        .justify_center()
        .cursor(Cursor::Pointer)
        .h(px(28.0))
        .pl(px(8.0))
        .pr(px(5.0))
        .gap(px(6.0))
        .rounded_full()
        .bg(rgb(palette.control))
        .hover(move |s| s.bg(rgb(palette.control_hover)))
        .track_class(format!(
            "bg-[#{off:06x}] checked:bg-[#{:06x}]",
            palette.accent
        ))
        .track_style(|s| {
            s.w(px(30.0))
                .h(px(18.0))
                .rounded_full()
                .p(px(3.0))
                .transition_colors()
                .duration(160.0)
                .style_when(reduce_motion, |s| s.transition_none())
        })
        .thumb_class("checked:translate-x-[12px]")
        .thumb_style(|s| {
            s.size(px(12.0))
                .rounded_full()
                .bg(rgb(0xffffff))
                .transition_transform()
                .duration(180.0)
                .ease_bezier(0.38, 1.21, 0.22, 1.0)
                .style_when(reduce_motion, |s| s.transition_none())
        })
        .child(
            label(title, 11.0, 700, palette.ink)
                .line_height(px(13.0))
                .number_of_lines(1),
        )
}

/// AppKit gives a popover its own panel. After a switch or a picker closes,
/// clicking an input must give the panel keyboard focus as well as start editing.
pub(super) fn focus_panel(input: Input) -> Input {
    let field = element_ref();
    input.element_ref(&field).on_press(move || field.focus())
}

pub(super) fn number_field(
    palette: Palette,
    title: impl Into<SharedString>,
    value: impl Fn() -> String + 'static,
    commit: impl Fn(&str) + 'static,
) -> Input {
    inspector_input(palette, title, value, commit)
        .w(px(54.0))
        .h(px(40.0))
        .rounded(px(12.0))
        .border_color(rgb(palette.faint))
        .px(px(8.0))
}

pub(super) enum SelectKind {
    Speed,
    Instance,
    Resource,
    Layer(&'static str),
}

pub(super) fn pam_select(
    palette: Palette,
    title: String,
    kind: SelectKind,
    items: Memo<Vec<SelectItem>>,
    selected: Memo<Option<SharedString>>,
    disabled: impl Fn() -> bool + 'static,
    change: impl Fn(&str) + 'static,
) -> impl IntoElement {
    let caption = move || {
        let value = selected.get();
        items.with(|items| {
            items
                .iter()
                .find(|item| value.as_ref() == Some(&item.value))
                .map_or_else(|| SharedString::from("—"), |item| item.title.clone())
        })
    };
    let id = match kind {
        SelectKind::Speed => "pam-speed-select",
        SelectKind::Instance => "pam-instance-select",
        SelectKind::Layer(id) => id,
        SelectKind::Resource => "pam-instance-resource",
    };
    let trigger = select_trigger(palette, SelectAppearance::Form, caption).test_id(id);
    select_control(palette)
        .accessibility_label(title)
        .items(move || items.get())
        .value(move || SelectValue::from(selected.get()))
        .disabled(disabled)
        .popup_style(|style| style.min_w(px(180.0)))
        .trigger(trigger)
        .on_change(move |value: &Option<SharedString>| {
            if let Some(value) = value.as_deref() {
                change(value);
            }
        })
}

pub(super) fn scale_trigger(
    palette: Palette,
    id: &'static str,
    caption: impl Fn() -> SharedString + 'static,
) -> View {
    select_trigger(palette, SelectAppearance::Form, caption)
        .test_id(id)
        .h(px(40.0))
        .rounded(px(12.0))
        .min_w(px(74.0))
        .max_w(percentage(1.0))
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
