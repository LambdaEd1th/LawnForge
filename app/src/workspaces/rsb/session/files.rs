//! Physical-file navigation, lookup, selection, and handoff.

use std::sync::Arc;

use lawnforge_handoff::ToolFile;
use nsh_core::prelude::*;
use rsb_tool::{
    domain::{BrowserLocation, PacketDocument, RowSelection},
    processing,
};

use super::super::file_navigation::{Bookmark, Clicks, Selection, Visit};
use super::{RsbTab, packet_file_tool};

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
            selection: self
                .file_selection
                .get_untracked()
                .and_then(|selection| Selection::capture(selection, packet.as_deref())),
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
        let directory = match destination.location {
            BrowserLocation::Archive => Vec::new(),
            BrowserLocation::Packet { mut directory, .. } => {
                if let Some(packet) = &packet {
                    let folders = self.virtual_dirs(packet.record.index);
                    while !packet.directory_index.has_directory(&directory)
                        && !folders.iter().any(|path| path.starts_with(&directory))
                        && directory.pop().is_some()
                    {}
                }
                directory
            }
        };
        let selection = destination
            .selection
            .and_then(|value| value.restore(packet.as_deref()));
        batch(|| {
            self.close_preview();
            self.packet_dir.set(directory);
            self.packet_query.set(destination.query);
            if let Some(kind) = destination.kind {
                self.file_kind.set(kind);
            }
            if let Some(sort) = destination.sort {
                self.packet_sort.set(sort);
            }
            self.file_scroll_y.set(destination.scroll_y);
            self.file_route_revision
                .update(|revision| *revision = revision.wrapping_add(1));
            self.file_selection.set(selection);
            self.file_clicks.set(Clicks::default());
            self.packet.set(packet);
        });
        self.update_file_preview();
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
        if !self.begin("正在读取 RSG…") {
            return;
        }
        let snapshot = self.data.get_untracked();
        self.task(async move {
            let result = if snapshot.removed.contains(&index) {
                Err("该 RSG 已从当前归档移除".into())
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
                .map(|packet| Selection::Packet(packet.record.index))
        });
        self.navigate_files(
            Bookmark {
                selection,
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
                Selection::Packet(packet.record.index),
            )
        } else {
            let mut parent = path.clone();
            parent.pop();
            (
                BrowserLocation::Packet {
                    packet_index: packet.record.index,
                    directory: parent,
                },
                Selection::Directory(path),
            )
        };
        let mut destination = self
            .file_history
            .with_untracked(|history| history.latest(&location).cloned())
            .unwrap_or(Bookmark {
                location,
                ..Bookmark::default()
            });
        destination.selection.get_or_insert(fallback);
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
        self.set_file_selection(target);
    }

    pub(in crate::workspaces::rsb) fn reset_file_scroll(self) {
        self.file_scroll_y.set(Some(0.0));
        self.file_list.scroll_to_offset(Points(0.0), false);
    }

    pub(in crate::workspaces::rsb) fn refilter_files(self) {
        self.clear_file_selection();
        self.reset_file_scroll();
    }

    pub(super) fn set_file_selection(self, target: Option<RowSelection>) {
        if self.file_selection.get_untracked() != target {
            self.file_selection.set(target);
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

    pub(in crate::workspaces::rsb) fn press_file_row(self, target: RowSelection, clicks: u32) {
        if self.busy() {
            return;
        }
        let mut activate = false;
        self.file_clicks
            .update(|sequence| activate = sequence.press(&target, clicks));
        self.set_file_selection(Some(target.clone()));
        if activate {
            self.activate_file_row(target);
        }
    }

    pub(in crate::workspaces::rsb) fn activate_file_row(self, target: RowSelection) {
        if self.busy() {
            return;
        }
        self.file_clicks.set(Clicks::default());
        self.set_file_selection(Some(target.clone()));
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
            && match self.file_selection.get() {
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
        if let Some((kind, _)) = packet_file_tool(&file.path) {
            let name = file.path.rsplit(['/', '\\']).next().unwrap_or(&file.path);
            self.handoff
                .enqueue(kind, vec![ToolFile::new(name, file.data.clone())]);
        }
    }
}
