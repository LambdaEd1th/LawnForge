use nsh_base::SelectItem;
use pam_editor_core::ExportKind;

use super::{
    Palette, PamWorkspace, X, action, button,
    controls::{inspector_input, pam_select},
    icon, label, tr,
};
use nsh_core::prelude::*;
use pam_tool::model::Locale;

const FRAME_IMAGE: &str = "M4 4h16v16H4ZM4 16l5-5 4 4 3-3 4 4M15 8h.01";
const ANIMATION: &str = "M3 5h18v14H3ZM7 5v14M17 5v14M3 9h4m-4 6h4m10-6h4m-4 6h4";
const DOCUMENT: &str = "M5 3h10l4 4v14H5ZM14 3v5h5M8 12h8m-8 4h8";

pub(super) fn controls(state: PamWorkspace, palette: Palette, locale: Locale) -> View {
    let has_tab = computed(move || state.active.get().is_some());
    let disabled = move || state.busy.get() || !has_tab.get();
    let action_for = move |format: &'static str, id: &'static str, kind, glyph: &'static str| {
        action(palette, format, glyph, false, false, move || {
            state.export_format(kind, locale)
        })
        .disabled(disabled)
        .test_id(id)
    };
    view()
        .gap(px(7.0))
        .child(size_controls(state, palette, locale))
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap(px(5.0))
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
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap(px(5.0))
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
        )
        .child(cancel(state, palette, locale, "pam-export-cancel-drawer"))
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
        dynamic(move || {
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
            .w(px(57.0))
            .disabled(move || state.busy.get() || tab.is_none())
        })
    };
    view()
        .gap(px(4.0))
        .child(label(tr(locale, "export_size"), 11.0, 600, palette.muted))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(5.0))
                .child(dimension(0, "width", "pam-export-width"))
                .child(label("×", 11.0, 550, palette.muted))
                .child(dimension(1, "height", "pam-export-height"))
                .child(view().min_w(px(80.0)).child(pam_select(
                    palette,
                    tr(locale, "export_scale"),
                    "pam-export-scale",
                    choices,
                    selected,
                    move || state.busy.get() || state.active.get().is_none(),
                    move |key| {
                        if let Some(tab) = state.active.get_untracked() {
                            state.set_export_scale(tab, key.parse().ok());
                        }
                    },
                ))),
        )
}

pub(super) fn cancel(
    state: PamWorkspace,
    palette: Palette,
    locale: Locale,
    id: &'static str,
) -> impl IntoElement {
    when(
        move || state.can_cancel_export(),
        move || {
            let title = tr(locale, "cancel");
            button(title.clone(), move || state.cancel_export())
                .test_id(id)
                .focusable(true)
                .flex_shrink_0()
                .h(px(22.0))
                .px(px(6.0))
                .rounded(px(6.0))
                .bg(rgb(palette.control))
                .child(icon(X, palette.muted, 12.0))
                .child(label(title, 10.0, 650, palette.ink))
        },
    )
}
