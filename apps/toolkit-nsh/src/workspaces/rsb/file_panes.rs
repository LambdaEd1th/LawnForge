use std::{collections::BTreeMap, sync::Arc};

use nsh_base::{TreeEntry, TreeItem, tree as nsh_tree};
use nsh_core::prelude::*;
use rsb_tool::{
    domain::{
        ArchiveChannelOrderMode as Mode, PacketRecord, RowSelection, file_kind, format_bytes,
    },
    editing::{packet_record, visible_packet_count, visible_packet_records},
    preview::{
        ArchiveChannelOrderInference as Inference, PtxPreviewState, detect_archive_channel_order,
    },
    view_model::{PacketTreeRow, PacketTreeSource},
};

use super::{
    file_navigation::Visit,
    page::{ARCHIVE, FILE, FOLDER, LEFT, PACKAGE, RIGHT},
    preview,
    session::{RsbTab, RsgEditMode},
};
use crate::ui::{
    CHEVRON_UP as UP, Palette, button, card,
    controls::{action, icon_action},
    dialog::dialog_layer,
    form::input_field,
    icon, label,
    list::live_rows,
    tree as directory_tree,
};

pub(super) fn address(tab: RsbTab, palette: Palette, narrow: bool) -> View {
    view()
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .px(px(10.0))
        .py(px(8.0))
        .flex_shrink_0()
        .child(
            icon_action(palette, "后退", LEFT, move || tab.file_go(Visit::Back))
                .test_id("rsb-file-back")
                .disabled(move || {
                    tab.busy()
                        || !tab
                            .file_history
                            .with(|history| history.destination(Visit::Back).is_some())
                }),
        )
        .child(
            icon_action(palette, "前进", RIGHT, move || {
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
            icon_action(palette, "上一级", UP, move || tab.up_file_directory())
                .test_id("rsb-file-up")
                .disabled(move || tab.busy() || !tab.packet.with(Option::is_some)),
        )
        .child(
            scroll()
                .horizontal()
                .flex_1()
                .min_w(px(0.0))
                .h(px(36.0))
                .bg(rgb(palette.surface))
                .rounded(px(7.0))
                .border_1()
                .border_color(rgb(palette.border))
                .role(AccessibilityRole::Navigation)
                .label("归档路径")
                .test_id("rsb-file-path")
                .child(dynamic(move || {
                    let archive = tab.data.with(|data| data.document.display_name.clone());
                    let mut trail = view()
                        .flex_row()
                        .items_center()
                        .gap(px(2.0))
                        .h_full()
                        .px(px(5.0))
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
        .child(
            input_field(palette, "搜索当前位置", tab.packet_query, move || {
                tab.refilter_files()
            })
            .w(px(if narrow { 110.0 } else { 250.0 }))
            .role(AccessibilityRole::Search)
            .test_id("rsb-file-search"),
        )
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
        .child(glyph.map(|glyph| icon(glyph, palette.accent_text, 15.0)))
        .child(label(name, 11.0, 610, palette.ink).number_of_lines(1))
}

#[derive(Clone, PartialEq, Eq)]
enum TreeRow {
    Archive(String, usize),
    Packet(usize, String),
    Directory(PacketTreeRow),
}

impl TreeRow {
    fn title(&self) -> &str {
        match self {
            Self::Archive(name, _) | Self::Packet(_, name) => name,
            Self::Directory(row) => &row.name,
        }
    }

    fn navigate(&self, tab: RsbTab) {
        match self {
            Self::Archive(..) => tab.open_archive_root(),
            Self::Packet(index, _) => tab.open_packet(*index),
            Self::Directory(row) => tab.open_file_directory(row.path.clone()),
        }
    }
}

const ARCHIVE_TREE_ROOT: &str = "archive";

fn tree_item_id(packet: usize, directory: &[String]) -> String {
    if directory.is_empty() {
        packet.to_string()
    } else {
        format!("{packet}/{}", directory.join("/"))
    }
}

#[derive(Clone, PartialEq)]
struct PhysicalTree {
    items: Vec<TreeItem>,
    expanded: Vec<SharedString>,
    rows: BTreeMap<String, TreeRow>,
}

fn physical_tree(root: TreeRow, rows: &[TreeRow]) -> Option<PhysicalTree> {
    if rows.len() >= directory_tree::NODE_LIMIT {
        return None;
    }
    let mut entries = BTreeMap::from([(ARCHIVE_TREE_ROOT.to_owned(), root)]);
    let mut children = BTreeMap::<String, Vec<String>>::new();
    let mut packet = None;
    for row in rows {
        let (id, parent) = match row {
            TreeRow::Archive(..) => return None,
            TreeRow::Packet(index, _) => {
                packet = Some(*index);
                (index.to_string(), ARCHIVE_TREE_ROOT.to_owned())
            }
            TreeRow::Directory(row) => {
                let packet = packet?;
                let (_, parent) = row.path.split_last()?;
                (
                    tree_item_id(packet, &row.path),
                    tree_item_id(packet, parent),
                )
            }
        };
        children.entry(parent).or_default().push(id.clone());
        if entries.insert(id, row.clone()).is_some() {
            return None;
        }
    }
    let items = directory_tree::bounded_items(ARCHIVE_TREE_ROOT, entries.len(), |id| {
        Some((
            entries.get(id)?.title(),
            children.get(id).into_iter().flatten().map(String::as_str),
        ))
    })?;
    Some(PhysicalTree {
        items,
        expanded: children.into_keys().map(SharedString::from).collect(),
        rows: entries,
    })
}

#[cfg(test)]
#[test]
fn physical_directory_tree_does_not_supply_unloaded_packet_children() {
    let directory = |path: &[&str]| {
        TreeRow::Directory(PacketTreeRow {
            name: path.last().unwrap().to_string(),
            path: path.iter().copied().map(String::from).collect(),
            depth: path.len() + 1,
            file_count: 1,
            is_current: false,
            is_expanded: false,
        })
    };
    let model = physical_tree(
        TreeRow::Archive("test.rsb".into(), 2),
        &[
            TreeRow::Packet(0, "pending".into()),
            TreeRow::Packet(1, "loaded".into()),
            directory(&["textures"]),
            directory(&["sounds"]),
            directory(&["textures", "atlas"]),
        ],
    )
    .unwrap();
    let root = &model.items[0];
    assert!(root.children[0].children.is_empty());
    let directories = &root.children[1].children;
    assert_eq!(directories[0].children[0].id.as_ref(), "1/textures/atlas");
    assert_eq!(directories[1].id.as_ref(), "1/sounds");
    assert!(model.expanded.iter().any(|id| id.as_ref() == "1/textures"));
}

pub(super) fn tree(tab: RsbTab, palette: Palette, width: f32) -> View {
    let records = computed(move || {
        tab.data.with(|data| {
            Arc::new(visible_packet_records(
                &data.document,
                &data.edits,
                &data.removed,
            ))
        })
    });
    let directory_rows = computed(move || {
        let packet = tab.packet.get();
        PacketTreeSource {
            index: packet.as_ref().map(|packet| packet.directory_index.clone()),
            current_directory: tab.packet_dir.get(),
            virtual_directories: packet.as_ref().map_or_else(Default::default, |packet| {
                tab.virtual_dirs(packet.record.index)
            }),
        }
        .rows()
    });
    let rows = computed(move || {
        let active = tab
            .packet
            .with(|packet| packet.as_ref().map(|packet| packet.record.index));
        records.with(|records| {
            let mut rows =
                Vec::with_capacity(records.len() + directory_rows.with(|dirs| dirs.len()));
            for record in records.iter() {
                rows.push(TreeRow::Packet(record.index, record.info.name.clone()));
                if active == Some(record.index) {
                    directory_rows
                        .with(|dirs| rows.extend(dirs.iter().cloned().map(TreeRow::Directory)));
                }
            }
            Arc::new(rows)
        })
    });
    let root = computed(move || {
        TreeRow::Archive(
            tab.data.with(|data| data.document.display_name.clone()),
            records.with(|records| records.len()),
        )
    });
    let model = computed(move || {
        rows.with(|rows| physical_tree(root.get(), rows))
            .map(Arc::new)
    });
    let native = computed(move || model.with(Option::is_some));
    let cursor = signal(Some(SharedString::from(ARCHIVE_TREE_ROOT)));
    effect(move || {
        let id = tab.packet.with(|packet| match packet {
            Some(packet) => tab
                .packet_dir
                .with(|dir| tree_item_id(packet.record.index, dir)),
            None => ARCHIVE_TREE_ROOT.to_owned(),
        });
        cursor.set(Some(id.into()));
    });
    view()
        .w(px(width))
        .flex_shrink_0()
        .min_h(px(0.0))
        .min_w(px(0.0))
        .bg(rgb(palette.surface))
        .border_r_1()
        .border_color(rgb(palette.border))
        .test_id("rsb-file-tree")
        .child(
            view()
                .px(px(10.0))
                .py(px(5.0))
                .gap(px(2.0))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(6.0))
                        .child(icon(ARCHIVE, palette.accent_text, 15.0))
                        .child(label("归档目录", 11.0, 690, palette.ink)),
                )
                .child(dynamic(move || {
                    let name = tab.data.with(|data| data.document.display_name.clone());
                    label(
                        format!(
                            "{name} · {} 个 RSG 包",
                            records.with(|records| records.len())
                        ),
                        10.0,
                        510,
                        palette.faint,
                    )
                    .number_of_lines(1)
                })),
        )
        .child(dynamic(move || {
            if !native.get() {
                return view()
                    .flex_1()
                    .min_h(px(0.0))
                    .role(AccessibilityRole::Tree)
                    .label("归档目录")
                    .child(dynamic(move || {
                        physical_tree_row(tab, palette, root.get(), false)
                    }))
                    .child(
                        live_rows(
                            move || rows.with(|rows| rows.len()),
                            33.0,
                            move |visual| {
                                rows.with(|rows| rows.get(visual).cloned())
                                    .map_or_else(view, |row| {
                                        physical_tree_row(tab, palette, row, false)
                                    })
                            },
                        )
                        .test_id("rsb-file-tree-rows"),
                    )
                    .into_element();
            }

            // Inactive packets remain metadata-only leaves. A real open
            // action (not keyboard selection) loads the packet as before.
            nsh_tree()
                .item_class(directory_tree::FOCUS_CLASS)
                .items(move || {
                    model.with(|m| m.as_ref().map_or_else(Vec::new, |m| m.items.clone()))
                })
                .expanded(move || model.with(|m| m.as_ref().map(|m| m.expanded.clone())))
                .selected(move || cursor.get())
                .on_selected_change(move |id: &SharedString| cursor.set(Some(id.clone())))
                .on_action(move |id: &SharedString| {
                    let row = model.with_untracked(|m| {
                        m.as_ref().and_then(|m| m.rows.get(id.as_ref()).cloned())
                    });
                    if let Some(row) = row {
                        row.navigate(tab);
                    }
                })
                .accessibility_label("归档目录")
                .test_id("rsb-file-tree-rows")
                .flex_1()
                .min_h(px(0.0))
                .render_item(move |entry: &TreeEntry| {
                    let id = entry.id.clone();
                    let row = computed(move || {
                        model.with(|m| m.as_ref().and_then(|m| m.rows.get(id.as_ref()).cloned()))
                    });
                    dynamic(move || {
                        row.get().map_or_else(view, |row| {
                            let root = matches!(row, TreeRow::Archive(..));
                            view()
                                .h(px(if root { 30.0 } else { 33.0 }))
                                .child(physical_tree_row(tab, palette, row, true))
                        })
                    })
                })
                .into_element()
        }))
}

fn physical_tree_row(tab: RsbTab, palette: Palette, row: TreeRow, native: bool) -> View {
    match row {
        TreeRow::Archive(name, count) => tree_button(
            palette,
            name,
            TreeButtonStyle {
                glyph: ARCHIVE,
                inset: 7.0,
                count: Some(count),
                native,
            },
            move || !tab.packet.with(Option::is_some),
            move || tab.open_archive_root(),
        )
        .test_id("rsb-tree-archive"),
        TreeRow::Packet(index, name) => tree_button(
            palette,
            name,
            TreeButtonStyle {
                glyph: PACKAGE,
                inset: 16.0,
                count: None,
                native,
            },
            move || {
                tab.packet.with(|packet| {
                    packet
                        .as_ref()
                        .is_some_and(|packet| packet.record.index == index)
                })
            },
            move || tab.open_packet(index),
        )
        .test_id("rsb-tree-packet"),
        TreeRow::Directory(row) => tree_button(
            palette,
            row.name,
            TreeButtonStyle {
                glyph: FOLDER,
                inset: 8.0 + 10.0 * row.depth.min(9) as f32,
                count: Some(row.file_count),
                native,
            },
            move || row.is_current,
            move || tab.open_file_directory(row.path.clone()),
        )
        .test_id("rsb-tree-directory"),
    }
}

struct TreeButtonStyle {
    glyph: &'static str,
    inset: f32,
    count: Option<usize>,
    native: bool,
}

fn tree_button(
    palette: Palette,
    name: String,
    TreeButtonStyle {
        glyph,
        inset,
        count,
        native,
    }: TreeButtonStyle,
    active: impl Fn() -> bool + Clone + 'static,
    click: impl Fn() + 'static,
) -> View {
    let selected = active.clone();
    button(name.clone(), click)
        .when(!native, |v| {
            v.role(AccessibilityRole::TreeItem)
                .accessibility_state(move || AccessibilityState {
                    selected: selected(),
                    ..Default::default()
                })
        })
        .focusable(true)
        .h(px(30.0))
        .mx(px(5.0))
        .min_w(px(0.0))
        .pl(px(inset))
        .pr(px(6.0))
        .justify_start()
        .rounded(px(6.0))
        .gap(px(7.0))
        .bg(move || {
            rgb(if active() {
                palette.accent_soft
            } else {
                palette.surface
            })
        })
        .hover(move |style| style.bg(rgb(palette.control)))
        .child(icon(glyph, palette.accent_text, 15.0))
        .child(
            label(name, 11.0, 570, palette.ink)
                .number_of_lines(1)
                .flex_1(),
        )
        .child(count.map(|count| label(count.to_string(), 9.0, 500, palette.faint)))
}

pub(super) fn inspector(tab: RsbTab, palette: Palette) -> View {
    view()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .bg(rgb(palette.surface))
        .test_id("rsb-file-inspector")
        .role(AccessibilityRole::Region)
        .label("详情")
        .child(
            scroll().flex_1().min_h(px(0.0)).w_full().child(
                view()
                    .p(px(12.0))
                    .gap(px(10.0))
                    .child(
                        card(palette, 13.0)
                            .p(px(10.0))
                            .gap(px(4.0))
                            .child(label("详情", 13.0, 700, palette.ink))
                            .child(label("当前归档与所选项目", 11.0, 520, palette.faint)),
                    )
                    .child(channel_order(tab, palette))
                    .child(dynamic(move || selected_inspector(tab, palette))),
            ),
        )
}

pub(super) fn properties_dialog(tab: RsbTab, palette: Palette) -> Modal {
    dialog_layer("归档属性", move || tab.show_file_properties.set(false)).child(
        card(palette, 16.0)
            .w_full()
            .max_w(px(460.0))
            .h(percentage(0.75))
            .overflow_hidden()
            .test_id("rsb-file-properties")
            .child(inspector(tab, palette).flex_1())
            .child(
                view()
                    .p(px(8.0))
                    .gap(px(7.0))
                    .flex_row()
                    .justify_end()
                    .child(when(
                        move || tab.selected_packet().is_some() || tab.can_edit_packet_file(),
                        move || {
                            action(palette, "编辑属性", move || {
                                if tab.selected_packet().is_some() {
                                    tab.open_rsg_dialog(RsgEditMode::Properties);
                                } else {
                                    tab.open_file_attributes();
                                }
                            })
                            .disabled(move || tab.busy())
                            .test_id("rsb-edit-compact-properties")
                        },
                    ))
                    .child(action(palette, "关闭", move || {
                        tab.show_file_properties.set(false)
                    })),
            ),
    )
}

fn channel_order(tab: RsbTab, palette: Palette) -> View {
    let detection = computed(move || {
        tab.data
            .with(|data| detect_archive_channel_order(&data.ptx))
    });
    let mode = computed(move || tab.data.with(|data| data.document.channel_order_mode));
    card(palette, 13.0)
        .p(px(10.0))
        .gap(px(7.0))
        .test_id("rsb-file-channel-order")
        .child(label("纹理通道顺序", 11.0, 650, palette.ink))
        .child(dynamic(move || {
            let result = detection.get();
            let (message, warning) = match result.inference {
                Inference::Apple => (
                    format!("自动识别为 Apple · {} 个 PVRTC 标记", result.apple_evidence),
                    false,
                ),
                Inference::Rgba => (
                    format!("自动识别为 RGBA · {} 个 ETC 标记", result.rgba_evidence),
                    false,
                ),
                Inference::Conflicting => ("检测到混合平台格式 · 自动使用 RGBA".into(), true),
                Inference::Unknown => ("没有可用于判断平台的纹理 · 自动使用 RGBA".into(), true),
            };
            label(
                message,
                10.0,
                550,
                if warning {
                    palette.warning
                } else {
                    palette.accent_text
                },
            )
        }))
        .child(
            view()
                .flex_row()
                .rounded(px(8.0))
                .border_1()
                .border_color(rgb(palette.border))
                .p(px(2.0))
                .gap(px(2.0))
                .children(
                    [
                        (Mode::Auto, "自动"),
                        (Mode::Rgba, "RGBA"),
                        (Mode::Apple, "Apple"),
                    ]
                    .into_iter()
                    .map(|(choice, name)| {
                        button(name, move || tab.set_file_channel_order(choice))
                            .focusable(true)
                            .flex_1()
                            .h(px(29.0))
                            .rounded(px(6.0))
                            .accessibility_state(move || AccessibilityState {
                                pressed: Some(if mode.get() == choice {
                                    nsh_core::Checked::True
                                } else {
                                    nsh_core::Checked::False
                                }),
                                ..Default::default()
                            })
                            .bg(move || {
                                rgb(if mode.get() == choice {
                                    palette.accent_soft
                                } else {
                                    palette.surface
                                })
                            })
                            .disabled(move || tab.busy())
                            .child(label(name, 10.0, 630, palette.ink))
                    }),
                ),
        )
        .child(label(
            "仅有 RGBA8888 等通用格式时无法从数据本身可靠判断。",
            10.0,
            520,
            palette.faint,
        ))
}

fn selected_inspector(tab: RsbTab, palette: Palette) -> View {
    let packet = tab.packet.get();
    match tab.file_selection.get() {
        Some(RowSelection::Packet(index)) => {
            if let Some(record) = tab
                .data
                .with(|data| packet_record(&data.document, &data.edits, index))
            {
                return packet_details(palette, &record);
            }
        }
        Some(RowSelection::Directory(path)) => {
            if let Some(packet) = &packet {
                let (count, size) = packet.directory_index.directory_summary(&path);
                return view()
                    .gap(px(9.0))
                    .child(title(
                        palette,
                        FOLDER,
                        path.last().cloned().unwrap_or_default(),
                        "包内目录",
                    ))
                    .child(properties(
                        palette,
                        [
                            ("包含文件", count.to_string()),
                            ("原始大小", format_bytes(size)),
                            ("路径", path.join("/")),
                        ],
                    ));
            }
        }
        Some(RowSelection::File(index)) => {
            if let Some(packet) = &packet
                && let Some(file) = packet.files.get(index)
            {
                let path = &file.path;
                let kind = file_kind(path, file.is_part1);
                let mut rows = vec![
                    ("大小", format_bytes(file.data.len() as u64)),
                    (
                        "分区",
                        if file.is_part1 {
                            "Part 1".into()
                        } else {
                            "Part 0".into()
                        },
                    ),
                    ("路径", path.clone()),
                ];
                let metadata = file.part1_info.as_ref().and_then(|part| {
                    tab.data.with(|data| {
                        let global =
                            packet.record.info.ptx_before_number.checked_add(part.id)? as usize;
                        data.ptx
                            .get(global)
                            .map(|info| (global, info.format, part.width, part.height))
                    })
                });
                if let Some((global, code, width, height)) = metadata {
                    rows.extend([
                        ("PTX 序号", format!("#{global}")),
                        ("尺寸", format!("{width} × {height}")),
                        ("格式代码", code.to_string()),
                    ]);
                }
                let name = path.rsplit(['/', '\\']).next().unwrap_or(path).to_owned();
                return view()
                    .gap(px(9.0))
                    .child(title(palette, FILE, name, kind))
                    .child(properties(palette, rows))
                    .child(dynamic(move || {
                        tab.file_preview
                            .get()
                            .filter(|state| state.file_index() == index)
                            .map(|state| match state {
                                PtxPreviewState::Loading { .. } => view().child(label(
                                    "正在生成纹理预览…",
                                    11.0,
                                    530,
                                    palette.muted,
                                )),
                                PtxPreviewState::Error { message, .. } => view()
                                    .gap(px(4.0))
                                    .child(label("无法预览此纹理", 11.0, 660, palette.error))
                                    .child(label(message, 10.0, 520, palette.faint)),
                                PtxPreviewState::Ready(decoded) => card(palette, 12.0)
                                    .p(px(7.0))
                                    .gap(px(6.0))
                                    .child(preview::thumbnail(tab, palette, decoded.asset))
                                    .child(label(decoded.format, 10.0, 530, palette.muted))
                                    .child(
                                        view()
                                            .flex_row()
                                            .flex_wrap()
                                            .gap(px(5.0))
                                            .child(
                                                action(palette, "放大预览", move || {
                                                    tab.open_file_preview()
                                                })
                                                .disabled(move || tab.busy()),
                                            )
                                            .child(
                                                action(palette, "导出 PNG", move || {
                                                    tab.export_file_png()
                                                })
                                                .disabled(move || tab.busy()),
                                            ),
                                    ),
                            })
                    }));
            }
        }
        None => {}
    }
    if let Some(packet) = packet {
        return packet_details(palette, &packet.record);
    }
    tab.data.with(|data| {
        let archive = &data.document;
        view()
            .gap(px(9.0))
            .child(title(
                palette,
                ARCHIVE,
                archive.display_name.clone(),
                "RSB 归档",
            ))
            .child(properties(
                palette,
                [
                    ("版本", format!("v{}", archive.header.version)),
                    ("归档大小", format_bytes(archive.byte_len)),
                    (
                        "RSG 包",
                        visible_packet_count(archive, &data.edits, &data.removed).to_string(),
                    ),
                    ("资源索引", archive.resource_count.to_string()),
                    ("PTX 纹理", data.ptx.len().to_string()),
                ],
            ))
            .child((!archive.warnings.is_empty()).then(|| {
                card(palette, 10.0)
                    .p(px(9.0))
                    .gap(px(4.0))
                    .child(label("索引警告", 11.0, 660, palette.warning))
                    .children(
                        archive
                            .warnings
                            .iter()
                            .take(20)
                            .cloned()
                            .map(|warning| label(warning, 10.0, 520, palette.muted)),
                    )
            }))
    })
}

fn packet_details(palette: Palette, record: &PacketRecord) -> View {
    view()
        .gap(px(9.0))
        .child(title(
            palette,
            PACKAGE,
            record.info.name.clone(),
            "RSG 数据包",
        ))
        .child(properties(
            palette,
            [
                ("包索引", format!("#{}", record.index)),
                ("压缩方式", record.compression_label().into()),
                ("原始大小", format_bytes(record.unpacked_data_size())),
                ("压缩后", format_bytes(record.stored_data_size())),
                ("压缩率", record.ratio_label()),
                ("归档偏移", format!("0x{:08X}", record.info.rsg_offset)),
                ("PTX 数量", record.info.ptx_number.to_string()),
            ],
        ))
        .child(
            record
                .error
                .as_ref()
                .map(|error| label(error.to_string(), 10.0, 560, palette.error)),
        )
        .child(label(
            "双击打开 · 进入数据包时才解压并读取文件列表。",
            10.0,
            520,
            palette.faint,
        ))
}

fn title(palette: Palette, glyph: &'static str, name: String, kind: &'static str) -> View {
    card(palette, 11.0)
        .p(px(9.0))
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .child(
            view()
                .w(px(33.0))
                .h(px(33.0))
                .rounded(px(9.0))
                .bg(rgb(palette.accent_soft))
                .items_center()
                .justify_center()
                .child(icon(glyph, palette.accent_text, 17.0)),
        )
        .child(
            view()
                .min_w(px(0.0))
                .gap(px(2.0))
                .child(label(name, 12.0, 660, palette.ink).number_of_lines(2))
                .child(label(kind, 10.0, 520, palette.muted)),
        )
}

fn properties(palette: Palette, rows: impl IntoIterator<Item = (&'static str, String)>) -> View {
    card(palette, 11.0).children(rows.into_iter().map(|(key, value)| {
        view()
            .flex_row()
            .justify_between()
            .items_center()
            .gap(px(6.0))
            .px(px(8.0))
            .py(px(7.0))
            .border_b_1()
            .border_color(rgb(palette.border))
            .min_w(px(0.0))
            .child(label(key, 10.0, 540, palette.muted).flex_shrink_0())
            .child(
                label(value, 10.0, 650, palette.ink)
                    .number_of_lines(2)
                    .text_right(),
            )
    }))
}
