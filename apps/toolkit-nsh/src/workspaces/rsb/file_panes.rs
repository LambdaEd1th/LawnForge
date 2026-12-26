use std::{collections::BTreeMap, sync::Arc};

use nsh_base::{SelectItem, TreeEntry, TreeItem, popover, tree as nsh_tree};
use nsh_core::{
    overlay::{Align, Placement},
    prelude::*,
};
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
    preview, resources,
    session::{RsbTab, RsgEditMode},
};
use crate::ui::{
    CHEVRON_UP as UP, Palette, button, card,
    controls::{action, icon_action},
    dialog::dialog_layer,
    form::input_field,
    icon, label,
    list::live_rows,
    select::{SelectAppearance, select_trigger},
    tree as directory_tree,
};

const SEARCH: &str = "M16 10a6 6 0 1 1-12 0 6 6 0 0 1 12 0Zm-1.5 4.5L21 21";
const CLEAR: &str = "m6 6 12 12M18 6 6 18";

pub(super) fn address(tab: RsbTab, palette: Palette, host_width: f32) -> View {
    view()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .px(px(14.0))
        .py(px(8.0))
        .bg(rgb(if palette.dark {
            palette.control
        } else {
            palette.card
        }))
        .border_b_1()
        .border_color(rgb(palette.border))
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
        .child((host_width > 700.0).then(|| search_box(tab, palette, 280.0, element_ref())))
}

fn search_box(tab: RsbTab, palette: Palette, width: f32, focus: ElementRef) -> View {
    card(palette, 12.0)
        .w(px(width))
        .h(px(40.0))
        .flex_row()
        .items_center()
        .gap(px(7.0))
        .px(px(10.0))
        .child(icon(SEARCH, palette.faint, 15.0).flex_shrink_0())
        .child(
            input_field(palette, "搜索当前位置", tab.packet_query, move || {
                tab.refilter_files()
            })
            .flex_1()
            .h(px(38.0))
            .px(px(0.0))
            .border(px(0.0))
            .bg(rgba(0))
            .text_size(px(11.0))
            .role(AccessibilityRole::Search)
            .element_ref(&focus)
            .test_id("rsb-file-search"),
        )
        .child(when(
            move || tab.packet_query.with(|query| !query.is_empty()),
            move || {
                icon_action(palette, "清除搜索", CLEAR, move || {
                    batch(|| {
                        tab.packet_query.set(String::new());
                        tab.refilter_files();
                    });
                    focus.focus();
                })
                .size(px(22.0))
            },
        ))
}

pub(super) fn drawer_search(tab: RsbTab, palette: Palette, host_width: f32) -> impl IntoElement {
    compact_search(
        tab,
        palette,
        host_width,
        action(palette, "搜索当前位置", || {})
            .justify_start()
            .test_id("rsb-file-search-in-drawer"),
    )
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
        .rounded(px(12.0))
        .border_1()
        .border_color(rgba(0))
        .flex_shrink_0()
        .focusable(true)
        .hover(move |s| s.bg(rgb(palette.accent_soft)))
        .disabled_style(|s| s.opacity(0.36))
        .child(label(title, 11.0, weight, color).number_of_lines(1))
}

pub(super) fn toolbar(tab: RsbTab, palette: Palette, host_width: f32, show_details: bool) -> View {
    const FILTERS: [(&str, &str); 4] = [
        ("all", "全部项目"),
        ("packet", "RSG 包"),
        ("directory", "文件夹"),
        ("file", "文件"),
    ];

    view()
        .min_h(px(47.0))
        .flex_shrink_0()
        .items_center()
        .flex_row()
        .px(px(14.0))
        .py(px(5.0))
        .gap(px(10.0))
        .bg(rgb(if palette.dark {
            palette.control
        } else {
            palette.card
        }))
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
        .child(dynamic(move || {
            let text = match tab.file_selection.get() {
                Some(RowSelection::Packet(_)) => "已选择 RSG 包",
                Some(RowSelection::Directory(_)) => "已选择文件夹",
                Some(RowSelection::File(_)) => "已选择文件",
                None => "未选择项目",
            };
            label(text, 11.0, 400, palette.muted)
                .flex_1()
                .number_of_lines(1)
        }))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .flex_shrink_0()
                .child((host_width <= 700.0).then(|| {
                    when(
                        move || tab.packet_query.with(|query| !query.is_empty()),
                        move || {
                            compact_search(
                                tab,
                                palette,
                                host_width,
                                icon_action(palette, "搜索当前位置", SEARCH, || {})
                                    .test_id("rsb-file-search-open"),
                            )
                        },
                    )
                }))
                .child(
                    browser_action(palette, "提取", palette.muted, 720, move || {
                        tab.extract_physical_selection()
                    })
                    .test_id("rsb-extract-selected")
                    .disabled(move || tab.busy() || tab.file_selection.with(Option::is_none)),
                )
                // With a touch selection, retain the explicit Open shortcut;
                // without one the compact bar matches the legacy two actions.
                .child((host_width <= 700.0).then(|| {
                    when(
                        move || tab.can_open_file_item(),
                        move || {
                            browser_action(palette, "打开", palette.muted, 720, move || {
                                if let Some(target) = tab.file_selection.get_untracked() {
                                    tab.activate_file_row(target);
                                }
                            })
                            .test_id("rsb-activate-selected")
                        },
                    )
                }))
                .child(
                    browser_action(palette, "属性", palette.muted, 720, move || {
                        if show_details && tab.selected_packet().is_some() {
                            tab.open_rsg_dialog(RsgEditMode::Properties);
                        } else if show_details && tab.can_edit_packet_file() {
                            tab.open_file_attributes();
                        } else {
                            tab.show_file_properties.set(true);
                        }
                    })
                    .test_id("rsb-show-file-properties")
                    // Without the inline inspector this is also the way to
                    // inspect the archive itself, even before selecting a row.
                    .disabled(move || show_details && tab.file_selection.with(Option::is_none)),
                ),
        )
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
    const DETAILS: &str = "M4 6h10m4 0h2M4 12h2m4 0h10M4 18h7m4 0h5M14 4v4M6 10v4m5 2v4";
    view()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .p(px(12.0))
        .gap(px(10.0))
        .bg(rgb(inspector_surface(palette)))
        .test_id("rsb-file-inspector")
        .role(AccessibilityRole::Region)
        .label("详情")
        .child(
            card(palette, 16.0)
                .p(px(12.0))
                .gap(px(3.0))
                .flex_shrink_0()
                .bg(rgba((palette.control << 8) | 0xc7))
                .shadow([BoxShadow {
                    offset_y: px(1.0),
                    color: rgba(0xffffff6b).into(),
                    inset: true,
                    ..Default::default()
                }])
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(9.0))
                        .child(icon(DETAILS, palette.accent_text, 16.0))
                        .child(
                            label("详情", 15.0, 600, palette.ink)
                                .line_height(px(21.0))
                                .letter_spacing(px(-0.3)),
                        ),
                )
                .child(
                    label("当前归档与所选项目", 11.0, 400, palette.faint)
                        .line_height(px(16.0))
                        .number_of_lines(1),
                ),
        )
        .child(
            scroll().flex_1().min_h(px(0.0)).w_full().child(
                view()
                    .pr(px(3.0))
                    .gap(px(10.0))
                    .child(channel_order(tab, palette))
                    .child(dynamic(move || selected_inspector(tab, palette))),
            ),
        )
}

fn inspector_surface(palette: Palette) -> u32 {
    if palette.dark {
        palette.control
    } else {
        palette.card
    }
}

pub(super) fn properties_dialog(tab: RsbTab, palette: Palette) -> Dialog {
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
    let surface = inspector_surface(palette);
    let text = computed(move || {
        let result = detection.get();
        match result.inference {
            Inference::Apple => (
                format!("自动识别为 Apple · {} 个 PVRTC 标记", result.apple_evidence),
                "自动模式将 RGBA8888 按 BGRA 存储顺序处理。".to_string(),
                palette.accent_text,
            ),
            Inference::Rgba => {
                let palette_note = if result.disambiguated_palettes > 0 {
                    format!(
                        "，其中 {} 个代码 30 已识别为 ETC1 Palette",
                        result.disambiguated_palettes
                    )
                } else {
                    String::new()
                };
                (
                    format!(
                        "自动识别为 RGBA · {} 个 ETC 标记{palette_note}",
                        result.rgba_evidence
                    ),
                    "自动模式将普通纹理保持为 RGBA 顺序。".to_string(),
                    palette.accent_text,
                )
            }
            Inference::Conflicting => (
                "检测到混合平台格式 · 自动使用 RGBA".into(),
                format!(
                    "Apple {} 个 · ETC {} 个；可在此手动覆盖。",
                    result.apple_evidence, result.rgba_evidence
                ),
                0xb47a35,
            ),
            Inference::Unknown => (
                "没有可用于判断平台的纹理 · 自动使用 RGBA".into(),
                "仅有 RGBA8888 等通用格式时无法从数据本身可靠判断。".into(),
                0xb47a35,
            ),
        }
    });
    card(palette, 16.0)
        .p(px(12.0))
        .gap(px(10.0))
        .bg(rgba((surface << 8) | 0xdb))
        .test_id("rsb-file-channel-order")
        .child(
            view()
                .gap(px(4.0))
                .child(label("纹理通道顺序", 11.0, 750, palette.ink).line_height(px(16.0)))
                .child(dynamic(move || {
                    let (result, _, color) = text.get();
                    label(result, 10.0, 400, color).line_height(px(14.5))
                })),
        )
        .child(
            card(palette, 12.0)
                .flex_row()
                .role(AccessibilityRole::Group)
                .label("纹理通道顺序")
                .bg(rgba((palette.control << 8) | 0xc7))
                .p(px(3.0))
                .gap(px(4.0))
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
                            .min_w(px(0.0))
                            .h(px(28.0))
                            .rounded(px(9.0))
                            .accessibility_state(move || AccessibilityState {
                                pressed: Some(if mode.get() == choice {
                                    nsh_core::Checked::True
                                } else {
                                    nsh_core::Checked::False
                                }),
                                ..Default::default()
                            })
                            .bg(move || {
                                if mode.get() == choice {
                                    rgb(surface)
                                } else {
                                    rgba(0)
                                }
                            })
                            .disabled(move || tab.busy())
                            .child(
                                label(name, 10.0, 700, palette.faint)
                                    .text_color(move || {
                                        rgb(if mode.get() == choice {
                                            palette.accent_text
                                        } else {
                                            palette.faint
                                        })
                                    })
                                    .number_of_lines(1),
                            )
                    }),
                ),
        )
        .child(dynamic(move || {
            label(
                text.with(|(_, detail, _)| detail.clone()),
                10.0,
                400,
                palette.faint,
            )
            .line_height(px(15.5))
        }))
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
                    .child(title(palette, FILE, name, kind))
                    .child(properties(palette, rows))
                    .child(dynamic(move || {
                        tab.file_preview
                            .get()
                            .filter(|state| state.file_index() == index)
                            .map(|state| inspector_preview(tab, palette, state))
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

fn inspector_preview(tab: RsbTab, palette: Palette, state: PtxPreviewState) -> View {
    const IMAGE: &str = "M4 4h16v16H4V4Zm0 12 5-5 4 4 2-2 5 5M15.5 8.5h.01";
    match state {
        PtxPreviewState::Loading { .. } => card(palette, 15.0)
            .h(px(168.0))
            .gap(px(7.0))
            .items_center()
            .justify_center()
            .bg(rgb(inspector_surface(palette)))
            .child(icon(IMAGE, palette.faint, 16.0))
            .child(label("正在生成纹理预览…", 9.0, 700, palette.ink)),
        PtxPreviewState::Error { message, .. } => card(palette, 16.0)
            .px(px(12.0))
            .py(px(18.0))
            .gap(px(5.0))
            .items_center()
            .bg(rgba(0xc9676712))
            .border_color(rgba(0xc9676747))
            .child(icon(IMAGE, 0xb65c5c, 16.0))
            .child(label("无法预览此纹理", 11.0, 700, palette.ink))
            .child(
                label(message, 10.0, 400, palette.faint)
                    .line_height(px(15.5))
                    .text_center(),
            ),
        PtxPreviewState::Ready(decoded) => {
            let dimensions = format!("{} × {}", decoded.width, decoded.height);
            let mut metadata = vec![dimensions];
            if decoded.rendered_width != decoded.width || decoded.rendered_height != decoded.height
            {
                metadata.push(format!(
                    "预览 {} × {}",
                    decoded.rendered_width, decoded.rendered_height
                ));
            }
            metadata.extend([
                format!("{} PTX", format_bytes(decoded.payload_size as u64)),
                format!("Global #{}", decoded.global_index),
            ]);
            view()
                .gap(px(8.0))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .gap(px(8.0))
                        .px(px(2.0))
                        .child(
                            view()
                                .min_w(px(0.0))
                                .gap(px(2.0))
                                .child(label("纹理预览", 11.0, 700, palette.ink))
                                .child(
                                    label(decoded.format, 9.0, 400, palette.faint)
                                        .number_of_lines(1),
                                ),
                        )
                        .child(
                            button("放大预览", move || tab.open_file_preview())
                                .h(px(25.0))
                                .px(px(8.0))
                                .rounded(px(8.0))
                                .border_1()
                                .border_color(rgb(palette.border))
                                .bg(rgb(inspector_surface(palette)))
                                .flex_shrink_0()
                                .focusable(true)
                                .disabled(move || tab.busy())
                                .child(label("放大", 10.0, 700, palette.accent_text)),
                        ),
                )
                .child(preview::thumbnail(tab, palette, decoded.asset))
                .child(view().flex_row().flex_wrap().gap(px(4.0)).children(
                    metadata.into_iter().map(|value| {
                        label(value, 9.0, 400, palette.faint)
                            .px(px(6.0))
                            .py(px(4.0))
                            .rounded_full()
                            .bg(rgb(palette.control))
                    }),
                ))
                .child(
                    view().items_end().child(
                        action(palette, "导出 PNG", move || tab.export_file_png())
                            .h(px(25.0))
                            .disabled(move || tab.busy()),
                    ),
                )
        }
    }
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
        .child(properties(palette, rows))
        .child(
            card(palette, 16.0)
                .p(px(12.0))
                .gap(px(5.0))
                .bg(rgba((inspector_surface(palette) << 8) | 0xbf))
                .child(label("双击打开", 11.0, 700, palette.ink))
                .child(
                    label(
                        "进入数据包时才会执行 zlib 解压并读取文件列表。",
                        10.0,
                        400,
                        palette.faint,
                    )
                    .line_height(px(16.0)),
                ),
        )
}

fn title(palette: Palette, glyph: &'static str, name: String, kind: &'static str) -> View {
    card(palette, 16.0)
        .p(px(12.0))
        .flex_row()
        .items_center()
        .gap(px(11.0))
        .bg(rgba((palette.control << 8) | 0x9e))
        .child(
            view()
                .w(px(40.0))
                .h(px(40.0))
                .flex_shrink_0()
                .rounded(px(13.0))
                .bg(rgb(palette.accent_soft))
                .items_center()
                .justify_center()
                .child(icon(glyph, palette.faint, 19.0)),
        )
        .child(
            view()
                .min_w(px(0.0))
                .gap(px(3.0))
                .child(
                    label(name, 11.0, 750, palette.ink)
                        .line_height(px(13.0))
                        .number_of_lines(1),
                )
                .child(label(kind, 10.0, 400, palette.faint).line_height(px(14.0))),
        )
}

fn properties(palette: Palette, rows: impl IntoIterator<Item = (&'static str, String)>) -> View {
    card(palette, 16.0)
        .overflow_hidden()
        .gap(px(1.0))
        .bg(rgb(palette.border))
        .children(rows.into_iter().map(|(key, value)| {
            view()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .px(px(10.0))
                .h(px(38.0))
                .bg(rgba((inspector_surface(palette) << 8) | 0xed))
                .min_w(px(0.0))
                .child(
                    label(key, 10.0, 400, palette.faint)
                        .w(px(80.0))
                        .flex_shrink_0(),
                )
                .child(
                    view()
                        .min_w(px(0.0))
                        .flex_1()
                        .tooltip(
                            nsh_base::tooltip().child(
                                card(palette, 8.0)
                                    .max_w(px(360.0))
                                    .px(px(8.0))
                                    .py(px(6.0))
                                    .child(label(value.clone(), 11.0, 400, palette.ink)),
                            ),
                        )
                        .child(
                            label(value, 11.0, 650, palette.ink)
                                .number_of_lines(1)
                                .text_right(),
                        ),
                )
        }))
}
