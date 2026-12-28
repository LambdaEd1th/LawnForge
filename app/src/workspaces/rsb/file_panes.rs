use std::{collections::BTreeMap, sync::Arc};

use nsh_base::{SelectItem, TreeEntry, TreeItem, popover, tree as nsh_tree};
use nsh_core::{
    element::linked_signal,
    overlay::{Align, Placement},
    prelude::*,
    t,
};
use rsb_tool::{
    domain::{
        ArchiveChannelOrderMode as Mode, PacketRecord, RowSelection, file_kind, format_bytes,
    },
    editing::{packet_record, packet_record_ref, visible_packet_count, visible_packet_records},
    preview::{ArchiveChannelOrderInference as Inference, detect_archive_channel_order},
    view_model::{PacketTreeRow, PacketTreeSource},
};

use super::{
    file_navigation::Visit,
    page::{ARCHIVE, FILE, FOLDER, LEFT, PACKAGE, PhysicalList, RIGHT},
    preview, resources,
    session::{RsbTab, RsgEditMode},
};
use crate::ui::{
    CHEVRON_UP as UP, Palette, button, card,
    controls::icon_action,
    dialog::{self, Action},
    expressive::{self, Edge},
    file_menu, icon, label,
    list::live_rows,
    select::{SelectAppearance, select_trigger},
    studio, tree as directory_tree, workspace,
};
use crate::workspaces::archive_browser as browser;

const SEARCH: &str = "M16 10a6 6 0 1 1-12 0 6 6 0 0 1 12 0Zm-1.5 4.5L21 21";

pub(super) fn address(tab: RsbTab, palette: Palette, host_width: f32) -> View {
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
                .label("归档路径")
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
        .child((host_width > 700.0).then(|| {
            search_box(
                tab,
                palette,
                if host_width > 1220.0 { 230.0 } else { 166.0 },
                element_ref(),
            )
        }))
        .child((host_width <= 700.0).then(|| {
            compact_search(
                tab,
                palette,
                host_width,
                studio::icon_action(palette, nsh_core::t!("archive-search-here"), SEARCH, || {})
                    .test_id("rsb-file-search-open")
                    .style_when(
                        move || !tab.packet_query.with(String::is_empty),
                        move |s| s.bg(rgb(palette.accent)),
                    ),
            )
        }))
}

fn search_box(tab: RsbTab, palette: Palette, width: f32, focus: ElementRef) -> View {
    browser::search(
        palette,
        nsh_core::t!("archive-search-here"),
        tab.packet_query,
        move || tab.refilter_files(),
        focus,
        |field| field.test_id("rsb-file-search"),
    )
    .w(px(width))
}

fn compact_search(
    tab: RsbTab,
    palette: Palette,
    host_width: f32,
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
            (host_width - 30.0).clamp(130.0, 280.0),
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
    title: &'static str,
    color: u32,
    weight: u16,
    run: impl Fn() + 'static,
) -> View {
    button(title, run)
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
    title: &'static str,
    glyph: &'static str,
    run: impl Fn() + 'static,
) -> View {
    if narrow {
        icon_action(palette, title, glyph, run)
            .w(px(34.0))
            .h(px(34.0))
            .bg(rgb(palette.control))
            .tooltip(crate::ui::tooltip(title))
    } else {
        browser_action(palette, title, palette.muted, 720, run)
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
        ("all", "全部项目"),
        ("packet", "RSG 包"),
        ("directory", "文件夹"),
        ("file", "文件"),
    ];

    view()
        .min_h(px(52.0))
        .flex_shrink_0()
        .items_center()
        .flex_row()
        .px(px(10.0))
        .py(px(7.0))
        .gap(px(6.0))
        .test_id("rsb-file-toolbar")
        .child(
            resources::resource_select(
                palette,
                "项目类型筛选",
                tab.file_kind,
                FILTERS
                    .into_iter()
                    .map(|(value, title)| SelectItem::new(value, title))
                    .collect(),
                move || tab.refilter_files(),
            )
            .trigger(
                select_trigger(palette, SelectAppearance::Form, move || {
                    tab.file_kind.with(|kind| {
                        FILTERS
                            .iter()
                            .find(|(value, _)| *value == kind.as_str())
                            .map_or("全部项目", |(_, title)| *title)
                            .into()
                    })
                })
                .min_w(px(86.0))
                .flex_shrink_0(),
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
                    "取消提取",
                    crate::ui::icons::CLOSE,
                    move || tab.cancel_export(),
                )
                .test_id("rsb-cancel-extraction")
            } else {
                file_action(palette, narrow, "提取", workspace::DOWNLOAD, move || {
                    tab.extract_physical_selection()
                })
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
                        "打开",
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
                file_action(palette, narrow, "属性", DETAILS, move || {
                    if show_details && tab.selected_packet().is_some() {
                        tab.open_rsg_dialog(RsgEditMode::Properties);
                    } else if show_details && tab.can_edit_packet_file() {
                        tab.open_file_attributes();
                    } else {
                        tab.show_file_properties.set(true);
                    }
                })
                .test_id("rsb-show-file-properties")
                .disabled(move || {
                    tab.busy() || (show_details && tab.single_file_target().is_none())
                })
            },
        ))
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

pub(super) fn tree(tab: RsbTab, palette: Palette) -> View {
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
    let cursor = linked_signal(move || {
        let id = tab.packet.with(|packet| match packet {
            Some(packet) => tab
                .packet_dir
                .with(|dir| tree_item_id(packet.record.index, dir)),
            None => ARCHIVE_TREE_ROOT.to_owned(),
        });
        Some(SharedString::from(id))
    });
    studio::surface(palette)
        .overflow_hidden()
        .px(px(7.0))
        .test_id("rsb-file-tree")
        .child(
            browser::panel_title(palette, nsh_core::t!("archive-tree"), ARCHIVE)
                .px(px(7.0))
                .child(dynamic(move || {
                    studio::badge(palette, records.with(|records| records.len().to_string()))
                })),
        )
        .child(dynamic(move || {
            if !native.get() {
                return view()
                    .flex_1()
                    .min_h(px(0.0))
                    .role(AccessibilityRole::Tree)
                    .label(nsh_core::t!("archive-tree"))
                    .child(dynamic(move || {
                        physical_tree_row(tab, palette, root.get(), false)
                    }))
                    .child(
                        live_rows(
                            move || rows.with(|rows| rows.len()),
                            browser::tree::ROW_HEIGHT,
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
                .accessibility_label(nsh_core::t!("archive-tree"))
                .test_id("rsb-file-tree-rows")
                .flex_1()
                .min_h(px(0.0))
                .render_item(move |entry: &TreeEntry| {
                    let id = entry.id.clone();
                    let row = computed(move || {
                        model.with(|m| m.as_ref().and_then(|m| m.rows.get(id.as_ref()).cloned()))
                    });
                    dynamic(move || {
                        row.get()
                            .map_or_else(view, |row| physical_tree_row(tab, palette, row, true))
                    })
                })
                .into_element()
        }))
}

fn physical_tree_row(tab: RsbTab, palette: Palette, row: TreeRow, native: bool) -> View {
    match row {
        TreeRow::Archive(name, count) => browser::tree::DirectoryRow {
            name,
            glyph: ARCHIVE,
            depth: 0,
            count: Some(count),
            native,
        }
        .render(
            palette,
            move || !tab.packet.with(Option::is_some),
            move || tab.open_archive_root(),
            None,
        )
        .test_id("rsb-tree-archive"),
        TreeRow::Packet(index, name) => browser::tree::DirectoryRow {
            name,
            glyph: PACKAGE,
            depth: 1,
            count: None,
            native,
        }
        .render(
            palette,
            move || {
                tab.packet.with(|packet| {
                    packet
                        .as_ref()
                        .is_some_and(|packet| packet.record.index == index)
                })
            },
            move || tab.open_packet(index),
            None,
        )
        .test_id("rsb-tree-packet"),
        TreeRow::Directory(row) => browser::tree::DirectoryRow {
            name: row.name,
            glyph: FOLDER,
            depth: row.depth,
            count: Some(row.file_count),
            native,
        }
        .render(
            palette,
            move || row.is_current,
            move || tab.open_file_directory(row.path.clone()),
            None,
        )
        .test_id("rsb-tree-directory"),
    }
}

pub(super) fn inspector(tab: RsbTab, palette: Palette) -> View {
    studio::surface(palette)
        .p(px(14.0))
        .gap(px(12.0))
        .test_id("rsb-file-inspector")
        .role(AccessibilityRole::Region)
        .label("详情")
        .child(studio::heading(palette, DETAILS, "详情"))
        .child(
            scroll().flex_1().min_h(px(0.0)).w_full().child(
                view()
                    .gap(px(14.0))
                    .child(dynamic(move || selected_inspector(tab, palette)))
                    .child(channel_order(tab, palette)),
            ),
        )
}

pub(super) fn properties_dialog(tab: RsbTab, palette: Palette) -> Dialog {
    dialog::dialog_layer("归档属性", move || tab.show_file_properties.set(false)).child(
        dialog::panel(palette)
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
                            dialog::action(palette, "编辑属性", Action::Confirm, move || {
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
                    .child(dialog::action(
                        palette,
                        "关闭",
                        Action::Cancel,
                        move || tab.show_file_properties.set(false),
                    )),
            ),
    )
}

fn channel_order(tab: RsbTab, palette: Palette) -> View {
    let detection = computed(move || {
        tab.data
            .with(|data| detect_archive_channel_order(&data.ptx))
    });
    let mode = computed(move || tab.data.with(|data| data.document.channel_order_mode));
    let title = t!("rsb-channels-name");
    studio::surface(palette)
        .p(px(12.0))
        .gap(px(9.0))
        .bg(rgb(palette.control))
        .test_id("rsb-file-channel-order")
        .child(label(title.clone(), 13.0, 650, palette.ink))
        .child(
            expressive::connected()
                .role(AccessibilityRole::Group)
                .label(title)
                .children(
                    [
                        (Mode::Auto, t!("rsb-channels-auto"), Edge::First),
                        (Mode::Rgba, "RGBA".into(), Edge::Middle),
                        (Mode::Apple, "Apple".into(), Edge::Last),
                    ]
                    .into_iter()
                    .map(|(choice, name, edge)| {
                        expressive::choice(
                            palette,
                            name,
                            edge,
                            move || mode.get() == choice,
                            move || tab.set_file_channel_order(choice),
                        )
                        .flex_1()
                        .px(px(4.0))
                        .disabled(move || tab.busy())
                    }),
                ),
        )
        .child(dynamic(move || {
            let info = detection.get();
            let (result, detail, color) = match info.inference {
                Inference::Apple => (
                    t!("rsb-channels-apple", count = info.apple_evidence),
                    t!("rsb-channels-apple-hint"),
                    palette.accent_text,
                ),
                Inference::Rgba => {
                    let mut detail = t!("rsb-channels-rgba-hint");
                    if info.disambiguated_palettes > 0 {
                        detail.push(' ');
                        detail.push_str(&t!(
                            "rsb-channels-palette",
                            count = info.disambiguated_palettes
                        ));
                    }
                    (
                        t!("rsb-channels-rgba", count = info.rgba_evidence),
                        detail,
                        palette.accent_text,
                    )
                }
                Inference::Conflicting => (
                    t!("rsb-channels-mixed"),
                    t!(
                        "rsb-channels-mixed-hint",
                        apple = info.apple_evidence,
                        etc = info.rgba_evidence
                    ),
                    palette.warning,
                ),
                Inference::Unknown => (
                    t!("rsb-channels-unknown"),
                    t!("rsb-channels-unknown-hint"),
                    palette.warning,
                ),
            };
            view()
                .gap(px(4.0))
                .child(label(result, 12.0, 550, color))
                .child(label(detail, 11.0, 450, palette.muted).line_height(px(16.0)))
        }))
}

fn multiple_inspector(tab: RsbTab, palette: Palette) -> View {
    let packet = tab.packet.get();
    tab.file_selection
        .with(|selection| {
            tab.data.with(|data| {
                let record = |index| packet_record_ref(&data.document, &data.edits, index);
                // Every selected row belongs to this directory. Folder totals are
                // disjoint and need no recursive traversal or unpacking.
                let mut entries = 0;
                let mut bytes = 0;
                for target in &selection.targets {
                    let (count, size) = match target {
                        RowSelection::Packet(index) => {
                            record(*index).map(|r| (1, u64::from(r.info.rsg_length)))
                        }
                        RowSelection::Directory(path) => packet
                            .as_ref()
                            .map(|p| p.directory_index.directory_summary(path)),
                        RowSelection::File(index) => packet
                            .as_ref()
                            .and_then(|p| p.files.get(*index))
                            .map(|f| (1, f.data.len() as u64)),
                    }
                    .unwrap_or_default();
                    entries += count;
                    bytes += size;
                }
                let paths = selection.targets.iter().filter_map(|target| {
                    Some(match target {
                        RowSelection::Packet(index) => (record(*index)?.info.name.clone(), false),
                        RowSelection::Directory(path) => (path.join("/"), true),
                        RowSelection::File(index) => {
                            (packet.as_ref()?.files.get(*index)?.path.clone(), false)
                        }
                    })
                });
                browser::selection_summary(
                    palette,
                    selection.targets.len(),
                    entries,
                    Some(bytes),
                    paths,
                )
            })
        })
        .child(
            studio::action(
                palette,
                t!("archive-delete-selected"),
                file_menu::DELETE,
                false,
                move || tab.ask_delete_selection(),
            )
            .test_id("archive-delete-selected")
            .disabled(move || tab.busy()),
        )
}

fn selected_inspector(tab: RsbTab, palette: Palette) -> View {
    if tab.multiple_file_targets() {
        return multiple_inspector(tab, palette);
    }
    let packet = tab.packet.get();
    match tab.single_file_target() {
        Some(RowSelection::Packet(index)) => {
            if let Some(record) = tab
                .data
                .with(|data| packet_record(&data.document, &data.edits, index))
            {
                return packet_details(palette, &record).child(
                    studio::action(
                        palette,
                        nsh_core::t!("studio-rsb-packet"),
                        RIGHT,
                        true,
                        move || tab.activate_file_row(RowSelection::Packet(index)),
                    )
                    .test_id("rsb-enter-packet")
                    .disabled(move || tab.busy()),
                );
            }
        }
        Some(RowSelection::Directory(path)) => {
            if let Some(packet) = &packet {
                let (count, size) = packet.directory_index.directory_summary(&path);
                return view()
                    .gap(px(10.0))
                    .child(title(
                        palette,
                        FOLDER,
                        path.last()
                            .cloned()
                            .unwrap_or_else(|| packet.record.info.name.clone()),
                        "包内目录",
                    ))
                    .child(properties(
                        palette,
                        [
                            ("包含文件", count.to_string()),
                            ("总大小", format_bytes(size)),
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
                let kind = if file.is_part1 {
                    "PTX"
                } else {
                    file_kind(path, false)
                };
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
                            .map(|info| (global, info.format, info.pitch))
                    })
                });
                if let Some(info) = &file.part1_info {
                    rows.extend([
                        ("纹理 ID", info.id.to_string()),
                        ("尺寸", format!("{} × {}", info.width, info.height)),
                    ]);
                }
                if let Some((global, code, pitch)) = metadata {
                    rows.extend([
                        ("全局 PTX", format!("#{global}")),
                        ("格式代码", code.to_string()),
                        ("Pitch", pitch.to_string()),
                    ]);
                }
                let name = path.rsplit(['/', '\\']).next().unwrap_or(path).to_owned();
                return view()
                    .gap(px(10.0))
                    .child(title(
                        palette,
                        if file.is_part1 { preview::IMAGE } else { FILE },
                        name,
                        kind,
                    ))
                    .child(dynamic(move || {
                        tab.file_preview
                            .get()
                            .filter(|state| state.file_index() == index)
                            .map(|state| preview::inspector(tab, palette, state))
                    }))
                    .child(properties(palette, rows));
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
            .gap(px(10.0))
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
                card(palette, 16.0)
                    .p(px(12.0))
                    .gap(px(5.0))
                    .bg(rgba(0xd29b4514))
                    .border_color(rgba(0xd29b454d))
                    .child(label("索引警告", 11.0, 700, palette.ink))
                    .children(archive.warnings.iter().take(20).cloned().map(|warning| {
                        label(warning, 10.0, 400, palette.faint).line_height(px(16.0))
                    }))
            }))
    })
}

fn packet_details(palette: Palette, record: &PacketRecord) -> View {
    let mut rows = vec![
        ("包索引", format!("#{}", record.index)),
        ("压缩方式", record.compression_label().into()),
        ("原始大小", format_bytes(record.unpacked_data_size())),
        ("压缩后", format_bytes(record.stored_data_size())),
        ("压缩率", record.ratio_label()),
        ("归档偏移", format!("0x{:08X}", record.info.rsg_offset)),
        ("PTX 数量", record.info.ptx_number.to_string()),
    ];
    if let Some(error) = &record.error {
        rows.push(("头部错误", error.to_string()));
    }
    view()
        .gap(px(10.0))
        .child(title(
            palette,
            PACKAGE,
            record.info.name.clone(),
            "RSG 数据包",
        ))
        .child({
            let raw = record.unpacked_data_size();
            let packed = record.stored_data_size();
            view()
                .gap(px(6.0))
                .child(studio::meter(palette, raw, raw.max(packed), palette.muted))
                .child(studio::meter(
                    palette,
                    packed,
                    raw.max(packed),
                    palette.accent,
                ))
        })
        .child(properties(palette, rows))
}

fn title(palette: Palette, glyph: &'static str, name: String, kind: &'static str) -> View {
    view()
        .rounded(px(16.0))
        .p(px(12.0))
        .flex_row()
        .items_center()
        .gap(px(11.0))
        .bg(rgb(palette.control))
        .child(
            view()
                .w(px(40.0))
                .h(px(40.0))
                .flex_shrink_0()
                .rounded(px(13.0))
                .bg(rgb(palette.accent_soft))
                .items_center()
                .justify_center()
                .child(icon(glyph, palette.on_soft, 19.0)),
        )
        .child(
            view()
                .min_w(px(0.0))
                .gap(px(3.0))
                .child(
                    label(name, 14.0, 650, palette.ink)
                        .line_height(px(18.0))
                        .number_of_lines(1),
                )
                .child(label(kind, 12.0, 460, palette.muted).line_height(px(14.0))),
        )
}

fn properties(palette: Palette, rows: impl IntoIterator<Item = (&'static str, String)>) -> View {
    view().children(
        rows.into_iter()
            .map(|(key, value)| studio::fact(palette, key, value)),
    )
}
