mod folders;
mod inspector;

pub(super) use folders::tree;
pub(super) use inspector::{inspector, properties_dialog};

use std::{collections::BTreeMap, sync::Arc};

use nsh_base::{SelectItem, TreeEntry, TreeItem, popover, tree as nsh_tree};
use nsh_core::{
    element::linked_signal,
    overlay::{Align, Placement},
    prelude::*,
    t,
};
use rsb_tool::{
    archive::domain::{
        ArchiveChannelOrderMode as Mode, PacketRecord, RowSelection, file_kind, format_bytes,
    },
    archive::editing::{
        packet_record, packet_record_ref, visible_packet_count, visible_packet_records,
    },
    archive::view_model::{PacketTreeRow, PacketTreeSource},
    preview::{ArchiveChannelOrderInference as Inference, archive_channel_order_detection},
};

use super::{
    file_navigation::Visit,
    page::{ARCHIVE, FILE, FOLDER, LEFT, PACKAGE, PhysicalList, RIGHT},
    resources,
    session::{RsbTab, RsgEditMode},
    thumbnail,
};
use crate::ui::{
    CHEVRON_UP as UP, Palette, button, card,
    controls::icon_action,
    dialog::{self, Action},
    expressive::{self, Edge},
    file_menu, icon, label,
    list::live_rows,
    select::{SelectAppearance, select_trigger},
    studio, target_size, tree as directory_tree, workspace,
};
use crate::workspaces::archive_browser as browser;

const SEARCH: &str = "M16 10a6 6 0 1 1-12 0 6 6 0 0 1 12 0Zm-1.5 4.5L21 21";

pub(super) fn address(tab: RsbTab, palette: Palette, layout: super::page::BrowserLayout) -> View {
    view()
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .px(px(10.0))
        .pt(px(10.0))
        .flex_shrink_0()
        .test_id("rsb-file-address")
        .child(
            view()
                .flex_row()
                .gap(px(2.0))
                .flex_shrink_0()
                .child(
                    icon_action(palette, nsh_core::t!("rsb.back"), LEFT, move || {
                        tab.file_go(Visit::Back)
                    })
                    .test_id("rsb-file-back")
                    .disabled(move || {
                        tab.busy()
                            || !tab
                                .file_history
                                .with(|history| history.destination(Visit::Back).is_some())
                    }),
                )
                .child(
                    icon_action(palette, nsh_core::t!("rsb.forward"), RIGHT, move || {
                        tab.file_go(Visit::Forward)
                    })
                    .test_id("rsb-file-forward")
                    .disabled(move || {
                        tab.busy()
                            || !tab
                                .file_history
                                .with(|history| history.destination(Visit::Forward).is_some())
                    }),
                )
                .child(
                    icon_action(palette, nsh_core::t!("rsb.up"), UP, move || {
                        tab.up_file_directory()
                    })
                    .test_id("rsb-file-up")
                    .disabled(move || tab.busy() || !tab.packet.with(Option::is_some)),
                ),
        )
        .child(
            scroll()
                .horizontal()
                .flex_1()
                .min_w(px(0.0))
                .h(px(40.0))
                .bg(rgb(palette.control))
                .rounded(px(12.0))
                .role(AccessibilityRole::Navigation)
                .label(nsh_core::t!("rsb.location"))
                .test_id("rsb-file-path")
                .child(dynamic(move || {
                    let archive = tab.data.with(|data| data.document.display_name.clone());
                    let mut trail = view()
                        .flex_row()
                        .items_center()
                        .gap(px(4.0))
                        .h_full()
                        .px(px(10.0))
                        .child(
                            crumb(palette, archive, Some(ARCHIVE), move || {
                                tab.open_archive_root()
                            })
                            .test_id("rsb-file-archive-root"),
                        );
                    if let Some(packet) = tab.packet.get() {
                        let index = packet.record.index;
                        trail = trail.child(icon(RIGHT, palette.faint, 10.0)).child(crumb(
                            palette,
                            packet.record.info.name.clone(),
                            Some(PACKAGE),
                            move || tab.open_packet(index),
                        ));
                        let parts = tab.packet_dir.get();
                        for (index, name) in parts.iter().enumerate() {
                            let path = parts[..=index].to_vec();
                            trail = trail.child(icon(RIGHT, palette.faint, 10.0)).child(crumb(
                                palette,
                                name.clone(),
                                None,
                                move || tab.open_file_directory(path.clone()),
                            ));
                        }
                    }
                    trail
                })),
        )
        .child(layout.folders.then(|| {
            search_box(
                tab,
                palette,
                move || {
                    if layout.width.get() > 1220.0 {
                        230.0
                    } else {
                        166.0
                    }
                },
                element_ref(),
            )
        }))
        .child((!layout.folders).then(|| {
            compact_search(
                tab,
                palette,
                layout.width,
                studio::icon_action(palette, nsh_core::t!("archive-search-here"), SEARCH, || {})
                    .test_id("rsb-file-search-open")
                    .style_when(
                        move || !tab.packet_query.with(String::is_empty),
                        move |s| s.bg(rgb(palette.accent)),
                    ),
            )
        }))
}

fn search_box(
    tab: RsbTab,
    palette: Palette,
    width: impl Fn() -> f32 + 'static,
    focus: ElementRef,
) -> View {
    browser::search(
        palette,
        nsh_core::t!("archive-search-here"),
        tab.packet_query,
        move || tab.refilter_files(),
        focus,
        |field| field.test_id("rsb-file-search"),
    )
    .w(move || px(width()))
}

fn compact_search(
    tab: RsbTab,
    palette: Palette,
    host_width: Memo<f32>,
    trigger: View,
) -> impl IntoElement {
    let focus = element_ref();
    popover()
        .placement(Placement::Bottom)
        .align(Align::End)
        .offset(px(6.0))
        .margin(px(8.0))
        .trigger(trigger)
        .child(search_box(
            tab,
            palette,
            move || (host_width.get() - 30.0).clamp(130.0, 280.0),
            focus,
        ))
        .on_open(move || focus.focus())
}

fn crumb(
    palette: Palette,
    name: String,
    glyph: Option<&'static str>,
    click: impl Fn() + 'static,
) -> View {
    button(name.clone(), click)
        .focusable(true)
        .px(px(6.0))
        .h(px(30.0))
        .min_w(px(0.0))
        .gap(px(9.0))
        .rounded(px(7.0))
        .hover(move |s| s.bg(rgb(palette.accent_soft)))
        .child(glyph.map(|glyph| icon(glyph, palette.accent_text, 15.0)))
        .child(label(name, 11.0, 700, palette.muted).number_of_lines(1))
}

pub(super) fn browser_action(
    palette: Palette,
    title: impl Into<SharedString>,
    color: u32,
    weight: u16,
    run: impl Fn() + 'static,
) -> View {
    let title = title.into();
    button(title.clone(), run)
        .h(px(36.0))
        .px(px(10.0))
        .rounded_full()
        .bg(rgb(palette.control))
        .flex_shrink_0()
        .focusable(true)
        .hover(move |s| s.bg(rgb(palette.accent_soft)))
        .disabled_style(|s| s.opacity(0.36))
        .child(label(title, 12.0, weight, color).number_of_lines(1))
}

const DETAILS: &str = "M4 6h10m4 0h2M4 12h2m4 0h10M4 18h7m4 0h5M14 4v4M6 10v4m5 2v4";

fn file_action(
    palette: Palette,
    narrow: bool,
    title: impl Into<SharedString>,
    glyph: &'static str,
    run: impl Fn() + 'static,
) -> View {
    if narrow {
        let title = title.into();
        icon_action(palette, title.clone(), glyph, run)
            .size(px(target_size(34.0)))
            .bg(rgb(palette.control))
            .tooltip(crate::ui::tooltip(title))
    } else {
        browser_action(palette, title, palette.muted, 720, run).h(px(target_size(36.0)))
    }
}

pub(super) fn toolbar(
    choices: PhysicalList,
    palette: Palette,
    show_details: bool,
    narrow: bool,
) -> View {
    let tab = choices.selection;
    const FILTERS: [(&str, &str); 4] = [
        ("all", "rsb.all"),
        ("packet", "rsb.packet"),
        ("directory", "archive-folder"),
        ("file", "desk-file"),
    ];

    view()
        .min_h(px(52.0))
        .flex_shrink_0()
        .items_center()
        .flex_row()
        .px(px(10.0))
        .py(px(7.0))
        .gap(px(6.0))
        .when(narrow && !is_desktop(), |v| v.px(px(6.0)).gap(px(2.0)))
        .test_id("rsb-file-toolbar")
        .child(
            resources::resource_select(
                palette,
                nsh_core::t!("rsb.type-filter"),
                tab.file_kind,
                FILTERS
                    .into_iter()
                    .map(|(value, title)| SelectItem::new(value, nsh_core::t!(title)))
                    .collect(),
                move || tab.refilter_files(),
            )
            .trigger(
                select_trigger(palette, SelectAppearance::Form, move || {
                    tab.file_kind.with(|kind| {
                        if narrow && kind == "all" {
                            return nsh_core::t!("tools-all").into();
                        }
                        let key = FILTERS
                            .iter()
                            .find(|(value, _)| *value == kind.as_str())
                            .map_or("rsb.all", |(_, title)| *title);
                        nsh_core::t!(key).into()
                    })
                })
                .h(px(target_size(32.0)))
                .min_w(px(86.0))
                .flex_shrink_0()
                .when(narrow, |v| {
                    v.min_w(px(66.0)).flex_shrink_1().px(px(6.0)).gap(px(4.0))
                }),
            )
            .searchable(false)
            .test_id("rsb-file-kind"),
        )
        .child(choices.counter(palette, move || narrow))
        .child(view().flex_1().min_w(px(0.0)))
        .child(dynamic(move || {
            if tab.export_cancel.with(Option::is_some) {
                file_action(
                    palette,
                    narrow,
                    nsh_core::t!("rsb.cancel-extract"),
                    crate::ui::icons::CLOSE,
                    move || tab.cancel_export(),
                )
                .test_id("rsb-cancel-extraction")
            } else {
                file_action(
                    palette,
                    narrow,
                    nsh_core::t!("archive-extract"),
                    workspace::DOWNLOAD,
                    move || tab.extract_physical_selection(),
                )
                .test_id("rsb-extract-selected")
                .disabled(move || tab.busy() || tab.file_selection.with(|s| s.targets.is_empty()))
            }
        }))
        .child((!show_details).then(|| {
            when(
                move || tab.can_open_file_item(),
                move || {
                    file_action(
                        palette,
                        narrow,
                        nsh_core::t!("archive-open"),
                        workspace::OPEN_FOLDER,
                        move || {
                            if let Some(target) = tab.single_file_target() {
                                tab.activate_file_row(target);
                            }
                        },
                    )
                    .test_id("rsb-activate-selected")
                },
            )
        }))
        .child(when(
            move || !show_details || !tab.multiple_file_targets(),
            move || {
                file_action(
                    palette,
                    narrow,
                    nsh_core::t!("desk-properties"),
                    DETAILS,
                    move || {
                        if show_details && tab.selected_packet().is_some() {
                            tab.open_rsg_dialog(RsgEditMode::Properties);
                        } else if show_details && tab.can_edit_packet_file() {
                            tab.open_file_attributes();
                        } else {
                            tab.show_file_properties.set(true);
                        }
                    },
                )
                .test_id("rsb-show-file-properties")
                .disabled(move || {
                    tab.busy() || (show_details && tab.single_file_target().is_none())
                })
            },
        ))
}
