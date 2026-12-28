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
        RsgEditMode::Add => ("添加 RSG", "创建"),
        RsgEditMode::Rename => ("重命名 RSG", "应用"),
        RsgEditMode::Properties => ("RSG 属性", "应用"),
        RsgEditMode::Remove => ("删除 RSG", "确认删除"),
    };
    let remove = mode == RsgEditMode::Remove;
    let compression = matches!(mode, RsgEditMode::Add | RsgEditMode::Properties);
    dialog::dialog_layer(title, move || tab.dismiss_rsg_dialog()).child(
        dialog::panel(palette)
            .test_id("rsb-packet-edit-dialog")
            .w_full()
            .max_w(px(450.0))
            .p(px(20.0))
            .gap(px(10.0))
            .child(label(title, 20.0, 600, palette.ink).role(AccessibilityRole::Header))
            .child((!remove).then(|| {
                let field = if mode == RsgEditMode::Rename { "新名称" } else { "RSG 名称" };
                view().gap(px(4.0))
                    .child(label(field, 11.0, 610, palette.muted))
                    .child(input_field(palette, field, tab.file_name, || {}).disabled(move || tab.busy()))
            }))
            .child(compression.then(|| {
                let choices = [
                    ("0", "Raw"), ("1", "Part 1 · zlib"), ("2", "Part 0 · zlib"), ("3", "Part 0 + Part 1 · zlib"),
                ];
                view().gap(px(4.0))
                    .child(label("压缩方式", 11.0, 610, palette.muted))
                    .child(resource_select(palette, "压缩方式", tab.rsg_compression, choices.into_iter()
                        .filter(|(flags, _)| mode != RsgEditMode::Add || matches!(*flags, "0" | "2"))
                        .map(|(flags, name)| SelectItem::new(flags, name)).collect(), || {})
                        .searchable(false)
                        .test_id("rsb-packet-compression"))
            }))
            .child(remove.then(|| {
                view().gap(px(6.0))
                    .child(label(format!("确定删除“{}”吗？", draft.name), 13.0, 650, palette.ink))
                    .child(label(if draft.textures > 0 {
                        format!("保存后将移除此包及其 {} 个 PTX，并重排后续纹理序号。资源清单定义不会一并删除。", draft.textures)
                    } else {
                        "删除会在保存归档时生效。资源清单定义不会一并删除。".to_string()
                    }, 11.0, 550, palette.muted))
            }))
            .child(dynamic(move || tab.file_error.get().map(|error| {
                view().role(AccessibilityRole::Alert).child(label(error, 11.0, 620, palette.error))
            })))
            .child(view().flex_row().justify_end().gap(px(8.0))
                .child(dialog::action(palette, "取消", Action::Cancel, move || tab.dismiss_rsg_dialog()).disabled(move || tab.busy()))
                .child(dialog::action(palette, confirm, if remove { Action::Destructive } else { Action::Confirm }, move || tab.apply_rsg_dialog()).disabled(move || {
                    tab.busy() || !remove && tab.file_name.with(|name| name.trim().is_empty())
                }))),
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
