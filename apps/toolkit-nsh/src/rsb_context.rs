use nsh_base::{
    ContextMenuElement, ContextMenuEvents, MenuItemElement, context_menu, menu_item, menu_separator,
};
use nsh_core::prelude::*;
use rsb_tool::{domain::RowSelection, preview::PreviewAsset};

use crate::{
    rsb_workspace::{FileDialogMode, RsbTab, RsgEditMode, packet_file_tool},
    ui::{Palette, label},
};

fn popup(tab: RsbTab, palette: Palette) -> ContextMenuElement {
    context_menu()
        .disabled(move || tab.busy())
        .popup_style(move |style| {
            style
                .min_w(px(168.0))
                .max_w(px(240.0))
                .p(px(6.0))
                .rounded(px(12.0))
                .border_1()
                .border_color(rgb(palette.border))
                .bg(rgb(palette.card))
                .shadow_md()
        })
}

fn item(palette: Palette, title: &'static str, select: impl Fn() + 'static) -> MenuItemElement {
    let ink = if title == "删除" {
        palette.error
    } else {
        palette.ink
    };
    menu_item()
        .accessibility_label(title)
        .on_select(select)
        .child(
            view()
                .h(px(32.0))
                .justify_center()
                .px(px(9.0))
                .rounded(px(7.0))
                .hover(move |style| style.bg(rgb(palette.accent_soft)))
                .child(label(title, 11.0, 600, ink)),
        )
}

fn separator(palette: Palette) -> impl IntoElement {
    menu_separator()
        .h(px(1.0))
        .mx(px(5.0))
        .my(px(3.0))
        .bg(rgb(palette.border))
}

fn create_or_import(
    menu: ContextMenuElement,
    tab: RsbTab,
    palette: Palette,
    directory: Vec<String>,
) -> ContextMenuElement {
    let parent = directory.clone();
    menu.child(item(palette, "新建文件夹", move || {
        tab.create_file_directory_at(parent.clone());
    }))
    .child(item(palette, "添加文件或纹理到此处", move || {
        tab.add_packet_files_at(directory.clone());
    }))
}

fn file_actions(path: &str, is_part1: bool) -> (Option<&'static str>, bool) {
    // A Part 0 entry has no RSG texture metadata, even if named `*.ptx`.
    let texture = is_part1
        && path
            .rsplit_once('.')
            .is_some_and(|(_, extension)| extension.eq_ignore_ascii_case("ptx"));
    (packet_file_tool(path).map(|(_, title)| title), texture)
}

pub(super) fn row(tab: RsbTab, palette: Palette, target: RowSelection, trigger: View) -> View {
    let (tool, texture) = match &target {
        RowSelection::File(index) => tab.packet.with_untracked(|packet| {
            packet
                .as_ref()
                .and_then(|packet| packet.files.get(*index))
                .map_or((None, false), |file| {
                    file_actions(&file.path, file.is_part1)
                })
        }),
        _ => (None, false),
    };
    let open = match &target {
        RowSelection::Packet(_) | RowSelection::Directory(_) => Some("打开"),
        RowSelection::File(_) => tool.or_else(|| texture.then_some("预览")),
    };
    let focused = target.clone();
    let delete_target = target.clone();
    let delete_disabled = move || !tab.can_delete_file_context(&delete_target);
    let menu = popup(tab, palette)
        .trigger(trigger)
        .on_open_change(move |event: &ContextMenuEvents| {
            if matches!(event, ContextMenuEvents::OpenChange(true, _)) {
                tab.select_file_context(Some(focused.clone()));
            }
        })
        .child(open.map(|title| {
            let target = target.clone();
            item(palette, title, move || {
                if tool.is_some() {
                    if let RowSelection::File(index) = &target
                        && let Some(packet) = tab.packet.get_untracked()
                    {
                        tab.open_packet_file(&packet, *index);
                    }
                } else {
                    tab.activate_file_row(target.clone());
                }
            })
        }));
    let menu = match target {
        RowSelection::Packet(_) => menu
            .child(item(palette, "替换 RSG", move || {
                tab.replace_selected_packet()
            }))
            .child(separator(palette))
            .child(item(palette, "重命名", move || {
                tab.open_rsg_dialog(RsgEditMode::Rename)
            }))
            .child(
                item(palette, "删除", move || {
                    tab.open_rsg_dialog(RsgEditMode::Remove)
                })
                .disabled(delete_disabled)
                .disabled_style(|style| style.opacity(0.35)),
            )
            .child(item(palette, "属性", move || {
                tab.open_rsg_dialog(RsgEditMode::Properties)
            })),
        RowSelection::Directory(path) => create_or_import(menu, tab, palette, path)
            .child(separator(palette))
            .child(item(palette, "重命名", move || {
                tab.open_file_dialog(FileDialogMode::Rename)
            }))
            .child(
                item(palette, "删除", move || {
                    tab.open_file_dialog(FileDialogMode::Delete)
                })
                .disabled(delete_disabled)
                .disabled_style(|style| style.opacity(0.35)),
            ),
        RowSelection::File(_) => menu
            .child(item(palette, "替换文件", move || {
                tab.replace_packet_file()
            }))
            .child(separator(palette))
            .child(item(palette, "重命名", move || {
                tab.open_file_dialog(FileDialogMode::Rename)
            }))
            .child(
                item(palette, "删除", move || {
                    tab.open_file_dialog(FileDialogMode::Delete)
                })
                .disabled(delete_disabled)
                .disabled_style(|style| style.opacity(0.35)),
            )
            .child(item(palette, "属性", move || tab.open_file_attributes())),
    };
    view().child(
        menu.child(separator(palette))
            .child(texture.then(|| item(palette, "导出为 PNG", move || tab.export_file_png())))
            .child(item(palette, "提取", move || {
                tab.extract_physical_selection()
            })),
    )
}

pub(super) fn packet_list(
    tab: RsbTab,
    palette: Palette,
    list: VirtualList,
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
    image_menu(
        tab,
        palette,
        trigger.focusable(true),
        || true,
        move || tab.copy_preview_image(asset.clone()),
        move || tab.export_file_png(),
    )
}

pub(super) fn image_menu(
    tab: RsbTab,
    palette: Palette,
    trigger: View,
    available: impl Fn() -> bool + 'static,
    copy: impl Fn() + 'static,
    export: impl Fn() + 'static,
) -> ContextMenuElement {
    popup(tab, palette)
        .disabled(move || tab.busy() || !available())
        .trigger(trigger)
        .child(item(palette, "复制图像", copy))
        .child(item(palette, "导出 PNG", export))
}
