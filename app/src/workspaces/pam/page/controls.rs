use nsh_base::{SelectItem, SelectValue};
use nsh_core::prelude::*;

use super::super::workspace::{PamWorkspace, Property};
use crate::ui::{
    Palette,
    select::{SelectAppearance, select_control, select_trigger},
};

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
    inspector_input(palette, title, value, commit).w(px(54.0))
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
    crate::ui::form::property_input(palette)
        .px(px(8.0))
        .label(title.into())
        .value(move || draft.get().unwrap_or_else(&value))
        .on_change(move |text: &str| draft.set(Some(text.to_owned())))
        .on_submit(move |_: &str| finish())
        .on_blur(finish)
}

/// The inspector can switch between a dock and a sheet during an edit.
/// Store its pending value with the document, keyed by the exact property.
/// A document revision or sprite switch invalidates the draft at the source.
pub(super) fn property_input(
    state: PamWorkspace,
    field: impl Fn() -> Option<Property> + 'static,
    palette: Palette,
    title: impl Into<SharedString>,
    value: impl Fn() -> String + 'static,
    commit: impl Fn(&str) + 'static,
) -> Input {
    let target = computed(move || Some((state.active.get()?, field()?)));
    let draft = computed(move || {
        let (tab, key) = target.get()?;
        tab.property_draft.with(|draft| {
            draft
                .as_ref()
                .filter(|(field, _)| *field == key)
                .map(|(_, value)| value.clone())
        })
    });
    let commit = stored(commit);
    let finish = move || {
        if let Some((tab, _)) = target.get_untracked()
            && let Some(text) = draft.get_untracked()
        {
            batch(|| {
                tab.property_draft.set(None);
                commit.with(|commit| commit(&text));
            });
        }
    };
    crate::ui::form::property_input(palette)
        .px(px(8.0))
        .label(title.into())
        .value(move || draft.get().unwrap_or_else(&value))
        .on_change(move |text: &str| {
            if let Some((tab, field)) = target.get_untracked() {
                tab.property_draft.set(Some((field, text.to_owned())));
            }
        })
        .on_submit(move |_: &str| finish())
        .on_blur(finish)
}
