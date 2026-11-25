//! Packet operations occupy the archive's floating toolbar; validation errors
//! stay in the original edit dialog so the inputs can be corrected in place.

use nsh_base::SelectItem;
use nsh_core::prelude::*;

use super::{
    resources::resource_select,
    session::{FileDialogMode, RsbTab, RsgDialog, RsgEditMode},
};
use crate::ui::{
    Palette, card,
    controls::{action, primary},
    dialog::dialog_layer,
    form::input_field,
    label,
};

pub(super) fn drawer(tab: RsbTab, palette: Palette, show: Signal<bool>) -> View {
    view()
        .child(when(
            move || tab.packet.with(Option::is_some),
            move || file_tools(tab, palette, show),
        ))
        .child(when(
            move || !tab.packet.with(Option::is_some),
            move || {
                let edit = |title, id, mode| {
                    action(palette, title, move || {
                        show.set(false);
                        tab.open_rsg_dialog(mode);
                    })
                    .justify_start()
                    .disabled(move || {
                        tab.busy() || mode != RsgEditMode::Add && tab.selected_packet().is_none()
                    })
                    .test_id(id)
                };
                view()
                    .gap(px(6.0))
                    .child(edit("添加 RSG", "rsb-add-packet", RsgEditMode::Add))
                    .child(
                        action(palette, "替换 RSG", move || {
                            show.set(false);
                            tab.replace_selected_packet();
                        })
                        .justify_start()
                        .disabled(move || tab.busy() || tab.selected_packet().is_none())
                        .test_id("rsb-replace-packet"),
                    )
                    .child(edit("重命名 RSG", "rsb-rename-packet", RsgEditMode::Rename))
                    .child(edit(
                        "RSG 属性",
                        "rsb-edit-packet-properties",
                        RsgEditMode::Properties,
                    ))
                    .child(edit("删除 RSG", "rsb-delete-packet", RsgEditMode::Remove))
            },
        ))
}

fn file_tools(tab: RsbTab, palette: Palette, show: Signal<bool>) -> View {
    let tool = |title, id, enabled: fn(RsbTab) -> bool, run: fn(RsbTab)| {
        action(palette, title, move || {
            show.set(false);
            run(tab);
        })
        .justify_start()
        .test_id(id)
        .disabled(move || !enabled(tab))
    };
    let ready = |tab: RsbTab| !tab.busy();
    view()
        .gap(px(6.0))
        .child(tool(
            "新建文件夹",
            "rsb-packet-new-folder",
            ready,
            |tab| tab.open_file_dialog(FileDialogMode::CreateDirectory),
        ))
        .child(tool(
            "添加文件",
            "rsb-packet-add-files",
            ready,
            RsbTab::add_packet_files,
        ))
        .child(tool(
            "替换文件",
            "rsb-packet-replace-file",
            RsbTab::can_edit_packet_file,
            RsbTab::replace_packet_file,
        ))
        .child(tool(
            "提取",
            "rsb-packet-extract",
            RsbTab::can_edit_file_item,
            RsbTab::extract_physical_selection,
        ))
        .child(tool(
            "重命名",
            "rsb-packet-rename-file",
            RsbTab::can_edit_file_item,
            |tab| tab.open_file_dialog(FileDialogMode::Rename),
        ))
        .child(tool(
            "文件属性",
            "rsb-packet-edit-file-properties",
            RsbTab::can_edit_packet_file,
            RsbTab::open_file_attributes,
        ))
        .child(tool(
            "删除",
            "rsb-packet-delete-file",
            RsbTab::can_edit_file_item,
            |tab| tab.open_file_dialog(FileDialogMode::Delete),
        ))
}

pub(super) fn dialog(tab: RsbTab, palette: Palette, draft: RsgDialog) -> Modal {
    let mode = draft.mode;
    let (title, confirm) = match mode {
        RsgEditMode::Add => ("添加 RSG", "创建"),
        RsgEditMode::Rename => ("重命名 RSG", "应用"),
        RsgEditMode::Properties => ("RSG 属性", "应用"),
        RsgEditMode::Remove => ("删除 RSG", "确认删除"),
    };
    let remove = mode == RsgEditMode::Remove;
    let compression = matches!(mode, RsgEditMode::Add | RsgEditMode::Properties);
    dialog_layer(title, move || tab.dismiss_rsg_dialog()).child(
        card(palette, 16.0)
            .test_id("rsb-packet-edit-dialog")
            .w_full()
            .max_w(px(450.0))
            .p(px(17.0))
            .gap(px(10.0))
            .child(label(title, 16.0, 710, palette.ink))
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
            .child(view().flex_row().justify_end().gap(px(7.0))
                .child(action(palette, "取消", move || tab.dismiss_rsg_dialog()).disabled(move || tab.busy()))
                .child(primary(palette, confirm, move || tab.apply_rsg_dialog()).disabled(move || {
                    tab.busy() || !remove && tab.file_name.with(|name| name.trim().is_empty())
                }))),
    )
}
