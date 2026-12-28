use nsh_base::{SelectItem, SelectValue};

use super::{
    Palette, PamWorkspace,
    controls::{inspector_input, scale_trigger},
    label, tr,
};
use crate::ui::select::select_control;
use nsh_core::prelude::*;
use pam_tool::model::Locale;

mod progress;
pub(super) use progress::progress;

pub(super) fn size_controls(state: PamWorkspace, palette: Palette, locale: Locale) -> View {
    let [width_id, height_id, scale_id] =
        ["pam-render-width", "pam-render-height", "pam-render-scale"];
    let choices = computed(move || {
        vec![
            SelectItem::new("custom", tr(locale, "custom")),
            SelectItem::new("1", "1x"),
            SelectItem::new("2", "2x"),
            SelectItem::new("3", "3x"),
            SelectItem::new("4", "4x"),
        ]
    });
    let selected = computed(move || {
        state.active.get().map(|tab| {
            tab.model.with(|model| {
                model.export_scale.map_or_else(
                    || SharedString::from("custom"),
                    |scale| SharedString::from(scale.to_string()),
                )
            })
        })
    });
    let dimension = move |axis: usize, key: &'static str, id: &'static str| {
        view().flex_1().min_w(px(44.0)).child(dynamic(move || {
            let tab = state.active.get();
            inspector_input(
                palette,
                tr(locale, key),
                move || {
                    tab.map_or_else(
                        || "0".into(),
                        |tab| tab.model.with(|model| model.export_size[axis].to_string()),
                    )
                },
                move |text| {
                    if let Some(tab) = tab
                        && let Ok(value) = text.trim().parse::<u32>()
                    {
                        state.set_export_dimension(tab, axis, value);
                    }
                },
            )
            .when(cfg!(target_os = "macos"), super::controls::focus_panel)
            .test_id(id)
            .w_full()
            .h(px(40.0))
            .px(px(8.0))
            .rounded(px(12.0))
            .bg(rgb(palette.tool_surface()))
            .border_color(rgb(palette.border))
            .keyboard_type(KeyboardType::Number)
            .disabled(move || state.busy.get() || tab.is_none())
            .disabled_style(|style| style.cursor(Cursor::Default))
        }))
    };
    let scale = move || {
        selected.with(|current| {
            choices.with(|choices| {
                choices
                    .iter()
                    .find(|item| current.as_ref() == Some(&item.value))
                    .map_or_else(
                        || SharedString::from(tr(locale, "custom")),
                        |item| item.title.clone(),
                    )
            })
        })
    };
    view()
        .flex_row()
        .min_w(px(0.0))
        .items_center()
        .gap(px(5.0))
        .h(px(40.0))
        .child(dimension(0, "width", width_id))
        .child(label("×", 15.0, 540, palette.muted).flex_shrink_0())
        .child(dimension(1, "height", height_id))
        .child(
            view()
                // The number inputs can shrink first. Reserve the natural
                // width of the localized multiplier, including “Custom”.
                .min_w(px(74.0))
                .flex_shrink_0()
                .child(
                    select_control(palette)
                        .accessibility_label(tr(locale, "export_scale"))
                        .items(move || choices.get())
                        .value(move || SelectValue::from(selected.get()))
                        .placeholder(Some(SharedString::from(tr(locale, "custom"))))
                        .disabled(move || state.busy.get() || state.active.get().is_none())
                        .popup_style(|style| style.min_w(px(180.0)))
                        .trigger(scale_trigger(palette, scale_id, scale))
                        .on_change(move |value: &Option<SharedString>| {
                            if let Some(key) = value.as_deref()
                                && let Some(tab) = state.active.get_untracked()
                            {
                                state.set_export_scale(tab, key.parse().ok());
                            }
                        }),
                ),
        )
}
