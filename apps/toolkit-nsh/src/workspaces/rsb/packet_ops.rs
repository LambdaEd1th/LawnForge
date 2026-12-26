//! Packet operations occupy the archive's floating toolbar; validation errors
//! stay in the original edit dialog so the inputs can be corrected in place.

use nsh_base::SelectItem;
use nsh_core::prelude::*;
use rsb_tool::domain::RowSelection;

use super::{
    page::{rsb_toolbar_button, rsb_toolbar_divider},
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

const ADD: &str = "M5 12h14M12 5v14";
const FOLDER_ADD: &str = "M3 6h7l2 2h9v11H3V6Zm9 5v5m-2.5-2.5h5";
const FILE_ADD: &str = "M6 3h8l4 4v14H6V3Zm8 0v5h4m-6 2v7m-3-3.5h6";
const REPLACE: &str = "m7 7-3 3 3 3M4 10h11a5 5 0 0 1 0 10";
const RENAME: &str = "m4 20 4.5-1 10-10-3.5-3.5-10 10L4 20Zm9-12 3.5 3.5M4 4h7";
const PROPERTIES: &str = "M4 6h10m4 0h2M4 12h2m4 0h10M4 18h7m4 0h5M14 4v4M6 10v4m5 2v4";
const DELETE: &str = "M5 7h14M9 7V4h6v3m2 0-1 13H8L7 7m3 4v6m4-6v6";
const EXTRACT: &str = "M12 3v12m0 0 5-5-5 5-5-5M4 19h16";
const PNG: &str = "M4 5h16v14H4V5Zm0 11 5-5 4 4 3-3 4 4m-5-8h.01";

pub(super) fn drawer_actions(
    tab: RsbTab,
    palette: Palette,
    show: Signal<bool>,
    compact: bool,
) -> Vec<View> {
    let tool = |caption, title, glyph, id, enabled: fn(RsbTab) -> bool, run: fn(RsbTab)| {
        rsb_toolbar_button(palette, caption, title, glyph, move || {
            show.set(false);
            run(tab);
        })
        .test_id(id)
        .disabled(move || !enabled(tab))
    };
    let edit = |caption, title, glyph, id, mode| {
        rsb_toolbar_button(palette, caption, title, glyph, move || {
            show.set(false);
            tab.open_rsg_dialog(mode);
        })
        .disabled(move || tab.busy() || mode != RsgEditMode::Add && tab.selected_packet().is_none())
        .test_id(id)
    };
    let ready = |tab: RsbTab| !tab.busy();
    let in_packet = tab.packet.with(Option::is_some);
    let mut actions = vec![tool(
        "上一级",
        "工具栏上一级",
        "m5 15 7-7 7 7",
        "rsb-drawer-up",
        |tab| !tab.busy() && tab.packet.with(Option::is_some),
        RsbTab::up_file_directory,
    )];
    if in_packet {
        actions.extend([
            tool(
                "新建文件夹",
                "新建文件夹",
                FOLDER_ADD,
                "rsb-packet-new-folder",
                ready,
                |tab| tab.open_file_dialog(FileDialogMode::CreateDirectory),
            ),
            tool(
                "添加文件",
                "添加文件",
                FILE_ADD,
                "rsb-packet-add-files",
                ready,
                RsbTab::add_packet_files,
            ),
            tool(
                "替换内容",
                "替换文件",
                REPLACE,
                "rsb-packet-replace-file",
                RsbTab::can_edit_packet_file,
                RsbTab::replace_packet_file,
            ),
        ]);
    } else {
        actions.extend([
            edit(
                "添加 RSG",
                "添加 RSG",
                ADD,
                "rsb-add-packet",
                RsgEditMode::Add,
            ),
            tool(
                if tab.selected_packet().is_some() {
                    "替换 RSG"
                } else {
                    "替换内容"
                },
                "替换 RSG",
                REPLACE,
                "rsb-replace-packet",
                |tab| !tab.busy() && tab.selected_packet().is_some(),
                RsbTab::replace_selected_packet,
            ),
        ]);
    }
    if !compact {
        actions.push(rsb_toolbar_divider(palette));
    }
    actions.push(tool(
        "提取",
        "工具栏提取",
        EXTRACT,
        "rsb-packet-extract",
        |tab| !tab.busy() && tab.file_selection.with(Option::is_some),
        RsbTab::extract_physical_selection,
    ));
    if in_packet {
        actions.extend([
            tool(
                "重命名",
                "重命名",
                RENAME,
                "rsb-packet-rename-file",
                RsbTab::can_edit_file_item,
                |tab| tab.open_file_dialog(FileDialogMode::Rename),
            ),
            tool(
                "属性",
                "文件属性",
                PROPERTIES,
                "rsb-packet-edit-file-properties",
                RsbTab::can_edit_packet_file,
                RsbTab::open_file_attributes,
            ),
            tool(
                "删除",
                "删除",
                DELETE,
                "rsb-packet-delete-file",
                RsbTab::can_edit_file_item,
                |tab| tab.open_file_dialog(FileDialogMode::Delete),
            ),
        ]);
    } else {
        actions.extend([
            edit(
                "重命名",
                "重命名 RSG",
                RENAME,
                "rsb-rename-packet",
                RsgEditMode::Rename,
            ),
            edit(
                "属性",
                "RSG 属性",
                PROPERTIES,
                "rsb-edit-packet-properties",
                RsgEditMode::Properties,
            ),
            edit(
                "删除",
                "删除 RSG",
                DELETE,
                "rsb-delete-packet",
                RsgEditMode::Remove,
            ),
        ]);
    }
    actions.push(tool(
        "导出 PNG",
        "工具栏导出 PNG",
        PNG,
        "rsb-drawer-export-png",
        |tab| {
            !tab.busy()
                && tab.file_selection.with(|selection| match selection {
                    Some(RowSelection::File(index)) => tab.packet.with(|packet| {
                        packet
                            .as_ref()
                            .and_then(|packet| packet.files.get(*index))
                            .is_some_and(|file| {
                                file.path.rsplit_once('.').is_some_and(|(_, extension)| {
                                    extension.eq_ignore_ascii_case("ptx")
                                })
                            })
                    }),
                    _ => false,
                })
        },
        RsbTab::export_file_png,
    ));
    actions
}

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
