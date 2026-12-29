use super::{BrowserSort, BrowserSortKey, DirectoryIndex, ResourceCatalog, compare_size};
use crate::archive::view_model::BrowserSortDirection;
use std::{
    cmp::Reverse,
    sync::{Arc, Mutex},
};

// Always keep the original name order. Retain at most one other full order,
// regardless of how many columns or directions the user tries.
#[derive(Clone, Debug, Default)]
pub(super) struct OrderCache(Arc<Mutex<Option<SortedResources>>>);

#[derive(Debug)]
struct SortedResources {
    sort: BrowserSort,
    indices: Arc<[usize]>,
}

impl OrderCache {
    pub(super) fn get(&self, sort: BrowserSort) -> Option<Arc<[usize]>> {
        if sort == BrowserSort::default() {
            return None;
        }
        self.0
            .lock()
            .unwrap()
            .as_ref()
            .filter(|order| order.sort == sort)
            .map(|order| order.indices.clone())
    }
}

impl DirectoryIndex {
    pub(super) fn sort_matches(
        &self,
        catalog: &ResourceCatalog,
        sort: BrowserSort,
        files: &mut Vec<usize>,
    ) {
        let count = self.sorted_resources.len();
        // A precise query or a small subdirectory should not force an entire
        // catalog sort. The existing order also remains useful on clearing it.
        if files.len() < 256 || files.len() < count / 8 {
            self.sort_files(catalog, sort, files);
            return;
        }
        let mut indices = self.sorted_resources.clone();
        self.sort_files(catalog, sort, &mut indices);
        if files.len() == count {
            files.copy_from_slice(&indices);
        } else {
            // Reuse the filter results from this pass. Do not repeat string
            // matches or folder aggregation while populating a cold cache.
            let mut matched = vec![false; count];
            for index in files.drain(..) {
                matched[index] = true;
            }
            files.extend(indices.iter().copied().filter(|&i| matched[i]));
        }
        *self.order.0.lock().unwrap() = Some(SortedResources {
            sort,
            indices: indices.into(),
        });
    }

    /// Input is already in (folded name, original name, row index) order.
    /// Stable sorts preserve this tie-break even when the primary key descends.
    fn sort_files(&self, catalog: &ResourceCatalog, sort: BrowserSort, indices: &mut [usize]) {
        match sort.key {
            BrowserSortKey::Name => {
                if sort.direction == BrowserSortDirection::Descending {
                    indices.reverse();
                    for group in
                        indices.chunk_by_mut(|&a, &b| self.paths[a].name == self.paths[b].name)
                    {
                        group.reverse();
                    }
                }
            }
            BrowserSortKey::Size => indices
                .sort_by(|&a, &b| compare_size(catalog.rows[a].size, catalog.rows[b].size, sort)),
            BrowserSortKey::Type => {
                let key = |&index: &usize| {
                    let entry = &catalog.rows[index].entry;
                    (
                        entry.kind.to_lowercase(),
                        &entry.kind,
                        entry.subgroup.to_lowercase(),
                        &entry.subgroup,
                    )
                };
                match sort.direction {
                    BrowserSortDirection::Ascending => indices.sort_by_cached_key(key),
                    BrowserSortDirection::Descending => {
                        indices.sort_by_cached_key(|i| Reverse(key(i)))
                    }
                }
            }
        }
    }
}
