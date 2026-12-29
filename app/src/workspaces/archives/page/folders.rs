//! Directory tree, including explicit empty directories.
use super::*;

pub(super) fn directory_tree(state: Workspace, tab: Tab, palette: Palette) -> View {
    let directories = computed(move || {
        tab.doc
            .with(|doc| Arc::new(doc.catalog.directories.iter().cloned().collect::<Vec<_>>()))
    });
    let items = computed(move || {
        let root = nsh_core::t!("archive-root");
        directories.with(|paths| archive_tree_items(paths, &root))
    });
    let collapsed = tab.collapsed;
    studio::surface(palette)
        .min_h(px(0.0))
        .overflow_hidden()
        .test_id("archive-directories")
        .child(
            browser::panel_title(palette, nsh_core::t!("studio-folders"), TREE).child(dynamic(
                move || {
                    studio::badge(palette, directories.with(|paths| paths.len()).to_string())
                        .test_id("archive-directory-count")
                },
            )),
        )
        .child(dynamic(move || {
            let Some((items, folders)) = items.get() else {
                return view()
                    .flex_1()
                    .min_h(px(0.0))
                    .p(px(7.0))
                    .child(directory_button(
                        state,
                        tab,
                        palette,
                        String::new(),
                        false,
                        None,
                    ))
                    .child(live_rows(
                        move || directories.with(|dirs| dirs.len()),
                        browser::tree::ROW_HEIGHT,
                        move |row| {
                            directories
                                .with(|dirs| dirs.get(row).cloned())
                                .map_or_else(view, |path| {
                                    directory_button(state, tab, palette, path, false, None)
                                })
                        },
                    ))
                    .into_element();
            };
            let branches = folders.clone();
            tree()
                .items(items)
                .item_class(FOCUS_CLASS)
                .list_style(|style| style.p(px(7.0)))
                .test_id("archive-native-tree")
                .accessibility_label(nsh_core::t!("archive-tree"))
                .flex_1()
                .min_h(px(0.0))
                .expanded(move || {
                    Some(collapsed.with(|closed| {
                        folders
                            .iter()
                            .filter(|id| !closed.contains(id.as_ref()))
                            .cloned()
                            .collect::<Vec<_>>()
                    }))
                })
                .on_expanded_change(move |opened: &Vec<SharedString>| {
                    let opened: HashSet<&str> = opened.iter().map(SharedString::as_ref).collect();
                    collapsed.set(
                        branches
                            .iter()
                            .filter(|id| !opened.contains(id.as_ref()))
                            .map(ToString::to_string)
                            .collect(),
                    );
                })
                .selected(move || SelectValue::from(tab.directory.get()))
                .on_selected_change(move |path: &SharedString| {
                    tab.navigate(state.kind, path.to_string())
                })
                .render_item(move |entry: &TreeEntry| {
                    styled_archive_tree_row(state, tab, palette, collapsed, entry)
                })
                .into_element()
        }))
}

fn archive_tree_items(
    paths: &[String],
    root: &str,
) -> Option<(Vec<TreeItem>, Arc<Vec<SharedString>>)> {
    if paths.len() >= NODE_LIMIT {
        return None;
    }
    let mut children = BTreeMap::<&str, Vec<&str>>::new();
    for path in paths {
        children.entry(parent(path)).or_default().push(path);
    }
    let items = bounded_items("", paths.len() + 1, |path| {
        let label = if path.is_empty() { root } else { leaf(path) };
        Some((label, children.get(path).into_iter().flatten().copied()))
    })?;
    Some((
        items,
        Arc::new(
            children
                .keys()
                .map(|path| SharedString::from((*path).to_owned()))
                .collect(),
        ),
    ))
}

#[cfg(test)]
#[test]
fn archive_directory_tree_preserves_paths_and_includes_empty_directories() {
    let paths = ["audio", "audio/empty", "images"].map(String::from);
    let (items, opened) = archive_tree_items(&paths, "Archive root").unwrap();
    let root = &items[0];
    assert_eq!(root.label.as_ref(), "Archive root");
    assert_eq!(root.children[0].id.as_ref(), "audio");
    assert_eq!(root.children[0].children[0].id.as_ref(), "audio/empty");
    assert!(root.children[0].children[0].children.is_empty());
    assert_eq!(root.children[1].id.as_ref(), "images");
    assert_eq!(
        opened.iter().map(SharedString::as_ref).collect::<Vec<_>>(),
        ["", "audio"]
    );
    assert!(archive_tree_items(&["missing/parent".into()], "Archive root").is_none());
}

fn styled_archive_tree_row(
    state: Workspace,
    tab: Tab,
    palette: Palette,
    collapsed: Signal<BTreeSet<String>>,
    entry: &TreeEntry,
) -> View {
    let toggle = entry.folder.then(|| {
        let path = entry.id.to_string();
        let key = path.clone();
        browser::tree::disclosure(
            palette,
            "archive-directory-toggle",
            move || collapsed.with(|closed| !closed.contains(&path)),
            move || {
                collapsed.update(|closed| {
                    if !closed.remove(&key) {
                        closed.insert(key.clone());
                    }
                });
            },
        )
    });
    directory_button(state, tab, palette, entry.id.to_string(), true, toggle)
}

fn directory_button(
    state: Workspace,
    tab: Tab,
    palette: Palette,
    path: String,
    native: bool,
    toggle: Option<View>,
) -> View {
    let root = path.is_empty();
    let current = path.clone();
    browser::tree::DirectoryRow {
        name: if root {
            nsh_core::t!("archive-root")
        } else {
            leaf(&path).to_owned()
        },
        glyph: if root { ARCHIVE } else { FOLDER },
        depth: if root { 0 } else { path.split('/').count() },
        count: None,
        native,
    }
    .render(
        palette,
        move || tab.directory.with(|dir| *dir == current),
        move || tab.navigate(state.kind, path.clone()),
        toggle,
    )
}
