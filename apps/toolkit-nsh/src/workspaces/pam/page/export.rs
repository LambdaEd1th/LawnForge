use nsh_base::{SelectItem, SelectValue};
use pam_editor_core::ExportKind;

use super::{
    Palette, PamWorkspace,
    controls::{drawer_select_trigger, inspector_input},
    drawer, label, tr,
};
use crate::ui::select::select_control;
use nsh_core::prelude::*;
use pam_tool::model::Locale;

mod progress;
pub(super) use progress::progress;

const FRAME_IMAGE: &str = "M4 4h16v16H4ZM4 16l5-5 4 4 3-3 4 4M15 8h.01";
const ANIMATION: &str = "M3 5h18v14H3ZM7 5v14M17 5v14M3 9h4m-4 6h4m10-6h4m-4 6h4";
const DOCUMENT: &str = "M5 3h10l4 4v14H5ZM14 3v5h5M8 12h8m-8 4h8";

pub(super) fn controls(state: PamWorkspace, palette: Palette, locale: Locale) -> View {
    let has_tab = computed(move || state.active.get().is_some());
    let disabled = move || state.busy.get() || !has_tab.get();
    let action_for = move |format: &'static str, id: &'static str, kind, glyph: &'static str| {
        drawer::group_action(palette, format, glyph, move || {
            state.export_format(kind, locale)
        })
        .disabled(disabled)
        .test_id(id)
    };
    view()
        .gap(px(8.0))
        .child(drawer::group(
            palette,
            "pam-drawer-size",
            size_controls(state, palette, locale),
        ))
        .child(drawer::group(
            palette,
            "pam-drawer-export",
            view()
                .flex_row()
                .flex_wrap()
                .gap(px(6.0))
                .child(action_for(
                    "PNG",
                    "pam-export-png",
                    ExportKind::Png,
                    FRAME_IMAGE,
                ))
                .child(action_for(
                    "APNG",
                    "pam-export-apng",
                    ExportKind::Apng,
                    ANIMATION,
                ))
                .child(action_for(
                    "WebP",
                    "pam-export-webp",
                    ExportKind::Webp,
                    ANIMATION,
                )),
        ))
        .child(drawer::group(
            palette,
            "pam-drawer-convert",
            view()
                .flex_row()
                .flex_wrap()
                .gap(px(6.0))
                .child(action_for(
                    "JSON",
                    "pam-export-json",
                    ExportKind::Json,
                    DOCUMENT,
                ))
                .child(action_for(
                    "YAML",
                    "pam-export-yaml",
                    ExportKind::Yaml,
                    DOCUMENT,
                ))
                .child(action_for(
                    "TOML",
                    "pam-export-toml",
                    ExportKind::Toml,
                    DOCUMENT,
                ))
                .child(action_for(
                    "PAM",
                    "pam-export-pam",
                    ExportKind::Pam,
                    super::SAVE,
                )),
        ))
}

fn size_controls(state: PamWorkspace, palette: Palette, locale: Locale) -> View {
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
        view()
            .w(px(68.0))
            .min_w(px(44.0))
            .flex_shrink(1.0)
            .child(dynamic(move || {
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
                .test_id(id)
                .w_full()
                .h(px(40.0))
                .px(px(8.0))
                .rounded(px(12.0))
                .border_color(rgb(palette.faint))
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
        .child(label(tr(locale, "export_size"), 11.0, 400, palette.muted).flex_shrink_0())
        .child(dimension(0, "width", "pam-export-width"))
        .child(label("x", 10.0, 700, palette.faint).flex_shrink_0())
        .child(dimension(1, "height", "pam-export-height"))
        .child(
            view()
                // The number inputs can shrink first. Reserve the natural
                // width of the localized multiplier, including “Custom”.
                .min_w(px(45.0))
                .flex_shrink_0()
                .child(
                    select_control(palette)
                        .accessibility_label(tr(locale, "export_scale"))
                        .items(move || choices.get())
                        .value(move || SelectValue::from(selected.get()))
                        .placeholder(Some(SharedString::from(tr(locale, "custom"))))
                        .disabled(move || state.busy.get() || state.active.get().is_none())
                        .popup_style(|style| style.min_w(px(180.0)))
                        .trigger(drawer_select_trigger(palette, "pam-export-scale", scale))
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
