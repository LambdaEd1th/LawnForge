//! Browser history and pointer interaction for the physical RSB file list.

use std::{
    collections::{BTreeSet, HashMap},
    time::Duration,
};

use nsh_core::{element::PressEvent, time::Instant};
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

#[derive(Clone, Copy, PartialEq)]
struct Press {
    count: u32,
    when: Instant,
    x: f32,
    y: f32,
}

#[derive(Clone, Default, PartialEq)]
pub(super) struct Clicks {
    pending: Option<(RowSelection, Press)>,
    previous: Option<(RowSelection, Press)>,
}

impl Clicks {
    pub fn begin(&mut self, target: RowSelection, event: &PressEvent) {
        self.begin_at(
            target,
            Press {
                count: event.clicks,
                when: nsh_core::time::now(),
                x: event.page_position.x.0,
                y: event.page_position.y.0,
            },
        );
    }

    fn begin_at(&mut self, target: RowSelection, press: Press) {
        // Do not pair a completed click across an intervening cancelled press.
        if self.pending.replace((target, press)).is_some() {
            self.previous = None;
        }
    }

    pub fn press(&mut self, target: &RowSelection, count: u32) -> bool {
        self.finish(target, count, rollover_limits)
    }

    fn finish(
        &mut self,
        target: &RowSelection,
        count: u32,
        rollover: impl FnOnce() -> Option<(Duration, f32)>,
    ) -> bool {
        let previous = self.previous.take();
        let Some((row, press)) = self
            .pending
            .take()
            .filter(|(row, press)| row == target && press.count == count)
        else {
            return false;
        };
        let activate = previous.is_some_and(|(row, before)| {
            row == *target
                && ((count > 1 && before.count == count - 1)
                    // A spatial sequence can cross a virtual row replacement
                    // (e.g. RSG opens and the folder appears under the pointer).
                    // NSH Web/GTK wrap 3 -> 1, so use down time and positions
                    // to distinguish a wrap from the first click of a new pair.
                    || (before.count == 3
                        && count == 1
                        && rollover().is_some_and(|(interval, distance)| {
                            press.when.saturating_duration_since(before.when) <= interval
                                && (press.x - before.x).abs() <= distance
                                && (press.y - before.y).abs() <= distance
                        })))
        });
        self.previous = (!activate).then_some((row, press));
        activate
    }
}

#[cfg(target_arch = "wasm32")]
fn rollover_limits() -> Option<(Duration, f32)> {
    Some((Duration::from_millis(500), 5.0))
}

#[cfg(target_os = "linux")]
fn rollover_limits() -> Option<(Duration, f32)> {
    let settings = nsh_platform_linux::gtk4::Settings::default();
    let millis = settings.as_ref().map_or(400, |s| s.gtk_double_click_time());
    let points = settings
        .as_ref()
        .map_or(5, |s| s.gtk_double_click_distance());
    Some((Duration::from_millis(millis.max(0) as u64), points as f32))
}

#[cfg(not(any(target_arch = "wasm32", target_os = "linux")))]
fn rollover_limits() -> Option<(Duration, f32)> {
    None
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

    #[test]
    fn a_reused_row_does_not_inherit_the_previous_target_double_click() {
        let mut clicks = Clicks::default();
        let now = nsh_core::time::now();
        let mut click = |index, count| {
            let target = RowSelection::Packet(index);
            clicks.begin_at(
                target.clone(),
                Press {
                    count,
                    when: now,
                    x: 20.0,
                    y: 50.0,
                },
            );
            clicks.finish(&target, count, || None)
        };
        assert!(!click(1, 1));
        assert!(!click(2, 2));
        assert!(click(2, 3));
        assert!(!click(2, 4));
    }

    #[test]
    fn rollover_matches_only_a_quick_nearby_second_press_on_the_same_target() {
        let now = nsh_core::time::now();
        let row = RowSelection::Directory(vec!["DATA".into()]);
        let different = RowSelection::Directory(vec!["OTHER".into()]);
        let limits = || Some((Duration::from_millis(500), 5.0));
        for (target, millis, x, expected) in [
            (&row, 500, 25.0, true),
            (&row, 501, 25.0, false),
            (&row, 10, 26.0, false),
            (&different, 10, 20.0, false),
        ] {
            let mut clicks = Clicks::default();
            clicks.begin_at(
                row.clone(),
                Press {
                    count: 3,
                    when: now,
                    x: 20.0,
                    y: 50.0,
                },
            );
            assert!(!clicks.finish(&row, 3, limits));
            clicks.begin_at(
                target.clone(),
                Press {
                    count: 1,
                    when: now + Duration::from_millis(millis),
                    x,
                    y: 50.0,
                },
            );
            assert_eq!(clicks.finish(target, 1, limits), expected);
        }
    }
}
