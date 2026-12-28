//! The tab strip has one export action with a choice of formats.
use nsh_base::{MenuEvent, menu, menu_item};
use nsh_core::prelude::*;

use super::{ManifestFormat, Palette, Workspace, label};
use crate::ui::{commands as bar, expressive, icon_with_stroke, mix, workspace::document_shadow};

const MANIFEST: &str = "M14 2H6a2 2 0 0 0-2 2v16h16V8l-6-6Zm0 0v6h6M8 13h8M8 17h6";
const CODE: &str = "m8 9-3 3 3 3m8-6 3 3-3 3m-2-9-4 18";

pub(super) fn formats(state: Workspace, palette: Palette) -> impl IntoElement {
    menu()
        .backdrop_style(|s| s.bg(crate::ui::dialog::scrim()))
        .flex_shrink_0()
        .open(move || Some(state.export_menu.get()))
        .on_open_change(move |event: &MenuEvent| {
            if let MenuEvent::OpenChange(open, _) = *event {
                state.export_menu.set(open);
            }
        })
        .trigger(
            bar::command(
                palette,
                "newton-quick-export",
                nsh_core::t!("desk-export"),
                bar::DOWNLOAD,
                bar::Action::Primary,
                || {},
            )
            .disabled(move || state.io.busy.get())
            .child(when(
                || window().width.0 >= 660.0,
                move || expressive::arrow(Palette::ON_ACCENT, move || state.export_menu.get()),
            )),
        )
        .align(Align::End)
        .offset(px(8.0))
        .margin(px(12.0))
        .popup_style(move |style| {
            style
                .w(px(276.0))
                .p(px(8.0))
                .rounded(px(22.0))
                .bg(rgb(palette.tool_surface()))
                .shadow(document_shadow(palette.dark))
        })
        .child(
            view()
                .gap(px(2.0))
                .role(AccessibilityRole::Group)
                .label(nsh_core::t!("studio-export-as"))
                .test_id("newton-export-menu")
                .child(
                    view()
                        .h(px(36.0))
                        .flex_row()
                        .items_center()
                        .px(px(10.0))
                        .gap(px(8.0))
                        .child(icon_with_stroke(
                            bar::DOWNLOAD,
                            palette.accent_text,
                            18.0,
                            1.9,
                        ))
                        .child(
                            label(nsh_core::t!("studio-export-as"), 15.0, 650, palette.ink)
                                .role(AccessibilityRole::Header)
                                .truncate(),
                        ),
                )
                .children(ManifestFormat::ALL.map(|format| export_item(state, palette, format))),
        )
}

fn export_item(state: Workspace, palette: Palette, format: ManifestFormat) -> impl IntoElement {
    let binary = format == ManifestFormat::Newton;
    let description = match format {
        ManifestFormat::Newton => nsh_core::t!("newton-format-binary"),
        ManifestFormat::Json => nsh_core::t!("newton-format-json"),
        ManifestFormat::Yaml => nsh_core::t!("newton-format-yaml"),
        ManifestFormat::Toml => nsh_core::t!("newton-format-toml"),
    };
    let hover = mix(palette.accent_soft, palette.accent, 12);
    menu_item()
        .accessibility_label(format.label())
        .accessibility_description(description.clone())
        .on_select(move || {
            if let Some(tab) = state.active.get_untracked() {
                state.export(tab, format);
            }
        })
        .flex_row()
        .items_center()
        .cursor(Cursor::Pointer)
        .active(|style| style.opacity(0.75))
        .h(px(52.0))
        .px(px(10.0))
        .gap(px(10.0))
        .justify_start()
        .rounded_t(px(if binary { 16.0 } else { 4.0 }))
        .rounded_b(px(if format == ManifestFormat::Toml {
            16.0
        } else {
            4.0
        }))
        .bg(rgb(if binary {
            palette.accent_soft
        } else {
            palette.control
        }))
        .hover(move |style| style.bg(rgb(hover)))
        .focus(move |style| style.bg(rgb(hover)))
        .child(
            view()
                .test_id("newton-export-format-mark")
                .size(px(34.0))
                .flex_shrink_0()
                .rounded(px(if binary { 17.0 } else { 12.0 }))
                .bg(rgb(if binary {
                    palette.accent
                } else {
                    palette.tool_surface()
                }))
                .items_center()
                .justify_center()
                .child(icon_with_stroke(
                    if binary { MANIFEST } else { CODE },
                    if binary {
                        Palette::ON_ACCENT
                    } else {
                        palette.accent_text
                    },
                    18.0,
                    2.0,
                )),
        )
        .child(
            view()
                .min_w(px(0.0))
                .flex_1()
                .gap(px(2.0))
                .child(label(format.label(), 14.0, 660, palette.ink).line_height(px(17.0)))
                .child(
                    label(description, 12.0, 490, palette.muted)
                        .line_height(px(15.0))
                        .truncate(),
                ),
        )
}
