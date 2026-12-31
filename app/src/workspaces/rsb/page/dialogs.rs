use super::*;

pub(super) fn packet_file_dialog(tab: RsbTab, palette: Palette, draft: PacketFileDialog) -> Dialog {
    let folder = matches!(draft.target, RowSelection::Directory(_));
    let (title, accept) = match draft.mode {
        FileDialogMode::CreateDirectory => (
            nsh_core::t!("studio-folder-new"),
            nsh_core::t!("archive.create"),
        ),
        FileDialogMode::Rename if folder => (
            nsh_core::t!("rsb.rename-folder"),
            nsh_core::t!("rsb.confirm-rename"),
        ),
        FileDialogMode::Rename => (
            nsh_core::t!("rsb.rename-file"),
            nsh_core::t!("rsb.confirm-rename"),
        ),
        FileDialogMode::Delete if folder => (
            nsh_core::t!("rsb.delete-folder"),
            nsh_core::t!("rsb.confirm-delete"),
        ),
        FileDialogMode::Delete => (
            nsh_core::t!("rsb.delete-file"),
            nsh_core::t!("rsb.confirm-delete"),
        ),
    };
    let name_entry = draft.mode != FileDialogMode::Delete;
    dialog::dialog_layer(title.clone(), move || tab.dismiss_file_dialog()).child(
        dialog::panel(palette)
            .test_id("rsb-packet-file-dialog")
            .w_full()
            .max_w(px(450.0))
            .p(px(20.0))
            .gap(px(9.0))
            .child(label(title, 20.0, 600, palette.ink).role(AccessibilityRole::Header))
            .child(label(draft.path, 11.0, 530, palette.muted))
            .child(name_entry.then(|| {
                input_field(
                    palette,
                    if folder {
                        nsh_core::t!("archive.folder-name")
                    } else {
                        nsh_core::t!("rsb.filename")
                    },
                    tab.file_name,
                    || {},
                )
                .disabled(move || tab.busy())
            }))
            .child((!name_entry).then(|| {
                label(
                    if folder {
                        nsh_core::t!("rsb.delete-recursive")
                    } else {
                        nsh_core::t!("rsb.delete-hint")
                    },
                    12.0,
                    550,
                    palette.muted,
                )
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
                            move || tab.dismiss_file_dialog(),
                        )
                        .disabled(move || tab.busy()),
                    )
                    .child(
                        dialog::action(
                            palette,
                            accept,
                            if name_entry {
                                Action::Confirm
                            } else {
                                Action::Destructive
                            },
                            move || tab.apply_file_dialog(),
                        )
                        .disabled(move || {
                            tab.busy()
                                || name_entry && tab.file_name.with(|name| name.trim().is_empty())
                        }),
                    ),
            ),
    )
}

pub(super) fn discard_dialog(state: RsbWorkspace, tab: RsbTab, palette: Palette) -> Dialog {
    let name = tab
        .data
        .with_untracked(|data| data.document.display_name.clone());
    dialog::discard(
        palette,
        "rsb-discard",
        nsh_core::t!("common.unsaved"),
        nsh_core::t!("common.close-unsaved", name = name),
        nsh_core::t!("common.discard"),
        move || state.pending_close.set(None),
        move || state.close(tab),
    )
}

pub(super) fn save_review(
    state: RsbWorkspace,
    tab: RsbTab,
    palette: Palette,
    messages: &[String],
) -> Dialog {
    let title = nsh_core::t!("rsb-check-title");
    dialog::dialog_layer(title.clone(), move || tab.save_review.set(None)).child(
        dialog::panel(palette)
            .test_id("rsb-save-review")
            .w_full()
            .max_w(px(500.0))
            .max_h(percentage(0.8))
            .p(px(20.0))
            .gap(px(16.0))
            .child(label(title, 20.0, 600, palette.ink).role(AccessibilityRole::Header))
            .child(scroll().min_h(px(0.0)).flex_shrink(1.0).child(
                view().gap(px(10.0)).children(
                    messages.iter().cloned().map(|message| {
                        label(message, 14.0, 450, palette.muted).line_height(px(20.0))
                    }),
                ),
            ))
            .child(
                view()
                    .flex_row()
                    .justify_end()
                    .gap(px(8.0))
                    .child(dialog::action(
                        palette,
                        nsh_core::t!("studio-cancel"),
                        Action::Cancel,
                        move || tab.save_review.set(None),
                    ))
                    .child(dialog::action(
                        palette,
                        nsh_core::t!("rsb-check-save"),
                        Action::Confirm,
                        move || state.accept_save(tab),
                    )),
            ),
    )
}
