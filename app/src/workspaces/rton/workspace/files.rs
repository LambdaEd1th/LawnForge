use std::collections::{HashMap, HashSet};

use nsh_core::prelude::*;
use rton_editor_core::format_bytes;
use rton_tool::file_paths;

use super::{I18n, RtonTab, RtonWorkspace, mode_name};

/// An indexed file and its editor tab share one identity. A standalone
/// tab (new or opened from an archive) has an identity of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum FileListKey {
    File(u64),
    Tab(u64),
}

#[derive(Clone, PartialEq)]
pub(crate) struct FileListItem {
    pub key: FileListKey,
    pub path: String,
    pub detail: String,
    pub active: bool,
    pub dirty: bool,
    pub open: bool,
}

impl RtonTab {
    pub(super) fn file_key(self) -> FileListKey {
        self.origin
            .map_or(FileListKey::Tab(self.id), FileListKey::File)
    }
}

impl RtonWorkspace {
    pub fn has_indexed_files(self) -> bool {
        self.files.with(|files| !files.is_empty())
    }

    pub fn file_list(self, i18n: I18n) -> Vec<FileListItem> {
        let tabs = self.tabs.get();
        let active = self.active.get();
        let linked: HashMap<_, _> = tabs
            .iter()
            .filter_map(|tab| Some((tab.origin?, *tab)))
            .collect();
        let mut items = self.files.with(|files| {
            files
                .iter()
                .map(|file| {
                    let tab = linked.get(&file.id).copied();
                    let size = if let Ok(size) = usize::try_from(file.size) {
                        format_bytes(size)
                    } else {
                        format!("{:.2} GiB", file.size as f64 / (1024.0 * 1024.0 * 1024.0))
                    };
                    let detail = if let Some(tab) = tab {
                        let mode = tab.surface.with(|surface| mode_name(surface.mode()));
                        format!("{size} · {mode}")
                    } else {
                        i18n.t_args(
                            "file-list-closed-detail",
                            &[
                                ("size", size),
                                ("kind", file_paths::loadable_file_kind_label(&file.name)),
                            ],
                        )
                    };
                    FileListItem {
                        key: FileListKey::File(file.id),
                        path: file.name.clone(),
                        detail,
                        active: tab.is_some() && tab == active,
                        dirty: tab.is_some_and(|tab| tab.dirty.get()),
                        open: tab.is_some(),
                    }
                })
                .collect::<Vec<_>>()
        });
        items.extend(
            tabs.into_iter()
                .filter(|tab| tab.origin.is_none())
                .map(|tab| FileListItem {
                    key: FileListKey::Tab(tab.id),
                    path: tab.name.get(),
                    detail: tab.surface.with(|surface| mode_name(surface.mode()).into()),
                    active: active == Some(tab),
                    dirty: tab.dirty.get(),
                    open: true,
                }),
        );
        items
    }

    pub fn select_files(self, keys: Vec<FileListKey>, selected: bool) {
        self.file_selection.update(|selection| {
            if selected {
                selection.extend(keys);
            } else {
                for key in keys {
                    selection.remove(&key);
                }
            }
        });
    }

    pub fn open_list_item(self, key: FileListKey, i18n: I18n) {
        if self.busy.get_untracked() {
            return;
        }
        if let Some(tab) = self
            .tabs
            .with_untracked(|tabs| tabs.iter().copied().find(|tab| tab.file_key() == key))
        {
            self.activate(tab);
        } else if let FileListKey::File(id) = key
            && let Some(file) = self
                .files
                .with_untracked(|files| files.iter().find(|file| file.id == id).cloned())
        {
            self.open_file(file, i18n);
        } else {
            self.notice(i18n.t("status-file-list-item-stale"), true);
        }
    }

    pub fn remove_files(self, keys: Vec<FileListKey>, i18n: I18n) {
        if self.busy.get_untracked() || self.pending_file_removal.with_untracked(Option::is_some) {
            return;
        }
        let removed: HashSet<_> = keys.iter().copied().collect();
        let protects_edits = self.tabs.with_untracked(|tabs| {
            tabs.iter()
                .any(|tab| removed.contains(&tab.file_key()) && tab.dirty.get_untracked())
        });
        if protects_edits {
            self.pending_file_removal.set(Some(keys));
        } else {
            self.apply_removal(removed, i18n);
        }
    }

    pub fn confirm_remove_files(self, i18n: I18n) {
        if self.busy.get_untracked() {
            return;
        }
        if let Some(keys) = self.pending_file_removal.get_untracked() {
            self.pending_file_removal.set(None);
            self.apply_removal(keys.into_iter().collect(), i18n);
        }
    }

    fn apply_removal(self, keys: HashSet<FileListKey>, i18n: I18n) {
        let paths = self
            .file_list(i18n)
            .into_iter()
            .filter(|item| keys.contains(&item.key))
            .map(|item| item.path)
            .collect::<Vec<_>>();
        if paths.is_empty() {
            return;
        }
        let tabs = self.tabs.with_untracked(|tabs| {
            tabs.iter()
                .copied()
                .filter(|tab| keys.contains(&tab.file_key()))
                .collect::<Vec<_>>()
        });
        batch(|| {
            self.files
                .update(|files| files.retain(|file| !keys.contains(&FileListKey::File(file.id))));
            self.file_selection
                .update(|selected| selected.retain(|key| !keys.contains(key)));
            for tab in tabs {
                self.close(tab);
            }
            let count = paths.len().to_string();
            let status = if let Some(parent) = common_parent(&paths) {
                i18n.t_args("status-removed-path", &[("name", parent), ("count", count)])
            } else {
                let name = if let [path] = paths.as_slice() {
                    file_paths::leaf_display_name(path)
                } else {
                    i18n.t_args("file-list-file-count", &[("count", count)])
                };
                i18n.t_args("status-removed-file", &[("name", name)])
            };
            self.notice(status, false);
        });
    }
}

fn common_parent(paths: &[String]) -> Option<String> {
    if paths.len() < 2 {
        return None;
    }
    let mut parents = paths
        .iter()
        .map(|path| path.rsplit_once('/').map_or("", |(parent, _)| parent));
    let first = parents.next()?;
    let shared = parents.fold(first, |mut shared, other| {
        while shared != other
            && !other
                .strip_prefix(shared)
                .is_some_and(|tail| tail.starts_with('/'))
        {
            shared = shared.rsplit_once('/').map_or("", |(parent, _)| parent);
            if shared.is_empty() {
                break;
            }
        }
        shared
    });
    (!shared.is_empty()).then(|| shared.to_owned())
}

#[cfg(test)]
mod tests {
    use super::common_parent;

    #[test]
    fn folder_removal_names_a_shared_parent_only_on_a_component_boundary() {
        assert_eq!(
            common_parent(&["assets/ui/a.json".into(), "assets/ui2/a.json".into()]).as_deref(),
            Some("assets")
        );
        assert_eq!(
            common_parent(&["assets/ui/a.json".into(), "assets/ui/other/a.json".into()]).as_deref(),
            Some("assets/ui")
        );
        assert_eq!(
            common_parent(&["one.json".into(), "assets/two.json".into()]),
            None
        );
    }
}
