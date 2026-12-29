//! Packet edit dialog. Keep validation errors beside the editable inputs.

use nsh_base::SelectItem;
use nsh_core::prelude::*;

use super::{
    resources::resource_select,
    session::{RsbTab, RsgDialog, RsgEditMode},
};
use crate::ui::{
    Palette,
    dialog::{self, Action},
    form::input_field,
    label,
};

pub(super) fn dialog(tab: RsbTab, palette: Palette, draft: RsgDialog) -> Dialog {
    let mode = draft.mode;
    let (title, confirm) = match mode {
        RsgEditMode::Add => (nsh_core::t!("rsb.add-rsg"), nsh_core::t!("archive.create")),
        RsgEditMode::Rename => (nsh_core::t!("rsb.rename-rsg"), nsh_core::t!("common.apply")),
        RsgEditMode::Properties => (nsh_core::t!("rsb.properties"), nsh_core::t!("common.apply")),
        RsgEditMode::Remove => (
            nsh_core::t!("rsb.remove-rsg"),
            nsh_core::t!("rsb.confirm-delete"),
        ),
    };
    let remove = mode == RsgEditMode::Remove;
    let compression = matches!(mode, RsgEditMode::Add | RsgEditMode::Properties);
    dialog::dialog_layer(title.clone(), move || tab.dismiss_rsg_dialog()).child(
        dialog::panel(palette)
            .test_id("rsb-packet-edit-dialog")
            .w_full()
            .max_w(px(450.0))
            .p(px(20.0))
            .gap(px(10.0))
            .child(label(title, 20.0, 600, palette.ink).role(AccessibilityRole::Header))
            .child((!remove).then(|| {
                let field = if mode == RsgEditMode::Rename {
                    nsh_core::t!("archive.new-name")
                } else {
                    nsh_core::t!("rsb.rsg-name")
                };
                view()
                    .gap(px(4.0))
                    .child(label(field.clone(), 11.0, 610, palette.muted))
                    .child(
                        input_field(palette, field, tab.file_name, || {})
                            .disabled(move || tab.busy()),
                    )
            }))
            .child(compression.then(|| {
                let choices = [
                    ("0", "Raw"),
                    ("1", "Part 1 · zlib"),
                    ("2", "Part 0 · zlib"),
                    ("3", "Part 0 + Part 1 · zlib"),
                ];
                view()
                    .gap(px(4.0))
                    .child(label(
                        nsh_core::t!("rsb.compression"),
                        11.0,
                        610,
                        palette.muted,
                    ))
                    .child(
                        resource_select(
                            palette,
                            nsh_core::t!("rsb.compression"),
                            tab.rsg_compression,
                            choices
                                .into_iter()
                                .filter(|(flags, _)| {
                                    mode != RsgEditMode::Add || matches!(*flags, "0" | "2")
                                })
                                .map(|(flags, name)| SelectItem::new(flags, name))
                                .collect(),
                            || {},
                        )
                        .searchable(false)
                        .test_id("rsb-packet-compression"),
                    )
            }))
            .child(remove.then(|| {
                view()
                    .gap(px(6.0))
                    .child(label(
                        nsh_core::t!("rsb.remove", name = draft.name),
                        13.0,
                        650,
                        palette.ink,
                    ))
                    .child(label(
                        if draft.textures > 0 {
                            nsh_core::t!("rsb.remove-ptx", count = draft.textures)
                        } else {
                            nsh_core::t!("rsb.remove-on-save")
                        },
                        11.0,
                        550,
                        palette.muted,
                    ))
            }))
            .child(dynamic(move || {
                tab.file_error.get().map(|error| {
                    view().role(AccessibilityRole::Alert).child(label(
                        error,
                        11.0,
                        620,
                        palette.error,
                    ))
                })
            }))
            .child(
                view()
                    .flex_row()
                    .justify_end()
                    .gap(px(8.0))
                    .child(
                        dialog::action(
                            palette,
                            nsh_core::t!("studio-cancel"),
                            Action::Cancel,
                            move || tab.dismiss_rsg_dialog(),
                        )
                        .disabled(move || tab.busy()),
                    )
                    .child(
                        dialog::action(
                            palette,
                            confirm,
                            if remove {
                                Action::Destructive
                            } else {
                                Action::Confirm
                            },
                            move || tab.apply_rsg_dialog(),
                        )
                        .disabled(move || {
                            tab.busy()
                                || !remove && tab.file_name.with(|name| name.trim().is_empty())
                        }),
                    ),
            ),
    )
}

pub(super) fn delete_selected(tab: RsbTab, palette: Palette, prompt: String) -> Dialog {
    let title = nsh_core::t!("archive-delete-selected");
    let cancel = move || tab.dismiss_physical_deletion();
    dialog::dialog_layer(SharedString::from(title.clone()), cancel).child(
        dialog::panel(palette)
            .test_id("rsb-delete-selected-dialog")
            .w_full()
            .max_w(px(450.0))
            .p(px(20.0))
            .gap(px(12.0))
            .child(label(title, 20.0, 600, palette.ink).role(AccessibilityRole::Header))
            .child(label(prompt, 13.0, 550, palette.ink))
            .child(label(
                nsh_core::t!("rsb-delete-manifest-note"),
                12.0,
                500,
                palette.muted,
            ))
            .child(dynamic(move || {
                tab.file_error.get().map(|error| {
                    view().role(AccessibilityRole::Alert).child(label(
                        error,
                        12.0,
                        620,
                        palette.error,
                    ))
                })
            }))
            .child(
                view()
                    .flex_row()
                    .justify_end()
                    .gap(px(8.0))
                    .child(
                        dialog::action(
                            palette,
                            nsh_core::t!("studio-cancel"),
                            Action::Cancel,
                            cancel,
                        )
                        .disabled(move || tab.busy()),
                    )
                    .child(
                        dialog::action(
                            palette,
                            nsh_core::t!("archive-delete"),
                            Action::Destructive,
                            move || tab.apply_physical_deletion(),
                        )
                        .disabled(move || tab.busy()),
                    ),
            ),
    )
}
