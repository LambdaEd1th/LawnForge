//! Browser history for the physical RSB file list.

use std::collections::{BTreeSet, HashMap};

use rsb_tool::{
    archive::domain::{BrowserLocation, PacketDocument, RowSelection},
    archive::packet_edit::VirtualDirectories,
    archive::view_model::{BrowserSort, Selection},
};

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Bookmark {
    pub location: BrowserLocation,
    pub query: String,
    pub kind: Option<String>,
    pub sort: Option<BrowserSort>,
    /// None is a new location: reveal its selection, if any. A visited
    /// location keeps the actual point offset, not the focused row index.
    pub scroll_y: Option<f32>,
    pub selection: Selection<SavedTarget>,
}

pub(super) type FileSelection = Selection<RowSelection>;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum SavedTarget {
    Packet(usize),
    Directory(Vec<String>),
    /// Packing can reorder indices, so never keep a file index in history.
    File(String),
}

impl SavedTarget {
    pub fn capture(selection: &RowSelection, packet: Option<&PacketDocument>) -> Option<Self> {
        Some(match selection {
            RowSelection::Packet(index) => Self::Packet(*index),
            RowSelection::Directory(path) => Self::Directory(path.clone()),
            RowSelection::File(index) => Self::File(packet?.files.get(*index)?.path.clone()),
        })
    }
}

pub(super) fn restore_selection(
    saved: &Selection<SavedTarget>,
    packet: Option<&PacketDocument>,
    folders: &VirtualDirectories,
) -> FileSelection {
    // Build the lookup at most once, even when the entire packet was selected.
    let mut files = None;
    saved.map_keys(|key| match key {
        SavedTarget::Packet(index) if packet.is_none() => Some(RowSelection::Packet(*index)),
        SavedTarget::Directory(path) => (packet?.directory_index.has_directory(path)
            || folders.iter().any(|candidate| candidate.starts_with(path)))
        .then(|| RowSelection::Directory(path.clone())),
        SavedTarget::File(path) => {
            let packet = packet?;
            let lookup = files.get_or_insert_with(|| {
                packet
                    .files
                    .iter()
                    .enumerate()
                    .map(|(i, file)| (file.path.as_str(), i))
                    .collect::<HashMap<_, _>>()
            });
            lookup.get(path.as_str()).copied().map(RowSelection::File)
        }
        _ => None,
    })
}

#[derive(Clone, Copy)]
pub(super) enum Visit {
    New,
    Back,
    Forward,
}

#[derive(Clone, Default, PartialEq)]
pub(super) struct History {
    back: Vec<Bookmark>,
    forward: Vec<Bookmark>,
}

impl History {
    pub fn latest(&self, location: &BrowserLocation) -> Option<&Bookmark> {
        self.back
            .iter()
            .rev()
            .find(|snapshot| &snapshot.location == location)
    }

    pub fn forget_packets(&mut self, removed: &BTreeSet<usize>) {
        for stack in [&mut self.back, &mut self.forward] {
            stack.retain_mut(|entry| {
                if matches!(entry.location, BrowserLocation::Packet { packet_index, .. } if removed.contains(&packet_index)) {
                    return false;
                }
                if entry.location == BrowserLocation::Archive {
                    entry.selection = entry.selection.map_keys(|key| match key {
                        SavedTarget::Packet(index) if !removed.contains(index) => Some(key.clone()),
                        _ => None,
                    });
                }
                true
            });
        }
    }

    pub fn destination(&self, visit: Visit) -> Option<&Bookmark> {
        match visit {
            Visit::New => None,
            Visit::Back => self.back.last(),
            Visit::Forward => self.forward.last(),
        }
    }

    pub fn record(&mut self, visit: Visit, previous: Bookmark) {
        match visit {
            Visit::New => {
                self.forward.clear();
                if self.back.len() == 128 {
                    self.back.remove(0);
                }
                self.back.push(previous);
            }
            Visit::Back => {
                self.back.pop();
                self.forward.push(previous);
            }
            Visit::Forward => {
                self.forward.pop();
                self.back.push(previous);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_keeps_selection_and_filter_without_a_packet_allocation() {
        let archive = Bookmark {
            query: "part".into(),
            scroll_y: Some(118.5),
            sort: Some(BrowserSort::default()),
            kind: Some("packet".into()),
            selection: Selection::one(SavedTarget::Packet(7)),
            ..Bookmark::default()
        };
        let packet = Bookmark {
            location: BrowserLocation::Packet {
                packet_index: 7,
                directory: vec!["DATA".into()],
            },
            ..Bookmark::default()
        };
        let mut history = History::default();
        history.record(Visit::New, archive.clone());
        assert_eq!(history.latest(&BrowserLocation::Archive), Some(&archive));
        assert_eq!(history.destination(Visit::Back), Some(&archive));
        history.record(Visit::Back, packet.clone());
        assert_eq!(history.destination(Visit::Forward), Some(&packet));
        history.record(Visit::New, archive);
        assert!(history.destination(Visit::Forward).is_none());
    }

    #[test]
    fn history_resolves_reordered_files_and_keeps_the_range_anchor_by_path() {
        let packet = |paths: &[&str]| {
            let base =
                rsb_tool::archive::editing::create_empty_packet(0, "Test".into(), 4, 0).unwrap();
            let files = paths
                .iter()
                .map(|path| rsb_archive::UnpackedFile {
                    path: path.to_string(),
                    data: vec![0],
                    is_part1: false,
                    part1_info: None,
                })
                .collect();
            PacketDocument::new(base.record, Vec::new(), files)
        };
        let before = packet(&["first", "removed", "third"]);
        let rows = [
            RowSelection::File(0),
            RowSelection::File(1),
            RowSelection::File(2),
        ];
        let mut selected = FileSelection::default();
        selected.select(&rows, 0, false, false);
        selected.select(&rows, 2, false, true);
        let saved = selected.map_keys(|key| SavedTarget::capture(key, Some(&before)));
        let after = packet(&["third", "new", "first"]);
        let mut restored = restore_selection(&saved, Some(&after), &VirtualDirectories::new());
        assert_eq!(
            restored.targets,
            BTreeSet::from([RowSelection::File(0), RowSelection::File(2)])
        );
        assert_eq!(restored.focused, Some(RowSelection::File(0)));
        restored.select(&rows, 1, false, true);
        assert_eq!(
            restored.targets,
            BTreeSet::from([RowSelection::File(1), RowSelection::File(2)])
        );
    }

    #[test]
    fn removing_packets_prunes_both_history_stacks_and_retains_other_checks() {
        let archive = Bookmark {
            selection: Selection::all(&[RowSelection::Packet(2), RowSelection::Packet(7)])
                .map_keys(|key| SavedTarget::capture(key, None)),
            ..Bookmark::default()
        };
        let packet = |index| Bookmark {
            location: BrowserLocation::Packet {
                packet_index: index,
                directory: vec![],
            },
            ..Bookmark::default()
        };
        let mut history = History {
            back: vec![archive.clone(), packet(2)],
            forward: vec![archive, packet(3)],
        };
        history.forget_packets(&BTreeSet::from([2, 3]));
        for stack in [&history.back, &history.forward] {
            assert_eq!(stack.len(), 1);
            assert_eq!(stack[0].selection.only(), Some(&SavedTarget::Packet(7)));
        }
    }
}
