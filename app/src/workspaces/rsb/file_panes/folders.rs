use super::*;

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

pub(in crate::workspaces::rsb) fn tree(tab: RsbTab, palette: Palette) -> View {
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
