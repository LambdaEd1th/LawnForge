//! Project staged files and documents into a bounded folder tree.
use super::*;

#[derive(Clone, PartialEq)]
pub(super) enum Row {
    Folder {
        name: String,
        path: String,
        depth: usize,
        count: usize,
        selected: usize,
        collapsed: bool,
    },
    File {
        item: FileListItem,
        name: String,
        depth: usize,
        selected: bool,
    },
}

impl Row {
    pub(super) fn key(&self) -> SharedString {
        match self {
            Self::Folder { path, .. } => format!("folder:{path}").into(),
            Self::File { item, .. } => file_row_key(item.key),
        }
    }

    pub(super) fn name(&self) -> &str {
        match self {
            Self::Folder { name, .. } | Self::File { name, .. } => name,
        }
    }

    pub(super) fn depth(&self) -> usize {
        match self {
            Self::Folder { depth, .. } | Self::File { depth, .. } => *depth,
        }
    }
}

pub(super) fn file_row_key(key: FileListKey) -> SharedString {
    match key {
        FileListKey::File(id) => format!("file:{id}").into(),
        FileListKey::Tab(id) => format!("tab:{id}").into(),
    }
}

/// Flat arena avoids recursion through paths supplied by a dropped folder.
#[derive(Default)]
struct Directory {
    path: String,
    children: BTreeMap<(String, String), usize>,
    files: Vec<(String, FileListItem)>,
    count: usize,
    selected: usize,
}

fn path_parts(path: &str) -> impl Iterator<Item = &str> {
    path.split(['/', '\\']).filter(|part| !part.is_empty())
}

pub(super) fn in_folder(path: &str, folder: &str) -> bool {
    let mut parts = path_parts(path);
    path_parts(folder).all(|part| parts.next() == Some(part)) && parts.next().is_some()
}

pub(super) fn matches_query(item: &FileListItem, needle: &str) -> bool {
    needle.is_empty()
        || item.path.to_lowercase().contains(needle)
        || item.detail.to_lowercase().contains(needle)
}

pub(super) fn tree_rows(
    items: &[FileListItem],
    selected: &HashSet<FileListKey>,
    collapsed: &HashSet<String>,
) -> Vec<Row> {
    let mut directories = vec![Directory::default()];
    for item in items {
        let mut parts = path_parts(&item.path).peekable();
        let mut directory = 0;
        let mut depth = 0;
        while let Some(part) = parts.next() {
            if parts.peek().is_none() || depth == MAX_TREE_FOLDER_DEPTH {
                // NSH flattens nested items recursively. Keep unusual dropped
                // paths accessible as files without making a deep widget tree.
                let name = std::iter::once(part)
                    .chain(parts)
                    .collect::<Vec<_>>()
                    .join("/");
                directories[directory].files.push((name, item.clone()));
                break;
            }
            let key = (part.to_lowercase(), part.to_owned());
            let child = if let Some(child) = directories[directory].children.get(&key) {
                *child
            } else {
                let child = directories.len();
                let parent = &directories[directory].path;
                let path = if parent.is_empty() {
                    part.to_owned()
                } else {
                    format!("{parent}/{part}")
                };
                directories.push(Directory {
                    path,
                    ..Directory::default()
                });
                directories[directory].children.insert(key, child);
                child
            };
            directory = child;
            depth += 1;
            directories[directory].count += 1;
            directories[directory].selected += usize::from(selected.contains(&item.key));
        }
    }
    for directory in &mut directories {
        directory
            .files
            .sort_by_cached_key(|(name, _)| name.to_lowercase());
    }

    enum Visit<'a> {
        Folder(&'a str, usize, usize),
        File(&'a str, &'a FileListItem, usize),
    }
    fn push_children<'a>(queue: &mut Vec<Visit<'a>>, directory: &'a Directory, depth: usize) {
        queue.extend(
            directory
                .files
                .iter()
                .rev()
                .map(|(name, item)| Visit::File(name, item, depth)),
        );
        queue.extend(
            directory
                .children
                .iter()
                .rev()
                .map(|((_, name), &child)| Visit::Folder(name, child, depth)),
        );
    }

    let mut queue = Vec::new();
    push_children(&mut queue, &directories[0], 0);
    let mut rows = Vec::new();
    while let Some(row) = queue.pop() {
        match row {
            Visit::Folder(name, child, depth) => {
                let folder = &directories[child];
                let closed = collapsed.contains(&folder.path);
                rows.push(Row::Folder {
                    name: name.to_owned(),
                    path: folder.path.clone(),
                    depth,
                    count: folder.count,
                    selected: folder.selected,
                    collapsed: closed,
                });
                if !closed {
                    push_children(&mut queue, folder, depth + 1);
                }
            }
            Visit::File(name, item, depth) => rows.push(Row::File {
                item: item.clone(),
                name: name.to_owned(),
                depth,
                selected: selected.contains(&item.key),
            }),
        }
    }
    rows
}

pub(super) fn tree_items(rows: &[Row]) -> Vec<TreeItem> {
    fn level(rows: &[Row], next: &mut usize, depth: usize) -> Vec<TreeItem> {
        let mut items = Vec::new();
        while let Some(row) = rows.get(*next).filter(|row| row.depth() == depth) {
            *next += 1;
            let item = TreeItem::new(row.key(), row.name().to_owned());
            items.push(if matches!(row, Row::Folder { .. }) {
                item.children(level(rows, next, depth + 1))
            } else {
                item
            });
        }
        items
    }
    level(rows, &mut 0, 0)
}

/// The native Tree needs the complete projection to expand folders. Size the
/// compact drawer from the visible preorder rows without replacing that tree.
pub(super) fn compact_height(rows: &[Row], collapsed: &HashSet<String>) -> f32 {
    if rows.is_empty() {
        return COMPACT_CHROME_HEIGHT + EMPTY_HEIGHT;
    }
    let mut hidden_below = None;
    let mut height = COMPACT_CHROME_HEIGHT;
    for row in rows {
        let depth = row.depth();
        if hidden_below.is_some_and(|folder_depth| depth > folder_depth) {
            continue;
        }
        hidden_below = match row {
            Row::Folder { path, .. } if collapsed.contains(path) => Some(depth),
            _ => None,
        };
        height += ROW_HEIGHT;
        if height >= SHEET_HEIGHT_CAP {
            return SHEET_HEIGHT_CAP;
        }
    }
    height
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: u64, path: &str, detail: &str) -> FileListItem {
        FileListItem {
            key: FileListKey::File(id),
            path: path.into(),
            detail: detail.into(),
            active: false,
            dirty: false,
            open: false,
        }
    }

    #[test]
    fn folders_precede_files_and_keep_a_stable_path_when_collapsed() {
        let items = vec![
            item(1, "top.json", "JSON"),
            item(2, "Zone/first.json", "JSON"),
            item(3, "Zone\\Child\\nested.rton", "RTON"),
            item(4, "alphabet/file.json", "JSON"),
        ];
        let selected = HashSet::from([FileListKey::File(2)]);
        let rows = tree_rows(&items, &selected, &HashSet::new());
        assert!(matches!(&rows[0], Row::Folder { path, depth: 0, .. } if path == "alphabet"));
        assert!(
            matches!(&rows[2], Row::Folder { path, count: 2, selected: 1, .. } if path == "Zone")
        );
        assert!(matches!(&rows[3], Row::Folder { path, depth: 1, .. } if path == "Zone/Child"));
        assert!(matches!(&rows[4], Row::File { name, depth: 2, .. } if name == "nested.rton"));
        let collapsed = tree_rows(&items, &selected, &HashSet::from(["Zone".into()]));
        assert!(matches!(
            &collapsed[2],
            Row::Folder {
                collapsed: true,
                count: 2,
                selected: 1,
                ..
            }
        ));
        assert!(rows[2].key() == collapsed[2].key());
        assert!(matches!(&collapsed[3], Row::File { name, depth: 0, .. } if name == "top.json"));
    }

    #[test]
    fn subtree_matching_uses_path_components_and_search_matches_details() {
        assert!(in_folder("parent\\child/one.rton", "parent/child"));
        assert!(!in_folder("parent/child-other/one.rton", "parent/child"));
        assert!(!in_folder("parent/child", "parent/child"));
        let file = item(1, "World/Foo.tml", "2 KiB · TOML · unopened");
        assert!(matches_query(&file, "world/"));
        assert!(matches_query(&file, "unopened"));
        assert!(!matches_query(&file, "rton"));
    }

    #[test]
    fn compact_drawer_counts_only_visible_rows_and_clamps_long_lists() {
        let children = [
            item(1, "Root/Child/a.json", "JSON"),
            item(2, "Root/Child/b.json", "JSON"),
            item(3, "Root/other.toml", "TOML"),
            item(4, "top.json", "JSON"),
        ];
        let unselected = HashSet::new();
        let expanded = HashSet::new();
        let rows = tree_rows(&children, &unselected, &expanded);
        assert_eq!(compact_height(&rows, &expanded), 556.5);
        assert_eq!(
            compact_height(&rows, &HashSet::from(["Root/Child".into()])),
            448.5
        );
        assert_eq!(
            compact_height(&rows, &HashSet::from(["Root".into(), "Root/Child".into()])),
            340.5
        );
        assert_eq!(compact_height(&[], &expanded), 276.5);

        let many = (0..100)
            .map(|id| item(id, &format!("file-{id}.json"), "JSON"))
            .collect::<Vec<_>>();
        assert_eq!(
            compact_height(&tree_rows(&many, &unselected, &expanded), &expanded),
            640.0
        );
    }

    #[test]
    fn native_tree_uses_stable_ids_and_bounds_dropped_path_depth() {
        let long = format!(
            "{}nested.rton",
            "folder/".repeat(MAX_TREE_FOLDER_DEPTH + 10)
        );
        let items = vec![item(3, "Zone/same.json", "JSON"), item(4, &long, "RTON")];
        let rows = tree_rows(&items, &HashSet::new(), &HashSet::new());
        let nodes = tree_items(&rows);
        assert_eq!(nodes[0].id.as_str(), "folder:folder");
        assert_eq!(nodes[1].id.as_str(), "folder:Zone");
        assert_eq!(nodes[1].children[0].id.as_str(), "file:3");
        let mut node = &nodes[0];
        for _ in 0..MAX_TREE_FOLDER_DEPTH {
            assert_eq!(node.children.len(), 1);
            node = &node.children[0];
        }
        assert!(node.children.is_empty());
        assert_eq!(node.id.as_str(), "file:4");
        assert!(node.label.as_str().ends_with("/nested.rton"));
        assert_ne!(file_row_key(FileListKey::Tab(3)), nodes[1].children[0].id);
    }
}
