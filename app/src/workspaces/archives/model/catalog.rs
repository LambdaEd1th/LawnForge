//! Immutable catalog shared by PAK and DZip. Search never reorders storage.
use super::{
    Data, EntryRow, Kind, Row, RowDetail, Scope, Selection, Target, contains_path, leaf,
    normalized, parent,
};
use lawnforge_browser::{BrowserSort, BrowserSortKey, compare_text};
use pak_archive::PakEntryKind;
use std::{
    cmp::Ordering,
    collections::{BTreeMap, BTreeSet, HashSet},
    sync::{Arc, OnceLock},
};

pub(in crate::workspaces::archives) struct Catalog {
    search: OnceLock<SearchIndex>,
    page_size: usize,
    pub entries: Vec<Row>,
    pub directories: BTreeSet<String>,
    pub size: u64,
    pub packed: Option<u64>,
    folders: BTreeMap<String, Vec<Row>>,
}

impl Catalog {
    pub(super) fn new(data: &Data) -> Self {
        let entries: Vec<Row> = match data {
            Data::Pak(archive) => archive
                .entries()
                .iter()
                .enumerate()
                .map(|(id, entry)| {
                    let path = normalized(&entry.path().to_string_lossy());
                    Arc::new(EntryRow {
                        // Explicit TV ZIP directories have the same identity in searches
                        // and in their parent's listing.
                        target: if entry.kind() == PakEntryKind::Directory {
                            Target::Directory(path.clone())
                        } else {
                            Target::Entry(id as u64)
                        },
                        path,
                        kind: entry.kind(),
                        size: entry.data().len() as u64,
                        packed: None,
                        compression: None,
                        volume: None,
                        // Format timestamps only for rows in the viewport.
                        detail: match entry.zip_metadata() {
                            Some(meta) => RowDetail::Zip(meta.compression()),
                            None => RowDetail::Pak(entry.timestamp()),
                        },
                    })
                })
                .collect(),
            Data::Dzip(draft) => draft
                .entries
                .iter()
                .map(|entry| {
                    Arc::new(EntryRow {
                        target: Target::Entry(entry.id),
                        path: normalized(&entry.path),
                        kind: PakEntryKind::File,
                        size: entry.size,
                        packed: entry.packed_size,
                        compression: Some(entry.compression),
                        volume: Some(entry.volume),
                        detail: RowDetail::Dzip,
                    })
                })
                .collect(),
        };

        #[derive(Default)]
        struct Aggregate {
            count: usize,
            size: u64,
            packed: Option<u64>,
            volume: Option<u16>,
        }
        let mut aggregates = BTreeMap::<String, Aggregate>::new();
        let mut folders = BTreeMap::<String, Vec<Row>>::new();
        let mut size = 0_u64;
        let mut packed = Some(0_u64);
        for row in &entries {
            if row.kind == PakEntryKind::Directory {
                aggregates.entry(row.path.clone()).or_default();
            } else {
                size = size.saturating_add(row.size);
                packed = packed
                    .zip(row.packed)
                    .map(|(total, next)| total.saturating_add(next));
                folders
                    .entry(parent(&row.path).to_owned())
                    .or_default()
                    .push(row.clone());
            }
            let mut folder = parent(&row.path);
            while !folder.is_empty() {
                let info = aggregates
                    .entry(folder.into())
                    .or_insert_with(|| Aggregate {
                        packed: Some(0),
                        volume: row.volume,
                        ..Default::default()
                    });
                info.count += 1;
                info.size = info.size.saturating_add(row.size);
                info.packed = info
                    .packed
                    .zip(row.packed)
                    .map(|(total, next)| total.saturating_add(next));
                if info.volume != row.volume {
                    info.volume = None;
                }
                folder = parent(folder);
            }
        }
        let directories = aggregates.keys().cloned().collect();
        for (path, info) in aggregates {
            folders
                .entry(parent(&path).to_owned())
                .or_default()
                .push(Arc::new(EntryRow {
                    target: Target::Directory(path.clone()),
                    path,
                    kind: PakEntryKind::Directory,
                    size: info.size,
                    packed: info.packed,
                    compression: None,
                    volume: info.volume,
                    detail: RowDetail::Folder(info.count),
                }));
        }
        Self {
            search: OnceLock::new(),
            page_size: match data {
                Data::Pak(_) => Kind::Pak.page_size(),
                Data::Dzip(_) => Kind::Dzip.page_size(),
            },
            entries,
            directories,
            size,
            packed,
            folders,
        }
    }

    pub fn rows(&self, directory: &str, query: &str, sort: BrowserSort, scope: Scope) -> Vec<Row> {
        let query = query.trim().to_ascii_lowercase();
        if query.is_empty() && scope == Scope::Directory {
            let mut rows = self.folders.get(directory).cloned().unwrap_or_default();
            sort_rows(&mut rows, sort);
            return rows;
        }

        // Sorting a million entries to show one exact hit is expensive.
        // Only build an order for a column and direction once a query
        // actually needs more than a page. Edits replace the whole catalog.
        let index = self.search.get();
        if index.is_none_or(|index| index.order(sort).get().is_none()) {
            let mut rows = self
                .entries
                .iter()
                .enumerate()
                .filter(|(_, row)| scope.includes(row))
                .filter(|(i, row)| {
                    query.is_empty()
                        || match index {
                            Some(index) => index.paths[*i].contains(&query),
                            None => row.path.to_ascii_lowercase().contains(&query),
                        }
                })
                .take(self.page_size + 1)
                .map(|(_, row)| row.clone())
                .collect::<Vec<_>>();
            if rows.len() <= self.page_size {
                sort_rows(&mut rows, sort);
                return rows;
            }
        }
        self.search
            .get_or_init(|| SearchIndex::new(&self.entries))
            .find(&self.entries, &query, scope, sort)
    }

    pub fn path(&self, target: &Target) -> Option<String> {
        match target {
            Target::Entry(_) => self
                .entries
                .iter()
                .find(|row| &row.target == target)
                .map(|row| row.path.clone()),
            Target::Directory(path) => Some(path.clone()),
        }
    }

    pub fn entries_in(&self, directory: &str) -> usize {
        self.entries
            .iter()
            .filter(|row| contains_path(directory, &row.path))
            .count()
    }

    /// Entries mirror the archive's storage order, unlike filtered or sorted rows.
    /// Walking the parents of each path includes descendants exactly once, even
    /// when a search result contains both an explicit directory and its children.
    pub fn selected_indices(&self, selection: &Selection) -> Vec<usize> {
        let folders: HashSet<_> = selection
            .targets
            .iter()
            .filter_map(|target| match target {
                Target::Directory(path) => Some(path.as_str()),
                Target::Entry(_) => None,
            })
            .collect();
        self.entries
            .iter()
            .enumerate()
            .filter_map(|(i, row)| {
                if selection.targets.contains(&row.target) {
                    return Some(i);
                }
                if !folders.is_empty() {
                    let mut path = row.path.as_str();
                    while !path.is_empty() {
                        if folders.contains(path) {
                            return Some(i);
                        }
                        path = parent(path);
                    }
                }
                None
            })
            .collect()
    }
}

impl Scope {
    fn includes(self, row: &EntryRow) -> bool {
        match self {
            Self::Directory => true,
            Self::Files => row.kind != PakEntryKind::Directory,
            Self::Volume(v) => row.volume == Some(v),
        }
    }
}

fn directories_first(a: &EntryRow, b: &EntryRow) -> Ordering {
    (b.kind == PakEntryKind::Directory).cmp(&(a.kind == PakEntryKind::Directory))
}

fn sort_rows(rows: &mut [Row], sort: BrowserSort) {
    rows.sort_by(|a, b| {
        directories_first(a, b).then_with(|| {
            let primary = match sort.key {
                BrowserSortKey::Name => compare_text(a.name(), b.name()),
                BrowserSortKey::Type => compare_text(a.type_name(), b.type_name()),
                BrowserSortKey::Size => a.size.cmp(&b.size),
            };
            sort.apply(primary)
                .then_with(|| compare_text(&a.path, &b.path))
        })
    });
}

struct SearchIndex {
    paths: Vec<String>,
    orders: [[OnceLock<Vec<usize>>; 2]; 3],
}

impl SearchIndex {
    fn new(entries: &[Row]) -> Self {
        Self {
            paths: entries
                .iter()
                .map(|r| r.path.to_ascii_lowercase())
                .collect(),
            orders: Default::default(),
        }
    }

    fn order(&self, sort: BrowserSort) -> &OnceLock<Vec<usize>> {
        use lawnforge_browser::BrowserSortDirection;
        let column = match sort.key {
            BrowserSortKey::Name => 0,
            BrowserSortKey::Type => 1,
            BrowserSortKey::Size => 2,
        };
        let descending = sort.direction == BrowserSortDirection::Descending;
        &self.orders[column][usize::from(descending)]
    }

    fn find(&self, entries: &[Row], query: &str, scope: Scope, sort: BrowserSort) -> Vec<Row> {
        let order = self.order(sort).get_or_init(|| {
            let mut indices = (0..entries.len()).collect::<Vec<_>>();
            indices.sort_by(|&i, &j| {
                let (a, b) = (&entries[i], &entries[j]);
                let (first, second) = (&self.paths[i], &self.paths[j]);
                // Reverse only the primary column. Folders remain first and
                // duplicate display names keep a stable ascending path order.
                directories_first(a, b).then_with(|| {
                    let primary = match sort.key {
                        BrowserSortKey::Name => leaf(first)
                            .cmp(leaf(second))
                            .then_with(|| a.name().cmp(b.name())),
                        BrowserSortKey::Type => compare_text(a.type_name(), b.type_name()),
                        BrowserSortKey::Size => a.size.cmp(&b.size),
                    };
                    sort.apply(primary)
                        .then_with(|| first.cmp(second))
                        .then_with(|| a.path.cmp(&b.path))
                })
            });
            indices
        });
        order
            .iter()
            .copied()
            .filter(|&i| scope.includes(&entries[i]) && self.paths[i].contains(query))
            .map(|i| entries[i].clone())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::super::Document;
    use super::*;
    use dzip_tool::model::NamedBytes;
    use lawnforge_browser::BrowserSortDirection;
    use pak_archive::{EncodeOptions, PakArchive, PakCompression, PakEntry, PakFormat};

    fn sample_name(i: usize) -> String {
        format!(
            "{}/{i:06}-{}.dat",
            if i.is_multiple_of(2) { "Icons" } else { "DATA" },
            if i.is_multiple_of(3) {
                "ASSET"
            } else {
                "asset"
            }
        )
    }

    fn pak(count: usize) -> Document {
        Document::pak(
            "sample.pak".into(),
            PakArchive::new(
                EncodeOptions {
                    format: PakFormat::pc(PakCompression::None),
                    ..Default::default()
                },
                (0..count)
                    .rev()
                    .map(|i| PakEntry::new(sample_name(i), vec![0; i % 11]))
                    .collect(),
            )
            .unwrap(),
        )
    }

    #[test]
    fn broad_search_shares_rows_but_exact_lookup_skips_indexing() {
        let mut doc = pak(1_000);
        let catalog = doc.catalog.clone();
        let name = BrowserSort::default();
        let single = catalog.rows("", " 000282-asset ", name, Scope::Directory);
        assert_eq!(single[0].path, sample_name(282));
        assert!(catalog.search.get().is_none());
        let matches = catalog.rows("", "AsSet", name, Scope::Directory);
        assert_eq!(matches.len(), 1_000);
        assert!(Arc::ptr_eq(&single[0], &matches[282]));
        let index = catalog.search.get().unwrap();
        assert!(index.order(name).get().is_some());
        let by_size = name.toggled(BrowserSortKey::Size);
        assert_eq!(
            catalog
                .rows("", "000282-asset", by_size, Scope::Files)
                .len(),
            1
        );
        assert!(index.order(by_size).get().is_none());
        let _ = catalog.rows("", "asset", by_size, Scope::Files);
        assert!(index.order(by_size).get().is_some());
        assert!(
            index
                .order(by_size.toggled(BrowserSortKey::Size))
                .get()
                .is_none()
        );
        assert_eq!(
            catalog.selected_indices(&Selection::all(&matches)),
            (0..1000).collect::<Vec<_>>()
        );
        doc.rename(&matches[282].target, "renamed.png").unwrap();
        assert!(doc.catalog.search.get().is_none());
        assert_eq!(doc.catalog.rows("", "asset", name, Scope::Files).len(), 999);
        let renamed = doc.catalog.rows("", "icons/renamed", name, Scope::Files);
        assert_eq!(renamed.len(), 1);
        doc.delete(&Selection::all(&renamed)).unwrap();
        assert!(
            doc.catalog
                .rows("", "renamed", name, Scope::Files)
                .is_empty()
        );
        assert_eq!(catalog.rows("", "asset", name, Scope::Files).len(), 1000);
    }

    #[test]
    fn indexed_order_matches_direct_filtering_for_both_formats() {
        let mut dz = Document::blank_dzip();
        dz.add(
            "data",
            (0..350)
                .rev()
                .map(|i| NamedBytes {
                    name: format!("sprite_{i}.dat"),
                    bytes: vec![0; i % 7],
                })
                .collect(),
        )
        .unwrap();
        let Data::Dzip(draft) = &mut dz.data else {
            unreachable!()
        };
        draft.options.volumes = 2;
        let id = draft.entries[32].id;
        dz.dzip_entry(id, None, Some(1)).unwrap();
        for doc in [dz, pak(500)] {
            let c = &doc.catalog;
            let sort = BrowserSort::default();
            let all = c.rows("", "DAT", sort, Scope::Files);
            assert_eq!(all.len(), c.entries.len());
            assert!(c.search.get().is_some());
            for scope in [
                Scope::Directory,
                Scope::Files,
                Scope::Volume(0),
                Scope::Volume(1),
            ] {
                for key in [
                    BrowserSortKey::Name,
                    BrowserSortKey::Type,
                    BrowserSortKey::Size,
                ] {
                    for direction in [
                        BrowserSortDirection::Ascending,
                        BrowserSortDirection::Descending,
                    ] {
                        let sort = BrowserSort { key, direction };
                        let mut expected: Vec<_> = c
                            .entries
                            .iter()
                            .filter(|item| {
                                scope.includes(item)
                                    && item.path.to_ascii_lowercase().contains("dat")
                            })
                            .cloned()
                            .collect();
                        sort_rows(&mut expected, sort);
                        assert_eq!(c.rows("", " DaT ", sort, scope), expected);
                    }
                }
            }
        }
    }
}
