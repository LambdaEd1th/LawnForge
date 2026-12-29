//! A virtual directory tree over logical manifest paths, independent of RSG storage.

use crate::archive::view_model::{BrowserSort, BrowserSortKey};
use crate::resources::{MappingState, ResourceCatalog, normalize_path};
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};

mod order;

pub const PROGRAM_FOLDER: &str = "\0program";
pub const UNPATHED_FOLDER: &str = "\0unpathed";

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Directory {
    pub name: String,
    pub children: BTreeSet<String>,
    pub resources: usize,
    /// Total unpacked size of unique physical files below this directory.
    pub size: Option<u64>,
    name_from_manifest: bool,
}

impl Directory {
    fn consider_name(&mut self, name: &str, from_manifest: bool) {
        // Keep an actual source spelling, separate from the case-insensitive key.
        // Manifest paths outrank physical-index fallbacks. If manifests disagree
        // only on case, prefer their lowercase spelling, then mixed case.
        let priority = |name: &str, manifest: bool| {
            (
                manifest,
                name == name.to_ascii_lowercase(),
                name != name.to_ascii_uppercase(),
            )
        };
        let next = priority(name, from_manifest);
        let current = priority(&self.name, self.name_from_manifest);
        if self.name.is_empty() || next > current || (next == current && name < self.name.as_str())
        {
            self.name = name.into();
            self.name_from_manifest = from_manifest;
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResourcePath {
    pub folder: String,
    pub name: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct DirectoryIndex {
    pub directories: BTreeMap<String, Directory>,
    pub paths: Vec<ResourcePath>,
    sorted_resources: Vec<usize>,
    // Derived only from this immutable catalog. A new scan starts empty, and
    // the Web scanner sends no extra sort orders across the wire.
    #[serde(skip)]
    order: order::OrderCache,
}

impl PartialEq for DirectoryIndex {
    fn eq(&self, other: &Self) -> bool {
        self.directories == other.directories
            && self.paths == other.paths
            && self.sorted_resources == other.sorted_resources
    }
}

impl Eq for DirectoryIndex {}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum BrowserTarget {
    Folder(String),
    Resource(usize),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BrowserItem {
    pub target: BrowserTarget,
    pub count: usize,
}

impl crate::archive::view_model::SelectableRow for BrowserItem {
    type Key = BrowserTarget;

    fn target(&self) -> &Self::Key {
        &self.target
    }
}

pub type BrowserSelection = crate::archive::view_model::Selection<BrowserTarget>;

impl DirectoryIndex {
    pub fn selected_indices(&self, selection: &BrowserSelection) -> Vec<usize> {
        let mut indices = BTreeSet::new();
        let folders = selection
            .targets
            .iter()
            .filter_map(|target| match target {
                BrowserTarget::Resource(index) => {
                    indices.insert(*index);
                    None
                }
                BrowserTarget::Folder(path) => Some(path.as_str()),
            })
            .collect::<BTreeSet<_>>();
        if !folders.is_empty() {
            for (index, path) in self.paths.iter().enumerate() {
                let mut folder = path.folder.as_str();
                loop {
                    if folders.contains(folder) {
                        indices.insert(index);
                        break;
                    }
                    if folder.is_empty() {
                        break;
                    }
                    folder = parent_path(folder);
                }
            }
        }
        indices.into_iter().collect()
    }
}

#[derive(Default)]
pub struct BrowserFilter<'a> {
    pub query: &'a str,
    pub group: &'a str,
    pub kind: &'a str,
    pub state: &'a str,
    pub sort: BrowserSort,
}

pub fn parent_path(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(parent, _)| parent)
}

pub fn is_descendant(folder: &str, ancestor: &str) -> bool {
    ancestor.is_empty()
        || folder == ancestor
        || folder
            .strip_prefix(ancestor)
            .is_some_and(|suffix| suffix.starts_with('/'))
}

impl DirectoryIndex {
    pub fn build(catalog: &ResourceCatalog) -> Self {
        let mut output = Self::default();
        output.directories.insert(
            String::new(),
            Directory {
                name: "Resources".into(),
                ..Default::default()
            },
        );
        for row in &catalog.rows {
            let original_parts = row
                .entry
                .path
                .split(['/', '\\'])
                .filter(|part| !part.is_empty() && *part != ".")
                .collect::<Vec<_>>();
            let normalized = normalize_path(&row.entry.path);
            let (folder, name) = if row.state == MappingState::Program {
                (PROGRAM_FOLDER.to_string(), row.entry.id.clone())
            } else if normalized.is_empty() {
                (UNPATHED_FOLDER.to_string(), row.entry.id.clone())
            } else {
                (
                    parent_path(&normalized).to_string(),
                    original_parts
                        .last()
                        .copied()
                        .unwrap_or(&row.entry.id)
                        .to_string(),
                )
            };
            let folder_size = if matches!(row.state, MappingState::File | MappingState::Unlisted) {
                row.size
            } else {
                None
            };
            let mut path = String::new();
            for (depth, part) in folder
                .split('/')
                .filter(|part| !part.is_empty())
                .enumerate()
            {
                let parent = path.clone();
                if !path.is_empty() {
                    path.push('/');
                }
                path.push_str(part);
                output
                    .directories
                    .get_mut(&parent)
                    .unwrap()
                    .children
                    .insert(path.clone());
                let name = match part {
                    PROGRAM_FOLDER => "Program resources",
                    UNPATHED_FOLDER => "Resources without paths",
                    _ => original_parts[depth],
                };
                let directory = output.directories.entry(path.clone()).or_default();
                directory.consider_name(name, row.state != MappingState::Unlisted);
                directory.resources += 1;
                if let Some(size) = folder_size {
                    directory.size = Some(directory.size.unwrap_or(0).saturating_add(size));
                }
            }
            let root = output.directories.get_mut("").unwrap();
            root.resources += 1;
            if let Some(size) = folder_size {
                root.size = Some(root.size.unwrap_or(0).saturating_add(size));
            }
            output.paths.push(ResourcePath { folder, name });
        }
        output.sorted_resources = (0..output.paths.len()).collect();
        let names = output
            .paths
            .iter()
            .map(|path| path.name.to_lowercase())
            .collect::<Vec<_>>();
        output.sorted_resources.sort_unstable_by(|&a, &b| {
            names[a]
                .cmp(&names[b])
                .then_with(|| output.paths[a].name.cmp(&output.paths[b].name))
                .then(a.cmp(&b))
        });
        output
    }

    pub fn breadcrumbs(&self, path: &str) -> Vec<String> {
        let mut output = vec![String::new()];
        let mut next = String::new();
        for part in path.split('/').filter(|part| !part.is_empty()) {
            if !next.is_empty() {
                next.push('/');
            }
            next.push_str(part);
            if self.directories.contains_key(&next) {
                output.push(next.clone());
            }
        }
        output
    }

    pub fn visible_tree(&self, expanded: &BTreeSet<String>) -> Vec<(String, usize)> {
        let mut output = Vec::new();
        let mut stack = vec![(String::new(), 0)];
        while let Some((path, depth)) = stack.pop() {
            let Some(directory) = self.directories.get(&path) else {
                continue;
            };
            if expanded.contains(&path) {
                stack.extend(
                    directory
                        .children
                        .iter()
                        .rev()
                        .map(|child| (child.clone(), depth + 1)),
                );
            }
            output.push((path, depth));
        }
        output
    }

    /// Filters keep folders navigable. Text searches flatten the current subtree.
    pub fn items(
        &self,
        catalog: &ResourceCatalog,
        current: &str,
        filter: BrowserFilter<'_>,
    ) -> Vec<BrowserItem> {
        let query = filter.query.trim().to_lowercase();
        let mut folders = BTreeMap::<String, usize>::new();
        let mut files = Vec::new();
        let cached = self.order.get(filter.sort);
        let order = cached.as_deref().unwrap_or(&self.sorted_resources);
        for &index in order {
            let row = &catalog.rows[index];
            let path = &self.paths[index];
            if !is_descendant(&path.folder, current)
                || (!filter.group.is_empty() && filter.group != row.entry.group)
                || (!filter.kind.is_empty() && filter.kind != row.entry.kind)
                || (!query.is_empty() && !row.search.contains(&query))
                || !match filter.state {
                    "mapped" => matches!(row.state, MappingState::File | MappingState::AtlasChild),
                    "missing" => row.state == MappingState::Missing,
                    "ambiguous" => row.state == MappingState::Ambiguous,
                    "unlisted" => row.state == MappingState::Unlisted,
                    "program" => row.state == MappingState::Program,
                    _ => true,
                }
            {
                continue;
            }
            if !query.is_empty() || path.folder == current {
                files.push(index);
            } else {
                let relative = if current.is_empty() {
                    &path.folder
                } else {
                    &path.folder[current.len() + 1..]
                };
                let child = relative.split('/').next().unwrap_or_default();
                let child = if current.is_empty() {
                    child.into()
                } else {
                    format!("{current}/{child}")
                };
                *folders.entry(child).or_default() += 1;
            }
        }
        let mut output = folders
            .into_iter()
            .map(|(path, count)| BrowserItem {
                target: BrowserTarget::Folder(path),
                count,
            })
            .collect::<Vec<_>>();
        output.sort_by(|a, b| {
            let BrowserTarget::Folder(a) = &a.target else {
                unreachable!()
            };
            let BrowserTarget::Folder(b) = &b.target else {
                unreachable!()
            };
            let ordering = match filter.sort.key {
                BrowserSortKey::Name => filter.sort.apply(compare_text(
                    &self.directories[a].name,
                    &self.directories[b].name,
                )),
                BrowserSortKey::Size => compare_size(
                    self.directories[a].size,
                    self.directories[b].size,
                    filter.sort,
                )
                .then_with(|| compare_text(&self.directories[a].name, &self.directories[b].name)),
                BrowserSortKey::Type => {
                    compare_text(&self.directories[a].name, &self.directories[b].name)
                }
            };
            ordering.then_with(|| a.cmp(b))
        });
        if cached.is_none() && filter.sort != BrowserSort::default() {
            self.sort_matches(catalog, filter.sort, &mut files);
        }
        output.reserve(files.len());
        output.extend(files.into_iter().map(|index| BrowserItem {
            target: BrowserTarget::Resource(index),
            count: 1,
        }));
        output
    }
}

fn compare_text(left: &str, right: &str) -> Ordering {
    left.to_lowercase()
        .cmp(&right.to_lowercase())
        .then_with(|| left.cmp(right))
}

fn compare_size(left: Option<u64>, right: Option<u64>, sort: BrowserSort) -> Ordering {
    match (left, right) {
        (Some(left), Some(right)) => sort.apply(left.cmp(&right)),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => Ordering::Equal,
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NavigationHistory {
    entries: Vec<String>,
    position: usize,
}

impl Default for NavigationHistory {
    fn default() -> Self {
        Self {
            entries: vec![String::new()],
            position: 0,
        }
    }
}

impl NavigationHistory {
    pub fn current(&self) -> &str {
        &self.entries[self.position]
    }
    pub fn can_back(&self) -> bool {
        self.position > 0
    }
    pub fn can_forward(&self) -> bool {
        self.position + 1 < self.entries.len()
    }
    pub fn navigate(&mut self, path: String) {
        if path == self.current() {
            return;
        }
        self.entries.truncate(self.position + 1);
        self.entries.push(path);
        self.position += 1;
    }
    pub fn back(&mut self) {
        self.position = self.position.saturating_sub(1);
    }
    pub fn forward(&mut self) {
        if self.can_forward() {
            self.position += 1;
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ItemWindow {
    pub columns: usize,
    pub height: usize,
    pub content_height: usize,
    pub start: usize,
    pub end: usize,
}

pub fn item_window(
    count: usize,
    scroll: f64,
    viewport: usize,
    width: usize,
    grid: bool,
) -> ItemWindow {
    let columns = if grid { (width / 150).clamp(1, 24) } else { 1 };
    let height = if grid { 116 } else { 50 };
    let rows = count.div_ceil(columns);
    let first = ((scroll.max(0.0) as usize) / height).min(rows);
    let start = first.saturating_sub(4) * columns;
    let end = ((first + viewport.div_ceil(height).min(192) + 5) * columns).min(count);
    ItemWindow {
        columns,
        height,
        content_height: rows * height,
        start,
        end,
    }
}

#[cfg(test)]
mod tests;
