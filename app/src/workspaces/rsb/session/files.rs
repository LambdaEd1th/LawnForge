//! Physical-file navigation, lookup, selection, and handoff.

use std::sync::Arc;

use lawnforge_handoff::ToolFile;
use nsh_core::prelude::*;
use rsb_tool::{
    archive::domain::{BrowserLocation, PacketDocument, RowSelection, archive_path_components},
    archive::editing::packet_record_ref,
    archive::view_model::Selection,
    processing,
};

use super::super::file_navigation::{
    Bookmark, Clicks, FileSelection, SavedTarget, Visit, restore_selection,
};
use super::{RsbTab, packet_file_tool};

impl crate::workspaces::archive_browser::SelectionStore<RowSelection> for RsbTab {
    fn state(self) -> Signal<FileSelection> {
        self.file_selection
    }

    fn locked(self) -> bool {
        self.busy()
    }

    fn change(self, apply: impl FnOnce(&mut FileSelection)) {
        if !self.busy() {
            self.file_clicks.set(Clicks::default());
            self.change_file_selection(apply);
        }
    }
}

impl RsbTab {
    pub(super) fn file_bookmark(self) -> Bookmark {
        let packet = self.packet.get_untracked();
        Bookmark {
            location: packet.as_ref().map_or(BrowserLocation::Archive, |packet| {
                BrowserLocation::Packet {
                    packet_index: packet.record.index,
                    directory: self.packet_dir.get_untracked(),
                }
            }),
            query: self.packet_query.get_untracked(),
            kind: Some(self.file_kind.get_untracked()),
            sort: Some(self.packet_sort.get_untracked()),
            scroll_y: self.file_scroll_y.get_untracked(),
            selection: self.file_selection.with_untracked(|selection| {
                selection.map_keys(|key| SavedTarget::capture(key, packet.as_deref()))
            }),
        }
    }

    pub(super) fn visit_file_location(
        self,
        visit: Visit,
        previous: Bookmark,
        destination: Bookmark,
        packet: Option<Arc<PacketDocument>>,
    ) {
        if previous.location != destination.location || !matches!(visit, Visit::New) {
            self.file_history
                .update(|history| history.record(visit, previous));
        }
        let folders = packet
            .as_ref()
            .map(|p| self.virtual_dirs(p.record.index))
            .unwrap_or_default();
        let directory = match destination.location {
            BrowserLocation::Archive => Vec::new(),
            BrowserLocation::Packet { mut directory, .. } => {
                if let Some(packet) = &packet {
                    while !packet.directory_index.has_directory(&directory)
                        && !folders.iter().any(|path| path.starts_with(&directory))
                        && directory.pop().is_some()
                    {}
                }
                directory
            }
        };
        let selection = restore_selection(&destination.selection, packet.as_deref(), &folders);
        batch(|| {
            self.close_preview();
            self.packet_dir.set(directory);
            self.packet_query.set(destination.query);
            // A new level contains different row types. Back and Up restore
            // the filter saved for that location instead.
            self.file_kind
                .set(destination.kind.unwrap_or_else(|| "all".into()));
            if let Some(sort) = destination.sort {
                self.packet_sort.set(sort);
            }
            self.file_scroll_y.set(destination.scroll_y);
            self.file_route_revision
                .update(|revision| *revision = revision.wrapping_add(1));
            self.packet.set(packet);
            self.install_file_selection(selection);
        });
    }

    fn navigate_files(self, destination: Bookmark, visit: Visit) {
        if self.busy() {
            return;
        }
        let previous = self.file_bookmark();
        if matches!(visit, Visit::New) && previous.location == destination.location {
            return;
        }
        let BrowserLocation::Packet {
            packet_index: index,
            ..
        } = destination.location
        else {
            self.visit_file_location(visit, previous, destination, None);
            return;
        };
        if let Some(packet) = self
            .packet
            .get_untracked()
            .filter(|packet| packet.record.index == index)
        {
            self.visit_file_location(visit, previous, destination, Some(packet));
            return;
        }
        if !self.begin(nsh_core::t!("rsb.reading-rsg")) {
            return;
        }
        let snapshot = self.data.get_untracked();
        self.task(async move {
            let result = if snapshot.removed.contains(&index) {
                Err(nsh_core::t!("rsb.removed"))
            } else if let Some(edit) = snapshot.edits.get(&index) {
                Ok(edit.document.clone())
            } else {
                processing::load_packet(snapshot.document, index)
                    .await
                    .map(Arc::new)
            };
            if !self.owner.is_live() {
                return;
            }
            batch(|| {
                self.operation.set(None);
                match result {
                    Ok(packet) => {
                        self.visit_file_location(visit, previous, destination, Some(packet))
                    }
                    Err(error) => self.status(error, true),
                }
            });
        });
    }

    pub(in crate::workspaces::rsb) fn open_packet(self, index: usize) {
        self.navigate_files(
            Bookmark {
                location: BrowserLocation::Packet {
                    packet_index: index,
                    directory: Vec::new(),
                },
                ..Bookmark::default()
            },
            Visit::New,
        );
    }

    pub(in crate::workspaces::rsb) fn open_file_directory(self, directory: Vec<String>) {
        if let Some(packet) = self.packet.get_untracked() {
            self.navigate_files(
                Bookmark {
                    location: BrowserLocation::Packet {
                        packet_index: packet.record.index,
                        directory,
                    },
                    ..Bookmark::default()
                },
                Visit::New,
            );
        }
    }

    pub(in crate::workspaces::rsb) fn open_archive_root(self) {
        let selection = self.packet.with_untracked(|packet| {
            packet
                .as_ref()
                .map(|packet| SavedTarget::Packet(packet.record.index))
        });
        self.navigate_files(
            Bookmark {
                selection: selection.map(Selection::one).unwrap_or_default(),
                ..Bookmark::default()
            },
            Visit::New,
        );
    }

    pub(in crate::workspaces::rsb) fn up_file_directory(self) {
        let Some(packet) = self.packet.get_untracked() else {
            return;
        };
        let path = self.packet_dir.get_untracked();
        let (location, fallback) = if path.is_empty() {
            (
                BrowserLocation::Archive,
                SavedTarget::Packet(packet.record.index),
            )
        } else {
            let mut parent = path.clone();
            parent.pop();
            (
                BrowserLocation::Packet {
                    packet_index: packet.record.index,
                    directory: parent,
                },
                SavedTarget::Directory(path),
            )
        };
        let mut destination = self
            .file_history
            .with_untracked(|history| history.latest(&location).cloned())
            .unwrap_or(Bookmark {
                location,
                ..Bookmark::default()
            });
        if destination.selection.targets.is_empty() {
            destination.selection = Selection::one(fallback);
        }
        self.navigate_files(destination, Visit::New);
    }

    pub(in crate::workspaces::rsb) fn file_go(self, visit: Visit) {
        if let Some(destination) = self
            .file_history
            .with_untracked(|history| history.destination(visit).cloned())
        {
            self.navigate_files(destination, visit);
        }
    }

    pub(in crate::workspaces::rsb) fn clear_file_selection(self) {
        self.select_file_context(None);
    }

    pub(in crate::workspaces::rsb) fn select_file_context(self, target: Option<RowSelection>) {
        self.file_clicks.set(Clicks::default());
        if target.as_ref().is_none_or(|key| {
            !self
                .file_selection
                .with_untracked(|s| s.targets.contains(key))
        }) {
            self.set_file_selection(target);
        }
    }

    pub(in crate::workspaces::rsb) fn reset_file_scroll(self) {
        self.file_clicks.set(Clicks::default());
        self.file_scroll_y.set(Some(0.0));
        self.file_list.scroll_to_offset(Points(0.0), false);
    }

    pub(in crate::workspaces::rsb) fn refilter_files(self) {
        self.clear_file_selection();
        self.reset_file_scroll();
    }

    pub(in crate::workspaces::rsb) fn single_file_target(self) -> Option<RowSelection> {
        self.file_selection.with(|s| s.only().cloned())
    }

    pub(in crate::workspaces::rsb) fn multiple_file_targets(self) -> bool {
        self.file_selection.with(|s| s.targets.len() > 1)
    }

    /// An edit can rename a matching entry out of the current search. Bookmarks
    /// can also point to renamed packets. Never add an invisible row to a
    /// later extraction or deletion.
    pub(super) fn install_file_selection(self, selection: FileSelection) {
        let query = self
            .packet_query
            .with_untracked(|query| query.to_ascii_lowercase());
        let kind = self.file_kind.get_untracked();
        let directory = self.packet_dir.get_untracked();
        let packet = self.packet.get_untracked();
        let matches = |category: &str, name: &str| {
            (matches!(kind.as_str(), "" | "all") || kind == category)
                && (query.is_empty() || name.to_ascii_lowercase().contains(&query))
        };
        let visible = self.data.with_untracked(|data| {
            selection.map_keys(|key| {
                let keep = match key {
                    RowSelection::Packet(index) => {
                        packet.is_none()
                            && !data.removed.contains(index)
                            && packet_record_ref(&data.document, &data.edits, *index)
                                .is_some_and(|record| matches("packet", &record.info.name))
                    }
                    RowSelection::Directory(path) => {
                        let (name, parent) = path.split_last()?;
                        packet.is_some() && parent == directory && matches("directory", name)
                    }
                    RowSelection::File(index) => {
                        let file = packet.as_ref()?.files.get(*index)?;
                        let path = archive_path_components(&file.path);
                        let (name, parent) = path.split_last()?;
                        parent == directory && matches("file", name)
                    }
                };
                keep.then(|| key.clone())
            })
        });
        self.file_selection.set(visible);
        self.file_clicks.set(Clicks::default());
        self.update_file_preview();
    }

    fn set_file_selection(self, target: Option<RowSelection>) {
        self.change_file_selection(|s| *s = target.map(FileSelection::one).unwrap_or_default());
    }

    fn change_file_selection(self, apply: impl FnOnce(&mut FileSelection)) {
        let previous = self.file_selection.with_untracked(|s| s.only().cloned());
        self.file_selection.update(apply);
        if self
            .file_selection
            .with_untracked(|s| s.only() != previous.as_ref())
        {
            self.update_file_preview();
        }
    }

    pub(in crate::workspaces::rsb) fn start_file_press(
        self,
        target: RowSelection,
        event: &PressEvent,
    ) {
        if !self.busy() {
            self.file_clicks
                .update(|sequence| sequence.begin(target, event));
        }
    }

    pub(in crate::workspaces::rsb) fn press_file_row(
        self,
        rows: &[RowSelection],
        position: usize,
        target: &RowSelection,
        event: &PressEvent,
    ) {
        if self.busy() || rows.get(position) != Some(target) {
            return;
        }
        let toggle = event.modifiers.cmd || event.modifiers.ctrl;
        let range = event.modifiers.shift;
        let mut activate = false;
        if toggle || range {
            self.file_clicks.set(Clicks::default());
        } else {
            self.file_clicks
                .update(|sequence| activate = sequence.press(target, event.clicks));
        }
        self.change_file_selection(|s| s.select(rows, position, toggle, range));
        if activate {
            self.activate_file_row(target.clone());
        }
    }

    pub(in crate::workspaces::rsb) fn activate_file_row(self, target: RowSelection) {
        if self.busy() {
            return;
        }
        self.file_clicks.set(Clicks::default());
        if matches!(target, RowSelection::File(_))
            || !self
                .file_selection
                .with_untracked(|s| s.targets.contains(&target))
        {
            self.set_file_selection(Some(target.clone()));
        }
        match target {
            RowSelection::Packet(index) => self.open_packet(index),
            RowSelection::Directory(path) => self.open_file_directory(path),
            RowSelection::File(index) => {
                if let Some(packet) = self.packet.get_untracked() {
                    if packet.files.get(index).is_some_and(|file| {
                        file.is_part1 || file.path.to_ascii_lowercase().ends_with(".ptx")
                    }) {
                        self.open_file_preview();
                    } else {
                        self.open_packet_file(&packet, index);
                    }
                }
            }
        }
    }

    pub(in crate::workspaces::rsb) fn can_open_file_item(self) -> bool {
        !self.busy()
            && match self.single_file_target() {
                Some(RowSelection::Packet(_) | RowSelection::Directory(_)) => true,
                Some(RowSelection::File(index)) => self.packet.with(|packet| {
                    packet
                        .as_ref()
                        .and_then(|packet| packet.files.get(index))
                        .is_some_and(|file| file.is_part1 || packet_file_tool(&file.path).is_some())
                }),
                None => false,
            }
    }

    pub(in crate::workspaces::rsb) fn open_packet_file(
        self,
        packet: &PacketDocument,
        index: usize,
    ) {
        if self.busy() {
            return;
        }
        let Some(file) = packet.files.get(index) else {
            return;
        };
        if let Some(kind) = packet_file_tool(&file.path) {
            let name = file.path.rsplit(['/', '\\']).next().unwrap_or(&file.path);
            self.handoff
                .enqueue(kind, vec![ToolFile::new(name, file.data.clone())]);
        }
    }
}
