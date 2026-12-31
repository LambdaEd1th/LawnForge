use lawnforge_archive::preview::PreviewAsset;
use nsh_base::{ContextMenuElement, ContextMenuEvents};
use nsh_core::prelude::*;
use rsb_tool::archive::domain::RowSelection;

use super::session::{FileDialogMode, RsbTab, RsgEditMode, packet_action};
use crate::ui::{
    Palette,
    file_menu::{self, divider as separator, item},
    workspace,
};
use crate::workspaces::archive_browser::entry;

fn popup(tab: RsbTab, palette: Palette) -> ContextMenuElement {
    file_menu::context(palette).disabled(move || tab.busy())
}

fn create_or_import(
    menu: ContextMenuElement,
    tab: RsbTab,
    palette: Palette,
    directory: Vec<String>,
) -> ContextMenuElement {
    let parent = directory.clone();
    menu.child(
        item(
            palette,
            nsh_core::t!("studio-folder-new"),
            file_menu::FOLDER_ADD,
            move || {
                tab.create_file_directory_at(parent.clone());
            },
        )
        .disabled(move || tab.multiple_file_targets()),
    )
    .child(
        item(
            palette,
            nsh_core::t!("rsb.add-here"),
            file_menu::ADD,
            move || {
                tab.add_packet_files_at(directory.clone());
            },
        )
        .disabled(move || tab.multiple_file_targets()),
    )
}

pub(super) fn row(tab: RsbTab, palette: Palette, target: RowSelection, trigger: View) -> View {
    let (action, texture) = match &target {
        RowSelection::Packet(_) | RowSelection::Directory(_) => (None, false),
        RowSelection::File(index) => tab.packet.with_untracked(|packet| {
            packet
                .as_ref()
                .and_then(|packet| packet.files.get(*index))
                .map_or((None, false), |file| {
                    let hint = packet_action(file);
                    (
                        Some(hint),
                        file.is_part1 && hint == lawnforge_handoff::EntryAction::Image,
                    )
                })
        }),
    };
    let focused = target.clone();
    let multiple = move || tab.multiple_file_targets();
    let delete_target = target.clone();
    let delete_disabled = move || !tab.can_delete_file_context(&delete_target);
    let menu =
        popup(tab, palette)
            .trigger(trigger)
            .on_open_change(move |event: &ContextMenuEvents| {
                if matches!(event, ContextMenuEvents::OpenChange(true, _)) {
                    tab.select_file_context(Some(focused.clone()));
                }
            });
    let open = target.clone();
    let menu = if let Some(hint) = action {
        entry::menu(menu, palette, hint, multiple, move |mode| {
            tab.activate_file_as(open.clone(), mode)
        })
    } else if matches!(target, RowSelection::File(_)) {
        menu
    } else {
        menu.child(
            item(
                palette,
                nsh_core::t!("archive-open"),
                workspace::OPEN_FOLDER,
                move || tab.activate_file_row(open.clone()),
            )
            .disabled(multiple),
        )
    };
    let delete = move || {
        if multiple() {
            tab.ask_delete_selection();
        } else if tab.selected_packet().is_some() {
            tab.open_rsg_dialog(RsgEditMode::Remove);
        } else {
            tab.open_file_dialog(FileDialogMode::Delete);
        }
    };
    let menu = match target {
        RowSelection::Packet(_) => menu
            .child(
                item(
                    palette,
                    nsh_core::t!("rsb.replace-packet"),
                    file_menu::REPLACE,
                    move || tab.replace_selected_packet(),
                )
                .disabled(multiple),
            )
            .child(separator(palette))
            .child(
                item(
                    palette,
                    nsh_core::t!("archive-rename"),
                    file_menu::EDIT,
                    move || tab.open_rsg_dialog(RsgEditMode::Rename),
                )
                .disabled(multiple),
            )
            .child(
                file_menu::remove(palette, nsh_core::t!("archive-delete"), delete)
                    .disabled(delete_disabled),
            )
            .child(
                item(
                    palette,
                    nsh_core::t!("desk-properties"),
                    workspace::SETTINGS,
                    move || tab.open_rsg_dialog(RsgEditMode::Properties),
                )
                .disabled(multiple),
            ),
        RowSelection::Directory(path) => create_or_import(menu, tab, palette, path)
            .child(separator(palette))
            .child(
                item(
                    palette,
                    nsh_core::t!("archive-rename"),
                    file_menu::EDIT,
                    move || tab.open_file_dialog(FileDialogMode::Rename),
                )
                .disabled(move || !tab.can_edit_file_item()),
            )
            .child(
                file_menu::remove(palette, nsh_core::t!("archive-delete"), delete)
                    .disabled(delete_disabled),
            ),
        RowSelection::File(_) => menu
            .child(
                item(
                    palette,
                    nsh_core::t!("rsb.replace-file"),
                    file_menu::REPLACE,
                    move || tab.replace_packet_file(),
                )
                .disabled(move || !tab.can_edit_packet_file()),
            )
            .child(separator(palette))
            .child(
                item(
                    palette,
                    nsh_core::t!("archive-rename"),
                    file_menu::EDIT,
                    move || tab.open_file_dialog(FileDialogMode::Rename),
                )
                .disabled(move || !tab.can_edit_file_item()),
            )
            .child(
                file_menu::remove(palette, nsh_core::t!("archive-delete"), delete)
                    .disabled(delete_disabled),
            )
            .child(
                item(
                    palette,
                    nsh_core::t!("desk-properties"),
                    workspace::SETTINGS,
                    move || tab.open_file_attributes(),
                )
                .disabled(multiple),
            ),
    };
    view().child(
        menu.child(separator(palette))
            .child(texture.then(|| {
                item(
                    palette,
                    nsh_core::t!("rsb.export-png"),
                    workspace::DOWNLOAD,
                    move || tab.export_file_png(),
                )
                .disabled(multiple)
            }))
            .child(item(
                palette,
                nsh_core::t!("archive-extract"),
                workspace::DOWNLOAD,
                move || tab.extract_physical_selection(),
            )),
    )
}

pub(super) fn packet_list(
    tab: RsbTab,
    palette: Palette,
    list: List,
    rows_height: impl Fn() -> f32 + Copy + 'static,
) -> View {
    let viewport_height = signal(0.0_f32);
    let blank_height = move || (viewport_height.get() - rows_height()).max(0.0);
    let directory = tab.packet_dir.get_untracked();
    view()
        .flex_1()
        .min_h(px(0.0))
        .relative()
        .on_layout(move |bounds: &Bounds<Points>| viewport_height.set(bounds.size.height.0))
        .child(list)
        // A separate hit surface: a context trigger around the whole list
        // would also observe the row's held finger and open a second menu.
        .child(when(
            move || blank_height() > 0.5,
            move || {
                create_or_import(
                    popup(tab, palette)
                        .absolute()
                        .bottom_0()
                        .left_0()
                        .right_0()
                        .h(move || px(blank_height()))
                        .trigger(view().w_full().h_full().test_id("rsb-packet-blank"))
                        .on_open_change(move |event: &ContextMenuEvents| {
                            if matches!(event, ContextMenuEvents::OpenChange(true, _)) {
                                tab.clear_file_selection();
                            }
                        }),
                    tab,
                    palette,
                    directory.clone(),
                )
            },
        ))
}

pub(super) fn preview(
    tab: RsbTab,
    palette: Palette,
    asset: PreviewAsset,
    trigger: View,
) -> ContextMenuElement {
    crate::workspaces::archive_browser::preview::image_menu(
        tab.viewer,
        palette,
        trigger.focusable(true),
        move || tab.viewer.copy_preview_image(asset.clone()),
        move || tab.export_file_png(),
    )
}
