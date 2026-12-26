use nsh_base::{SelectItem, SelectValue, SwitchElement, input, switch};
use nsh_core::prelude::*;

use crate::ui::{Palette, card, icon, icon_with_stroke, label, select::select_control};

pub(super) fn styled_switch(palette: Palette, title: String) -> SwitchElement {
    let off: u32 = if palette.dark { 0x94a3b83d } else { 0x334f4c33 };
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
        .border_1()
        .border_color(rgb(palette.border).alpha(0.84))
        .bg(rgb(palette.control).alpha(0.72))
        .track_class(format!(
            "bg-[#{off:08x}] checked:bg-[#{:06x}]",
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
                .shadow([BoxShadow {
                    offset_y: px(2.0),
                    blur: px(6.0),
                    color: rgba(0x00000033).into(),
                    ..Default::default()
                }])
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
    let (id, speed) = match kind {
        SelectKind::Speed => ("pam-speed-select", true),
        SelectKind::Instance => ("pam-instance-select", false),
        SelectKind::Resource => ("pam-instance-resource", false),
    };
    let trigger = card(palette, 11.0)
        .test_id(id)
        .bg(rgb(palette.control))
        .px(px(10.0))
        .gap(px(7.0))
        .flex_row()
        .items_center()
        .cursor(Cursor::Pointer)
        .disabled_style(|s| s.cursor(Cursor::Default))
        .child(dynamic(move || {
            label(caption(), if speed { 11.0 } else { 10.0 }, 400, palette.ink)
                .line_height(px(if speed { 13.0 } else { 12.0 }))
                .when(!speed, |t| t.flex_1())
                .truncate()
        }))
        .child(icon_with_stroke("m6 9 6 6 6-6", palette.faint, 16.0, 2.0).flex_shrink_0());
    select_control(palette)
        .accessibility_label(title)
        .items(move || items.get())
        .value(move || SelectValue::from(selected.get()))
        .disabled(disabled)
        .popup_style(|style| style.min_w(px(180.0)))
        .trigger(trigger.h(px(32.0)))
        .on_change(move |value: &Option<SharedString>| {
            if let Some(value) = value.as_deref() {
                change(value);
            }
        })
}

/// The drawer lays out each field at the width of its current value, not
/// at the size of the playback/inspector controls. An empty picker keeps
/// just the caret; a long value can shrink only at the edge of the group.
pub(super) fn drawer_select(
    palette: Palette,
    title: String,
    id: &'static str,
    items: Memo<Vec<SelectItem>>,
    selected: Memo<Option<SharedString>>,
    disabled: impl Fn() -> bool + 'static,
    change: impl Fn(&str) + 'static,
) -> impl IntoElement {
    let caption = computed(move || {
        let current = selected.get();
        items.with(|options| {
            options
                .iter()
                .find(|item| current.as_ref() == Some(&item.value))
                .map_or_else(|| SharedString::from(""), |item| item.title.clone())
        })
    });
    select_control(palette)
        .accessibility_label(title)
        .items(move || items.get())
        .value(move || SelectValue::from(selected.get()))
        .disabled(disabled)
        .popup_style(|style| style.min_w(px(180.0)))
        .trigger(drawer_select_trigger(palette, id, move || caption.get()))
        .on_change(move |value: &Option<SharedString>| {
            if let Some(value) = value.as_deref() {
                change(value);
            }
        })
}

pub(super) fn drawer_select_trigger(
    palette: Palette,
    id: &'static str,
    caption: impl Fn() -> SharedString + 'static,
) -> View {
    card(palette, 16.0)
        .test_id(id)
        .h(px(32.0))
        .min_w(px(45.0))
        .max_w(percentage(1.0))
        .px(px(10.0))
        .gap(px(7.0))
        .rounded_full()
        .bg(rgb(palette.control))
        .flex_row()
        .items_center()
        .justify_between()
        .cursor(Cursor::Pointer)
        .hover(move |style| style.bg(rgb(palette.control_hover)))
        .disabled_style(|style| style.cursor(Cursor::Default))
        .child(dynamic(move || {
            label(caption(), 11.0, 650, palette.ink)
                .line_height(px(11.0))
                .flex_shrink(1.0)
                .truncate()
        }))
        .child(icon("m6 9 6 6 6-6", palette.muted, 16.0).flex_shrink_0())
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
