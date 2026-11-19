use std::sync::Arc;

use nsh_base::{SelectItem, input};
use nsh_core::{keymap::Keystroke, prelude::*};
use rsb_tool::{
    domain::{BrowserItem, PacketDocument, RowSelection, file_kind, format_bytes},
    view_model::{
        ArchiveRowFilter, ArchiveRowSource, BrowserSort, BrowserSortKey, PacketItemSource,
    },
};

use crate::{
    rsb_context, rsb_file_panes, rsb_packet_ops, rsb_resources, rsb_texture_dialog,
    rsb_workspace::{
        ArchiveSnapshot, FileDialogMode, PacketFileDialog, RsbImagePreview, RsbTab, RsbWorkspace,
        RsgEditMode, packet_file_tool,
    },
    ui::{Palette, button, card, icon, label},
};

pub(super) const ARCHIVE: &str = "M4 7h16v13H4V7Zm-1-3h18v3H3V4Zm6 7h6";
pub(super) const FOLDER: &str = "M3 7V5h7l2 2h9v12H3V7Z";
pub(super) const FILE: &str = "M6 3h8l4 4v14H6V3Zm8 0v5h4";
pub(super) const UP: &str = "m5 15 7-7 7 7";
pub(super) const LEFT: &str = "m14 6-6 6 6 6";
pub(super) const RIGHT: &str = "m10 6 6 6-6 6";
pub(super) const PACKAGE: &str = "m12 3 8 4.5v9L12 21l-8-4.5v-9L12 3Zm-8 4.5 8 4.5 8-4.5M12 12v9";
const CLOSE: &str = "M6 6l12 12M18 6 6 18";
const PLUS: &str = "M12 5v14M5 12h14";

pub(crate) fn rsb_page(state: RsbWorkspace, palette: Palette, width: f32) -> View {
    #[cfg(target_arch = "wasm32")]
    watch_drops(state);
    let narrow = width <= 700.0;
    let page = view()
        .test_id("rsb-workspace")
        .flex_1()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .mx(px(if narrow { 0.0 } else { -12.0 }))
        .px(px(if narrow { 8.0 } else { 22.0 }))
        .pb(px(10.0))
        .gap(px(7.0))
        .capture_keys(KeyCapture::keys(
            [
                "ctrl+s",
                "cmd+s",
                "ctrl+shift+s",
                "cmd+shift+s",
                "ctrl+o",
                "cmd+o",
            ]
            .into_iter()
            .filter_map(|binding| Keystroke::parse_with(binding, false).ok()),
        ))
        .on_key_down(move |event: &KeyEvent| {
            if (event.modifiers.cmd || event.modifiers.ctrl) && !event.modifiers.alt {
                match event.key.as_str() {
                    "o" | "O" => state.choose(),
                    "s" | "S" => {
                        if let Some(tab) = state.active.get_untracked() {
                            state.save(tab, event.modifiers.shift);
                        }
                    }
                    _ => {}
                }
            }
        })
        .child(archive_tabs(state, palette, width))
        .child(
            card(palette, 18.0)
                .flex_1()
                .min_h(px(0.0))
                .overflow_hidden()
                .child(dynamic(move || match state.active.get() {
                    Some(tab) if state.explorer.get() => {
                        rsb_resources::explorer(state, tab, palette, width)
                    }
                    Some(tab) => file_browser(state, tab, palette, width),
                    None => empty_stage(state, palette),
                }))
                .child(when(
                    move || {
                        state.active.get().is_some()
                            || state.opening.get() > 0
                            || state.notice.with(Option::is_some)
                    },
                    move || status_bar(state, palette),
                ))
                .child(when(
                    move || state.drag_over.get(),
                    move || {
                        view()
                            .absolute()
                            .inset_0()
                            .p(px(16.0))
                            .items_center()
                            .justify_center()
                            .bg(rgba((palette.background << 8) | 0xe9))
                            .pointer_events(PointerEvents::None)
                            .child(icon(ARCHIVE, palette.accent_text, 40.0))
                            .child(label("释放以打开 RSB 归档", 16.0, 700, palette.ink))
                    },
                )),
        )
        .child(
            state
                .drawer
                .overlay(palette, width, move || drawer_content(state, palette)),
        )
        .child(dynamic(move || {
            state
                .pending_close
                .get()
                .map(|tab| discard_dialog(state, tab, palette))
        }))
        .child(dynamic(move || {
            let tab = state.active.get()?;
            Some(preview_dialog(tab, palette, tab.preview.get()?))
        }))
        .child(dynamic(move || {
            let tab = state.active.get()?;
            tab.file_dialog
                .get()
                .map(|draft| packet_file_dialog(tab, palette, draft))
        }))
        .child(dynamic(move || {
            let tab = state.active.get()?;
            tab.rsg_dialog
                .get()
                .map(|draft| rsb_packet_ops::dialog(tab, palette, draft))
        }))
        .child(dynamic(move || {
            let tab = state.active.get()?;
            tab.import_dialog.with(|draft| {
                draft
                    .as_ref()
                    .map(|draft| rsb_texture_dialog::import_dialog(tab, palette, draft))
            })
        }))
        .child(dynamic(move || {
            let tab = state.active.get()?;
            tab.attributes_dialog
                .get()
                .map(|draft| rsb_texture_dialog::attributes_dialog(tab, palette, draft))
        }))
        .child(dynamic(move || {
            let tab = state.active.get()?;
            (tab.show_file_properties.get() && !state.explorer.get())
                .then(|| rsb_file_panes::properties_dialog(tab, palette))
        }))
        .child(dynamic(move || {
            let tab = state.active.get()?;
            let mode = computed(move || {
                tab.draft
                    .with(|draft| draft.as_ref().map(|draft| draft.mode))
            });
            Some(dynamic(move || {
                mode.get()
                    .map(|mode| rsb_resources::editor(tab, palette, mode))
            }))
        }));
    #[cfg(not(target_arch = "wasm32"))]
    let page = page
        .on_file_drag_enter(move || state.drag_over.set(true))
        .on_file_drag_leave(move || state.drag_over.set(false))
        .on_file_drop(move |event: &FileDropEvent| state.drop_native(event));
    page
}

#[cfg(target_arch = "wasm32")]
fn watch_drops(state: RsbWorkspace) {
    use crate::browser_files::{FileDrag, drops};
    use futures_util::StreamExt;

    if let Ok(mut incoming) = drops("[data-testid='rsb-workspace']", false) {
        drop(spawn(async move {
            while let Some(event) = incoming.next().await {
                match event {
                    FileDrag::Hovered(hovered) => state.drag_over.set(hovered),
                    FileDrag::Dropped(files) => state.open(files.files),
                }
            }
        }));
    }
}

fn archive_tabs(state: RsbWorkspace, palette: Palette, width: f32) -> View {
    view()
        .h(px(36.0))
        .flex_shrink_0()
        .border_b_1()
        .border_color(rgb(palette.border))
        .child(
            scroll()
                .horizontal()
                .h_full()
                .w_full()
                .role(AccessibilityRole::Tablist)
                .label("RSB 归档")
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(5.0))
                        .child(each(
                            state.tabs,
                            |tab| tab.id,
                            move |tab, _| {
                                let tab = tab.get_untracked();
                                let name = move || {
                                    tab.data.with(|data| data.document.display_name.clone())
                                };
                                let active = move || state.active.get() == Some(tab);
                                card(palette, 9.0)
                                    .w(px((width * 0.20).clamp(132.0, 235.0)))
                                    .h(px(31.0))
                                    .flex_shrink_0()
                                    .flex_row()
                                    .items_center()
                                    .px(px(6.0))
                                    .bg(move || {
                                        rgb(if active() {
                                            palette.control_hover
                                        } else {
                                            palette.control
                                        })
                                    })
                                    .child(
                                        button("RSB", move || state.activate(tab))
                                            .role(AccessibilityRole::Tab)
                                            .label(move || SharedString::from(name()))
                                            .test_id("rsb-tab")
                                            .flex_1()
                                            .min_w(px(0.0))
                                            .h_full()
                                            .justify_start()
                                            .px(px(4.0))
                                            .focusable(true)
                                            .child(icon(ARCHIVE, palette.accent_text, 13.0))
                                            .child(dynamic(move || {
                                                label(name(), 12.0, 620, palette.ink)
                                                    .number_of_lines(1)
                                            }))
                                            .child(when(
                                                move || tab.data.with(ArchiveSnapshot::dirty),
                                                move || {
                                                    view()
                                                        .w(px(6.0))
                                                        .h(px(6.0))
                                                        .rounded(px(3.0))
                                                        .test_id("rsb-unsaved")
                                                        .bg(rgb(palette.warning))
                                                },
                                            )),
                                    )
                                    .child(
                                        button("关闭归档", move || state.request_close(tab))
                                            .label(move || {
                                                SharedString::from(format!("关闭 {}", name()))
                                            })
                                            .disabled(move || tab.busy())
                                            .w(px(24.0))
                                            .h(px(29.0))
                                            .child(icon(CLOSE, palette.faint, 12.0)),
                                    )
                                    .child(when(active, move || {
                                        view()
                                            .absolute()
                                            .left(px(10.0))
                                            .right(px(10.0))
                                            .bottom(px(0.0))
                                            .h(px(2.0))
                                            .bg(rgb(palette.accent))
                                            .pointer_events(PointerEvents::None)
                                    }))
                            },
                        ))
                        .child(
                            button("打开新标签页", move || state.choose())
                                .test_id("rsb-new-tab")
                                .w(px(31.0))
                                .h(px(31.0))
                                .flex_shrink_0()
                                .focusable(true)
                                .child(icon(PLUS, palette.muted, 15.0)),
                        ),
                ),
        )
}

fn empty_stage(state: RsbWorkspace, palette: Palette) -> View {
    view()
        .flex_1()
        .min_h(px(0.0))
        .items_center()
        .justify_center()
        .gap(px(10.0))
        .p(px(16.0))
        .child(
            card(palette, 16.0)
                .w(px(64.0))
                .h(px(64.0))
                .items_center()
                .justify_center()
                .bg(rgb(palette.accent_soft))
                .child(icon(ARCHIVE, palette.accent_text, 30.0)),
        )
        .child(label("打开 RSB 归档", 18.0, 730, palette.ink).text_center())
        .child(
            label(
                "浏览 RSG 数据包、编辑文件与属性，并直接预览或导出 PTX 纹理。",
                12.0,
                530,
                palette.muted,
            )
            .text_center(),
        )
        .child(
            button("打开", move || state.choose())
                .h(px(36.0))
                .px(px(12.0))
                .rounded(px(12.0))
                .gap(px(7.0))
                .bg(rgb(palette.accent))
                .focusable(true)
                .child(icon(FOLDER, 0xffffff, 14.0))
                .child(label("打开", 12.0, 680, 0xffffff))
                .test_id("rsb-open")
                .mt(px(4.0)),
        )
        .child(view().flex_row().gap(px(6.0)).mt(px(5.0)).children(
            ["RSB", "RSG", "PTX", "RTON"].map(|name| {
                card(palette, 5.0)
                    .bg(rgb(palette.control))
                    .px(px(6.0))
                    .py(px(3.0))
                    .child(label(name, 10.0, 690, palette.faint))
            }),
        ))
}

fn status_bar(state: RsbWorkspace, palette: Palette) -> View {
    view()
        .h(px(30.0))
        .flex_shrink_0()
        .px(px(12.0))
        .flex_row()
        .items_center()
        .border_t_1()
        .border_color(rgb(palette.border))
        .test_id("rsb-status")
        .child(dynamic(move || {
            let active = state.active.get();
            let (message, error) = state
                .notice
                .get()
                .or_else(|| (state.opening.get() > 0).then(|| ("正在读取归档索引…".into(), false)))
                .or_else(|| {
                    active.and_then(|tab| {
                        tab.operation
                            .get()
                            .map(|work| (work.to_string(), false))
                            .or_else(|| tab.notice.get())
                    })
                })
                .unwrap_or_else(|| {
                    active.map_or_else(
                        || ("打开或拖入一个 RSB 归档".into(), false),
                        |tab| {
                            tab.data.with(|data| {
                                (
                                    format!(
                                        "{} · {}",
                                        data.document.display_name,
                                        format_bytes(data.document.byte_len)
                                    ),
                                    false,
                                )
                            })
                        },
                    )
                });
            view()
                .w_full()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .min_w(px(0.0))
                .child(
                    view()
                        .w(px(6.0))
                        .h(px(6.0))
                        .rounded(px(3.0))
                        .flex_shrink_0()
                        .bg(rgb(if error { palette.error } else { palette.accent })),
                )
                .child(
                    label(
                        message,
                        11.0,
                        530,
                        if error { palette.error } else { palette.muted },
                    )
                    .number_of_lines(1),
                )
        }))
}

pub(super) fn heading(
    palette: Palette,
    title: &'static str,
    description: String,
    narrow: bool,
    action: View,
) -> View {
    view()
        .h(px(56.0))
        .flex_shrink_0()
        .border_b_1()
        .border_color(rgb(palette.border))
        .px(px(if narrow { 9.0 } else { 16.0 }))
        .flex_row()
        .items_center()
        .justify_between()
        .gap(px(8.0))
        .child(
            view()
                .flex_row()
                .min_w(px(0.0))
                .items_center()
                .gap(px(9.0))
                .child(icon(ARCHIVE, palette.accent_text, 18.0))
                .child(label(title, 13.0, 720, palette.ink).number_of_lines(1))
                .child(
                    (!narrow)
                        .then(|| label(description, 11.0, 530, palette.muted).number_of_lines(1)),
                ),
        )
        .child(action)
}

fn file_browser(state: RsbWorkspace, tab: RsbTab, palette: Palette, width: f32) -> View {
    let narrow = width <= 730.0;
    let full = width > 1140.0;
    let show_details = width > 940.0;
    let version = tab.data.with_untracked(|data| data.document.header.version);
    view()
        .flex_1()
        .min_h(px(0.0))
        .min_w(px(0.0))
        .test_id("rsb-file-browser")
        .child(heading(
            palette,
            "文件浏览",
            format!("RSB v{version} · 物理文件结构"),
            narrow,
            action(palette, "资源管理器", move || {
                state.show_resources(true)
            })
            .test_id("rsb-show-resources"),
        ))
        .child(rsb_file_panes::address(tab, palette, narrow))
        .child(
            view()
                .h(px(38.0))
                .flex_shrink_0()
                .items_center()
                .flex_row()
                .px(px(10.0))
                .gap(px(6.0))
                .bg(rgb(palette.surface))
                .border_t_1()
                .border_color(rgb(palette.border))
                .child(
                    rsb_resources::resource_select(
                        palette,
                        "项目类型筛选",
                        tab.file_kind,
                        [
                            ("all", "全部项目"),
                            ("packet", "RSG 包"),
                            ("directory", "文件夹"),
                            ("file", "文件"),
                        ]
                        .into_iter()
                        .map(|(value, title)| SelectItem::new(value, title))
                        .collect(),
                        move || tab.refilter_files(),
                    )
                    .searchable(false)
                    .test_id("rsb-file-kind"),
                )
                .child(dynamic(move || {
                    let text = match tab.file_selection.get() {
                        Some(RowSelection::Packet(_)) => "已选择 RSG",
                        Some(RowSelection::Directory(_)) => "已选择文件夹",
                        Some(RowSelection::File(_)) => "已选择文件",
                        None => "未选择项目",
                    };
                    label(text, 11.0, 540, palette.muted)
                        .flex_1()
                        .number_of_lines(1)
                }))
                .child(
                    action(palette, "提取", move || tab.extract_physical_selection())
                        .test_id("rsb-extract-selected")
                        .disabled(move || tab.busy() || tab.file_selection.with(Option::is_none)),
                )
                .child(narrow.then(|| {
                    action(palette, "打开", move || {
                        if let Some(target) = tab.file_selection.get_untracked() {
                            tab.activate_file_row(target);
                        }
                    })
                    .test_id("rsb-activate-selected")
                    .disabled(move || !tab.can_open_file_item())
                }))
                .child(
                    action(palette, "属性", move || {
                        if show_details && tab.selected_packet().is_some() {
                            tab.open_rsg_dialog(RsgEditMode::Properties);
                        } else if show_details && tab.can_edit_packet_file() {
                            tab.open_file_attributes();
                        } else {
                            tab.show_file_properties.set(true);
                        }
                    })
                    .test_id("rsb-show-file-properties"),
                ),
        )
        .child(
            view()
                .flex_1()
                .min_h(px(0.0))
                .min_w(px(0.0))
                .flex_row()
                .border_t_1()
                .border_color(rgb(palette.border))
                .child(
                    (!narrow).then(|| {
                        rsb_file_panes::tree(tab, palette, if full { 220.0 } else { 190.0 })
                    }),
                )
                .child(
                    view()
                        .flex_1()
                        .min_h(px(0.0))
                        .min_w(px(0.0))
                        .child(dynamic(move || {
                            tab.file_route_revision.get();
                            match tab.packet.get() {
                                Some(packet) => packet_files(tab, palette, packet, narrow, full),
                                None => archive_packets(tab, palette, narrow, full),
                            }
                        })),
                )
                .child(show_details.then(|| {
                    rsb_file_panes::inspector(tab, palette)
                        .w(px(if full { 270.0 } else { 240.0 }))
                        .flex_shrink_0()
                        .border_l_1()
                        .border_color(rgb(palette.border))
                })),
        )
}

fn archive_packets(tab: RsbTab, palette: Palette, narrow: bool, full: bool) -> View {
    let rows = computed(move || {
        tab.data.with(|data| {
            ArchiveRowSource::new(&data.document, data.edits.clone(), data.removed.clone())
                .build_rows()
        })
    });
    let indices = computed(move || {
        if !tab
            .file_kind
            .with(|kind| matches!(kind.as_str(), "" | "all" | "packet"))
        {
            return Arc::new(Vec::new());
        }
        ArchiveRowFilter {
            rows: rows.get(),
            query: tab.packet_query.get(),
            sort: tab.packet_sort.get(),
        }
        .indices()
    });
    let located = tab.file_selection.with_untracked(|selection| {
        let Some(RowSelection::Packet(packet)) = selection else {
            return None;
        };
        rows.with_untracked(|rows| {
            indices.with_untracked(|indices| {
                indices
                    .iter()
                    .position(|index| rows[*index].index == *packet)
            })
        })
    });
    view()
        .flex_1()
        .min_h(px(0.0))
        .min_w(px(0.0))
        .child(file_table_header(tab, palette, narrow, full))
        .child(
            restore_file_list(
                tab,
                live_rows(
                    move || indices.with(|indices| indices.len()),
                    42.0,
                    move |position| {
                        let index = indices.with(|indices| indices.get(position).copied());
                        let Some(row) = index.and_then(|i| rows.with(|rows| rows.get(i).cloned()))
                        else {
                            return view();
                        };
                        let index = row.index;
                        let name = row.name.clone();
                        let target = RowSelection::Packet(index);
                        let trigger = physical_row(tab, palette, target.clone(), 42.0)
                            .test_id("rsb-packet-row")
                            .label(name.clone())
                            .child(
                                view()
                                    .flex_row()
                                    .flex_1()
                                    .items_center()
                                    .gap(px(9.0))
                                    .min_w(px(0.0))
                                    .h_full()
                                    .child(icon(
                                        PACKAGE,
                                        if row.error {
                                            palette.error
                                        } else {
                                            palette.accent_text
                                        },
                                        18.0,
                                    ))
                                    .child(
                                        view()
                                            .min_w(px(0.0))
                                            .child(
                                                label(row.name, 12.0, 630, palette.ink)
                                                    .number_of_lines(1),
                                            )
                                            .child(
                                                label(row.subtitle, 10.0, 510, palette.muted)
                                                    .number_of_lines(1),
                                            ),
                                    ),
                            )
                            .child((!narrow).then(|| column(palette, row.compression, 116.0)))
                            .child((!narrow).then(|| column(palette, row.unpacked_size, 92.0)))
                            .child(full.then(|| column(palette, row.stored_size, 74.0)))
                            .child(full.then(|| column(palette, row.ratio, 58.0)))
                            .child(
                                action(palette, "导出 RSG", move || {
                                    tab.export_packet(index, name.clone())
                                })
                                .w(px(77.0))
                                .disabled(move || tab.busy()),
                            );
                        rsb_context::row(tab, palette, target, Some("打开"), false, trigger)
                    },
                ),
                42.0,
                located,
            )
            .test_id("rsb-packets"),
        )
}

fn packet_files(
    tab: RsbTab,
    palette: Palette,
    packet: Arc<PacketDocument>,
    narrow: bool,
    full: bool,
) -> View {
    let items = computed({
        let packet = packet.clone();
        move || {
            let kind = tab.file_kind.get();
            PacketItemSource {
                index: Some(packet.directory_index.clone()),
                files: Some(packet.files.clone()),
                directory: tab.packet_dir.get(),
                virtual_directories: tab.virtual_dirs(packet.record.index),
                query: tab.packet_query.get(),
                sort: tab.packet_sort.get(),
            }
            .filtered_items(|item| {
                matches!(
                    (kind.as_str(), item),
                    ("" | "all", _)
                        | ("directory", BrowserItem::Directory { .. })
                        | ("file", BrowserItem::File { .. })
                )
            })
        }
    });
    let located = tab.file_selection.with_untracked(|selection| {
        items.with_untracked(|items| {
            items.iter().position(|item| match (item, selection) {
                (BrowserItem::File { file_index, .. }, Some(RowSelection::File(index))) => {
                    file_index == index
                }
                (BrowserItem::Directory { path, .. }, Some(RowSelection::Directory(directory))) => {
                    path == directory
                }
                _ => false,
            })
        })
    });
    view()
        .flex_1()
        .min_h(px(0.0))
        .min_w(px(0.0))
        .child(file_table_header(tab, palette, narrow, full))
        .child(rsb_context::packet_list(
            tab,
            palette,
            restore_file_list(
                tab,
                live_rows(
                    move || items.with(|items| items.len()),
                    40.0,
                    move |position| match items.with(|items| items.get(position).cloned()) {
                        Some(BrowserItem::Directory {
                            name,
                            path,
                            byte_len,
                            ..
                        }) => {
                            let target = RowSelection::Directory(path);
                            let row = physical_row(tab, palette, target.clone(), 40.0)
                                .label(name.clone())
                                .test_id("rsb-packet-directory-row")
                                .child(
                                    view()
                                        .flex_row()
                                        .items_center()
                                        .gap(px(7.0))
                                        .flex_1()
                                        .min_w(px(0.0))
                                        .h_full()
                                        .child(icon(FOLDER, palette.accent_text, 17.0))
                                        .child(
                                            label(name, 12.0, 630, palette.ink).number_of_lines(1),
                                        ),
                                )
                                .child((!narrow).then(|| column(palette, "文件夹", 116.0)))
                                .child(
                                    (!narrow)
                                        .then(|| column(palette, format_bytes(byte_len), 92.0)),
                                )
                                .child(full.then(|| column(palette, "—", 74.0)))
                                .child(full.then(|| column(palette, "—", 58.0)))
                                .child(view().w(px(77.0)).flex_shrink_0());
                            rsb_context::row(tab, palette, target, Some("打开"), false, row)
                        }
                        Some(BrowserItem::File { name, file_index }) => {
                            let file = &packet.files[file_index];
                            let texture =
                                file.is_part1 || file.path.to_ascii_lowercase().ends_with(".ptx");
                            let tool_label = packet_file_tool(&file.path).map(|(_, title)| title);
                            let kind = file_kind(&file.path, file.is_part1);
                            let size = format_bytes(file.data.len() as u64);
                            let part = if file.is_part1 {
                                "Part 1 resource"
                            } else {
                                "Part 0 resource"
                            };
                            let open = tool_label.map(|title| {
                                let packet = packet.clone();
                                icon_action(palette, title, FOLDER, move || {
                                    tab.open_packet_file(&packet, file_index)
                                })
                                .disabled(move || tab.busy())
                                .test_id("rsb-open-packet-file")
                            });
                            let saved_name = name.clone();
                            let packet = packet.clone();
                            let target = RowSelection::File(file_index);
                            let row = physical_row(tab, palette, target.clone(), 40.0)
                                .label(name.clone())
                                .test_id("rsb-packet-file-row")
                                .child(
                                    view()
                                        .flex_1()
                                        .min_w(px(0.0))
                                        .flex_row()
                                        .gap(px(7.0))
                                        .items_center()
                                        .child(icon(FILE, palette.faint, 16.0))
                                        .child(
                                            view()
                                                .flex_1()
                                                .min_w(px(0.0))
                                                .child(
                                                    label(name, 12.0, 570, palette.ink)
                                                        .number_of_lines(1),
                                                )
                                                .child(
                                                    label(part, 10.0, 510, palette.muted)
                                                        .number_of_lines(1),
                                                ),
                                        )
                                        .child(open),
                                )
                                .child((!narrow).then(|| column(palette, kind, 116.0)))
                                .child((!narrow).then(|| column(palette, size, 92.0)))
                                .child(full.then(|| column(palette, "—", 74.0)))
                                .child(full.then(|| column(palette, "—", 58.0)))
                                .child(
                                    action(palette, "导出文件", move || {
                                        tab.export_file(
                                            saved_name.clone(),
                                            packet.clone(),
                                            file_index,
                                        )
                                    })
                                    .w(px(77.0))
                                    .disabled(move || tab.busy()),
                                );
                            let title = if texture { Some("预览") } else { tool_label };
                            rsb_context::row(tab, palette, target, title, texture, row)
                        }
                        None => view(),
                    },
                ),
                40.0,
                located,
            )
            .test_id("rsb-packet-files"),
            move || items.with(|items| items.len()) as f32 * 40.0,
        ))
}

fn file_table_header(tab: RsbTab, palette: Palette, narrow: bool, full: bool) -> View {
    table_header(
        palette,
        tab.packet_sort,
        ["名称", "类型", "原始大小"],
        narrow,
        move || tab.reset_file_scroll(),
    )
    .child(full.then(|| column(palette, "压缩后", 74.0)))
    .child(full.then(|| column(palette, "压缩率", 58.0)))
    .child(view().w(px(77.0)).flex_shrink_0())
}

fn physical_row(tab: RsbTab, palette: Palette, target: RowSelection, height: f32) -> View {
    let down = target.clone();
    let press = target.clone();
    let select = target.clone();
    let selected = move || {
        tab.file_selection
            .with(|current| current.as_ref() == Some(&select))
    };
    let a11y = selected.clone();
    let border = selected.clone();
    row_layout(palette, height)
        .role(AccessibilityRole::Row)
        .cursor(Cursor::Pointer)
        .focusable(true)
        .border_1()
        .border_color(move || {
            rgb(if border() {
                palette.accent
            } else {
                palette.border
            })
        })
        .accessibility_state(move || AccessibilityState {
            selected: a11y(),
            ..Default::default()
        })
        .bg(move || {
            rgb(if selected() {
                palette.accent_soft
            } else {
                palette.card
            })
        })
        .on_press_down(move |event: &PressEvent| tab.start_file_press(down.clone(), event))
        .on_press(move |event: &PressEvent| tab.press_file_row(press.clone(), event.clicks))
        .on_key_down(move |event: &KeyEvent| {
            if event.key.as_str() == "Enter" && !event.repeat {
                tab.activate_file_row(target.clone());
            }
        })
}

/// NSH recycles the cell itself, including after a restored scroll position.
/// Read its current position inside the binding so both the content and the
/// input handler follow it to a different record.
pub(super) fn live_rows(
    length: impl IntoReactive<usize>,
    height: f32,
    row: impl Fn(usize) -> View + Clone + 'static,
) -> VirtualList {
    virtual_list(length, move |position| {
        let row = row.clone();
        view()
            .h(px(height))
            .child(dynamic(move || row(position.index())))
    })
    .estimated_item_size(Points(height))
    .flex_1()
    .min_h(px(0.0))
    .w_full()
}

fn restore_file_list(
    tab: RsbTab,
    list: VirtualList,
    height: f32,
    located: Option<usize>,
) -> VirtualList {
    let offset = tab
        .file_scroll_y
        .get_untracked()
        .unwrap_or_else(|| located.unwrap_or_default() as f32 * height);
    let revision = tab.file_route_revision.get_untracked();
    let restore = stored(Some(offset));
    list.initial_scroll_index((offset / height) as usize)
        .element_ref(&tab.file_list)
        .on_layout(move |bounds: &Bounds<Points>| {
            if bounds.size.height.0 > 0.0
                && tab.file_route_revision.get_untracked() == revision
                && let Some(offset) = restore.replace(None)
            {
                // The initial virtual cell is already close to the desired position;
                // once mounted, restore the remaining offset within that cell.
                tab.file_scroll_y.set(Some(offset));
                tab.file_list.scroll_to_offset(Points(offset), false);
            }
        })
        .on_scroll(move |event: &ScrollEvent| {
            let offset = event.offset.y.0;
            if offset.is_finite()
                && restore.with(|offset| offset.is_none())
                && tab.file_route_revision.get_untracked() == revision
            {
                tab.file_scroll_y.set(Some(offset.max(0.0)));
            }
        })
}

pub(super) fn table_header(
    palette: Palette,
    sort: Signal<BrowserSort>,
    titles: [&'static str; 3],
    narrow: bool,
    after_sort: impl Fn() + Clone + 'static,
) -> View {
    let keys = [
        BrowserSortKey::Name,
        BrowserSortKey::Type,
        BrowserSortKey::Size,
    ];
    view()
        .h(px(32.0))
        .flex_shrink_0()
        .bg(rgb(palette.surface))
        .border_t_1()
        .border_b_1()
        .border_color(rgb(palette.border))
        .flex_row()
        .items_center()
        .px(px(12.0))
        .gap(px(8.0))
        .children(
            titles
                .into_iter()
                .zip(keys)
                .take(if narrow { 1 } else { 3 })
                .enumerate()
                .map(|(i, (title, key))| {
                    let after_sort = after_sort.clone();
                    let cell = button(title, move || {
                        sort.update(|sort| *sort = sort.toggled(key));
                        after_sort();
                    })
                    .h_full()
                    .px(px(3.0))
                    .justify_start()
                    .focusable(true)
                    .child(dynamic(move || {
                        label(
                            format!("{title}  {}", sort.get().indicator(key)),
                            11.0,
                            620,
                            palette.muted,
                        )
                    }));
                    match i {
                        0 => cell.flex_1().min_w(px(0.0)),
                        1 => cell.w(px(116.0)).flex_shrink_0(),
                        _ => cell.w(px(92.0)).flex_shrink_0(),
                    }
                }),
        )
}

pub(super) fn row_layout(palette: Palette, height: f32) -> View {
    view()
        .h(px(height))
        .px(px(12.0))
        .gap(px(8.0))
        .flex_row()
        .items_center()
        .border_b_1()
        .border_color(rgb(palette.border))
        .hover(move |style| style.bg(rgb(palette.surface)))
}

pub(super) fn column(palette: Palette, text: impl Into<SharedString>, width: f32) -> View {
    view()
        .w(px(width))
        .flex_shrink_0()
        .child(label(text, 11.0, 530, palette.muted).number_of_lines(1))
}

pub(super) fn input_field(
    palette: Palette,
    caption: &'static str,
    value: Signal<String>,
    changed: impl Fn() + 'static,
) -> Input {
    input()
        .placeholder(caption)
        .label(caption)
        .value(move || value.get())
        .on_change(move |text: &str| {
            batch(|| {
                value.set(text.to_owned());
                changed();
            });
        })
        .h(px(32.0))
        .min_w(px(0.0))
        .px(px(9.0))
        .rounded(px(6.0))
        .border_1()
        .border_color(rgb(palette.border))
        .bg(rgb(palette.surface))
        .text_color(rgb(palette.ink))
        .text_size(px(12.0))
}

pub(super) fn action(
    palette: Palette,
    title: impl Into<SharedString>,
    run: impl Fn() + 'static,
) -> View {
    let title = title.into();
    button(title.clone(), run)
        .h(px(30.0))
        .px(px(9.0))
        .rounded(px(7.0))
        .flex_shrink_0()
        .border_1()
        .border_color(rgb(palette.border))
        .bg(rgb(palette.control))
        .focusable(true)
        .hover(move |style| style.bg(rgb(palette.control_hover)))
        .disabled_style(|style| style.opacity(0.45))
        .child(label(title, 11.0, 650, palette.ink).number_of_lines(1))
}

pub(super) fn primary(palette: Palette, title: &'static str, run: impl Fn() + 'static) -> View {
    button(title, run)
        .h(px(34.0))
        .px(px(14.0))
        .rounded(px(8.0))
        .flex_shrink_0()
        .bg(rgb(palette.accent))
        .focusable(true)
        .disabled_style(|style| style.opacity(0.45))
        .child(label(title, 12.0, 700, 0x082620).number_of_lines(1))
}

pub(super) fn icon_action(
    palette: Palette,
    title: &'static str,
    glyph: &'static str,
    run: impl Fn() + 'static,
) -> View {
    button(title, run)
        .w(px(30.0))
        .h(px(30.0))
        .rounded(px(5.0))
        .flex_shrink_0()
        .focusable(true)
        .hover(move |style| style.bg(rgb(palette.control_hover)))
        .disabled_style(|style| style.opacity(0.4))
        .child(icon(glyph, palette.muted, 15.0))
}

fn drawer_content(state: RsbWorkspace, palette: Palette) -> View {
    view()
        .gap(px(8.0))
        .w_full()
        .child(label("归档工具", 13.0, 710, palette.ink))
        .child(action(palette, "打开归档", move || state.choose()).justify_start())
        .child(dynamic(move || {
            let tab = state.active.get()?;
            let explorer = state.explorer.get();
            Some(
                view()
                    .gap(px(6.0))
                    .child(
                        action(palette, "保存 RSB", move || state.save(tab, false))
                            .test_id("rsb-save")
                            .justify_start()
                            .disabled(move || tab.busy() || !tab.data.with(ArchiveSnapshot::dirty)),
                    )
                    .child(
                        action(palette, "另存为", move || state.save(tab, true))
                            .test_id("rsb-save-as")
                            .justify_start()
                            .disabled(move || tab.busy()),
                    )
                    .child(
                        action(
                            palette,
                            if explorer {
                                "文件浏览"
                            } else {
                                "资源管理器"
                            },
                            move || {
                                state.show_resources(!explorer);
                            },
                        )
                        .justify_start(),
                    )
                    .child(explorer.then(|| {
                        action(palette, "重新扫描", move || {
                            state.drawer.open.set(false);
                            tab.rescan();
                        })
                        .justify_start()
                    }))
                    .child(
                        (!explorer)
                            .then(|| rsb_packet_ops::drawer(tab, palette, state.drawer.open)),
                    ),
            )
        }))
}

pub(super) fn dialog_layer(caption: &'static str, cancel: impl Fn() + 'static) -> Modal {
    nsh_core::element::modal()
        .animation(ModalAnimation::None)
        .close_on_escape(true)
        .on_cancel(cancel)
        .bg(rgba(0x00000066))
        .items_center()
        .justify_center()
        .px(px(12.0))
        .label(caption)
}

fn packet_file_dialog(tab: RsbTab, palette: Palette, draft: PacketFileDialog) -> Modal {
    let folder = matches!(draft.target, RowSelection::Directory(_));
    let (title, accept) = match draft.mode {
        FileDialogMode::CreateDirectory => ("新建文件夹", "创建"),
        FileDialogMode::Rename if folder => ("重命名文件夹", "确认重命名"),
        FileDialogMode::Rename => ("重命名包内文件", "确认重命名"),
        FileDialogMode::Delete if folder => ("删除文件夹", "确认删除"),
        FileDialogMode::Delete => ("删除包内文件", "确认删除"),
    };
    let name_entry = draft.mode != FileDialogMode::Delete;
    dialog_layer(title, move || tab.dismiss_file_dialog()).child(
        card(palette, 16.0)
            .test_id("rsb-packet-file-dialog")
            .w_full()
            .max_w(px(450.0))
            .p(px(17.0))
            .gap(px(9.0))
            .child(label(title, 16.0, 710, palette.ink))
            .child(label(draft.path, 11.0, 530, palette.muted))
            .child(name_entry.then(|| {
                input_field(palette, if folder { "文件夹名称" } else { "文件名" }, tab.file_name, || {}).disabled(move || tab.busy())
            }))
            .child((!name_entry).then(|| {
                label(
                    if folder { "将删除此文件夹和全部子文件。包含纹理时会重排 PTX 序号；资源清单定义不会一并删除。" } else { "删除仅作用于当前 RSG，保存 RSB 后才会写入归档。资源清单中的定义不会一并删除。" },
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
                    .gap(px(7.0))
                    .child(
                        action(palette, "取消", move || tab.dismiss_file_dialog())
                            .disabled(move || tab.busy()),
                    )
                    .child(
                        primary(
                            palette,
                            accept,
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

fn discard_dialog(state: RsbWorkspace, tab: RsbTab, palette: Palette) -> Modal {
    let name = tab
        .data
        .with_untracked(|data| data.document.display_name.clone());
    dialog_layer("未保存的修改", move || state.pending_close.set(None)).child(
        card(palette, 18.0)
            .w_full()
            .max_w(px(420.0))
            .p(px(18.0))
            .gap(px(9.0))
            .child(label("未保存的修改", 16.0, 710, palette.ink))
            .child(label(
                format!("{name} 有未保存的修改。要放弃修改并关闭吗？"),
                12.0,
                520,
                palette.muted,
            ))
            .child(
                view()
                    .flex_row()
                    .justify_end()
                    .gap(px(8.0))
                    .child(action(palette, "取消", move || {
                        state.pending_close.set(None)
                    }))
                    .child(primary(palette, "放弃修改", move || state.close(tab))),
            ),
    )
}

fn preview_dialog(tab: RsbTab, palette: Palette, preview: RsbImagePreview) -> Modal {
    let viewport = view().flex_1().min_h(px(0.0)).child(
        image(preview.asset.url().to_string())
            .test_id("rsb-image-preview")
            .object_fit(ResizeMode::Contain)
            .w_full()
            .min_h(px(0.0))
            .flex_1()
            .bg(rgb(palette.background)),
    );
    let viewport = if preview.physical {
        rsb_context::preview(tab, palette, preview.asset, viewport)
            .flex_1()
            .min_h(px(0.0))
            .into_element()
    } else {
        viewport.into_element()
    };
    dialog_layer("图片预览", move || tab.preview.set(None)).child(
        card(palette, 18.0)
            .w_full()
            .max_w(px(680.0))
            .h(percentage(0.75))
            .overflow_hidden()
            .p(px(12.0))
            .gap(px(9.0))
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .child(label(preview.name, 13.0, 700, palette.ink).number_of_lines(1))
                    .child(icon_action(palette, "关闭预览", CLOSE, move || {
                        tab.preview.set(None)
                    })),
            )
            .child(viewport),
    )
}
