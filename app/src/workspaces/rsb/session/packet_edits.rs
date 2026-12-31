//! Physical RSG and packet-file edit dialogs and state updates.

use std::{collections::BTreeSet, future::Future, sync::Arc};

use nsh_core::prelude::*;
use rsb_tool::{
    archive::domain::{BrowserLocation, PacketDocument, RowSelection, archive_path_components},
    archive::editing,
    archive::packet_edit::{FileChange, FileEdit, VirtualDirectories, selected_file_indices},
    archive::packets::{PacketChange, PacketEdit},
    preview::texture_edit::{self, TextureAttributes, TextureImport},
};

use super::super::{
    file_navigation::{Bookmark, FileSelection, SavedTarget, Visit},
    notices,
    texture_dialog::{
        AttributeForm, AttributesDialog, AttributesTarget, ImportDraft, encoding_key,
        selected_encoding,
    },
};
use super::{
    ArchiveSnapshot, FileDialogMode, PHYSICAL_PICK_LIMIT, PacketFileDialog, PhysicalDeletion,
    RsbTab, RsgDialog, RsgEditMode, Scan, archive_log, pick_one_file, pick_packet_files,
};
use crate::file_io::Tone;

impl RsbTab {
    pub(in crate::workspaces::rsb) fn can_edit_packet_file(self) -> bool {
        !self.busy()
            && self.selected_file_index().is_some_and(|index| {
                self.packet.with(|packet| {
                    packet
                        .as_ref()
                        .is_some_and(|packet| index < packet.files.len())
                })
            })
    }

    pub(in crate::workspaces::rsb) fn virtual_dirs(self, index: usize) -> VirtualDirectories {
        self.file_directories
            .with(|entries| entries.get(&index).cloned().unwrap_or_default())
    }

    pub(in crate::workspaces::rsb) fn can_delete_file_context(self, target: &RowSelection) -> bool {
        match target {
            RowSelection::Packet(index) => self.data.with(|data| {
                !data.removed.contains(index)
                    && editing::packet_record(&data.document, &data.edits, *index).is_some()
            }),
            RowSelection::Directory(path) => self.packet.with(|packet| {
                packet.as_ref().is_some_and(|packet| {
                    packet.directory_index.directory_summary(path).0 > 0
                        || self.file_directories.with(|entries| {
                            entries.get(&packet.record.index).is_some_and(|dirs| {
                                dirs.iter().any(|candidate| candidate.starts_with(path))
                            })
                        })
                })
            }),
            RowSelection::File(index) => self.packet.with(|packet| {
                packet
                    .as_ref()
                    .is_some_and(|packet| *index < packet.files.len())
            }),
        }
    }

    pub(in crate::workspaces::rsb) fn ask_delete_selection(self) {
        if self.busy() || !self.multiple_file_targets() {
            return;
        }
        let targets = self.file_selection.get_untracked().targets;
        let packet = self.packet.get_untracked();
        let selected = targets.len();
        let prompt = if let Some(packet) = &packet {
            let Ok(files) = selected_file_indices(packet, &targets) else {
                return;
            };
            nsh_core::t!(
                "archive-delete-confirm",
                selected = selected,
                count = files.len()
            )
        } else {
            let Some(count) = self.data.with_untracked(|data| {
                targets.iter().try_fold(0_u64, |sum, target| {
                    let RowSelection::Packet(index) = target else {
                        return None;
                    };
                    let record = editing::packet_record_ref(&data.document, &data.edits, *index)?;
                    Some(sum + u64::from(record.info.ptx_number))
                })
            }) else {
                return;
            };
            nsh_core::t!("rsb-delete-packets", selected = selected, count = count)
        };
        batch(|| {
            self.show_file_properties.set(false);
            self.file_error.set(None);
            self.physical_deletion.set(Some(PhysicalDeletion {
                packet,
                targets,
                prompt,
            }));
        });
    }

    pub(in crate::workspaces::rsb) fn dismiss_physical_deletion(self) {
        if !self.busy() {
            self.physical_deletion.set(None);
            self.file_error.set(None);
        }
    }

    pub(in crate::workspaces::rsb) fn apply_physical_deletion(self) {
        let Some(draft) = self.physical_deletion.get_untracked() else {
            return;
        };
        // A confirmation never transfers to another packet or selection.
        let same = draft.packet.as_ref().map_or_else(
            || self.packet.with_untracked(Option::is_none),
            |packet| self.same_packet(packet),
        );
        if !same
            || !self
                .file_selection
                .with_untracked(|s| s.targets == draft.targets)
        {
            self.dismiss_physical_deletion();
            return;
        }
        if !self.begin(nsh_core::t!("rsb.deleting")) {
            return;
        }
        self.file_error.set(None);
        if let Some(packet) = draft.packet {
            let change = FileChange::DeleteMany {
                targets: draft.targets,
            };
            self.run_file_edit(packet, true, async move { Ok(Some(change)) });
        } else {
            let indices = draft
                .targets
                .into_iter()
                .filter_map(|target| match target {
                    RowSelection::Packet(index) => Some(index),
                    _ => None,
                })
                .collect();
            self.run_packet_edit(true, async move {
                Ok(Some(PacketChange::RemoveMany { indices }))
            });
        }
    }

    pub(in crate::workspaces::rsb) fn can_edit_file_item(self) -> bool {
        !self.busy()
            && self.packet.with(Option::is_some)
            && self.file_selection.with(|target| {
                matches!(
                    target.only(),
                    Some(RowSelection::File(_) | RowSelection::Directory(_))
                )
            })
    }

    pub(in crate::workspaces::rsb) fn selected_packet(self) -> Option<usize> {
        match self.single_file_target() {
            Some(RowSelection::Packet(index)) => Some(index),
            _ => None,
        }
    }

    pub(in crate::workspaces::rsb) fn open_rsg_dialog(self, mode: RsgEditMode) {
        if self.busy() {
            return;
        }
        let (draft, flags) = if mode == RsgEditMode::Add {
            let name = self.data.with_untracked(|data| {
                let names: BTreeSet<_> =
                    editing::visible_packet_records(&data.document, &data.edits, &data.removed)
                        .into_iter()
                        .map(|record| record.info.name.to_ascii_lowercase())
                        .collect();
                std::iter::once("NewRsg".to_string())
                    .chain((2..).map(|suffix| format!("NewRsg_{suffix}")))
                    .find(|name| !names.contains(&name.to_ascii_lowercase()))
                    .expect("an unused RSG name")
            });
            (
                RsgDialog {
                    mode,
                    index: None,
                    name,
                    textures: 0,
                },
                2,
            )
        } else {
            let Some(index) = self.selected_packet() else {
                return;
            };
            let Some(record) = self
                .data
                .with_untracked(|data| editing::packet_record(&data.document, &data.edits, index))
            else {
                return;
            };
            let flags = record.header.as_ref().map_or(0, |header| header.flags);
            (
                RsgDialog {
                    mode,
                    index: Some(index),
                    name: record.info.name,
                    textures: record.info.ptx_number,
                },
                flags,
            )
        };
        batch(|| {
            self.show_file_properties.set(false);
            self.file_error.set(None);
            self.file_name.set(draft.name.clone());
            self.rsg_compression.set(flags.to_string());
            self.rsg_dialog.set(Some(draft));
        });
    }

    pub(in crate::workspaces::rsb) fn dismiss_rsg_dialog(self) {
        if !self.busy() {
            self.rsg_dialog.set(None);
            self.file_error.set(None);
        }
    }

    pub(in crate::workspaces::rsb) fn apply_rsg_dialog(self) {
        let Some(draft) = self.rsg_dialog.get_untracked() else {
            return;
        };
        let name = self.file_name.get_untracked();
        let flags = self.rsg_compression.get_untracked().parse::<u32>().ok();
        let change = match (draft.mode, draft.index) {
            (RsgEditMode::Add, None) => PacketChange::Add {
                name,
                flags: flags.unwrap_or(2),
            },
            (RsgEditMode::Rename, Some(index)) => PacketChange::Change {
                index,
                name,
                flags: None,
            },
            (RsgEditMode::Properties, Some(index)) => PacketChange::Change { index, name, flags },
            (RsgEditMode::Remove, Some(index)) => PacketChange::Remove { index },
            _ => return,
        };
        if self.begin(nsh_core::t!("rsb.updating")) {
            self.file_error.set(None);
            self.run_packet_edit(true, async move { Ok(Some(change)) });
        }
    }

    pub(in crate::workspaces::rsb) fn replace_selected_packet(self) {
        let Some(index) = self.selected_packet() else {
            return;
        };
        if self.begin(nsh_core::t!("rsb.reading-replacement")) {
            let pick = pick_one_file(PHYSICAL_PICK_LIMIT);
            self.run_packet_edit(false, async move {
                Ok(pick.await?.map(|file| PacketChange::Replace {
                    index,
                    raw: file.data,
                }))
            });
        }
    }

    fn run_packet_edit(
        self,
        in_dialog: bool,
        change: impl Future<Output = Result<Option<PacketChange>, String>> + 'static,
    ) {
        let snapshot = self.data.get_untracked();
        self.task(async move {
            let result = async {
                let Some(change) = change.await? else {
                    return Ok(None);
                };
                self.operation.set(Some(nsh_core::t!("rsb.updating")));
                let edit = PacketEdit {
                    archive: snapshot.document,
                    edits: snapshot.edits,
                    removed: snapshot.removed,
                    ptx: Arc::unwrap_or_clone(snapshot.ptx),
                };
                #[cfg(target_arch = "wasm32")]
                let commit = edit.apply(change).await?;
                #[cfg(not(target_arch = "wasm32"))]
                let commit = blocking(move || pollster::block_on(edit.apply(change)))
                    .await
                    .map_err(|error| error.to_string())??;
                Ok::<_, String>(Some(commit))
            }
            .await;
            if !self.owner.is_live() {
                return;
            }
            batch(|| {
                self.operation.set(None);
                match result {
                    Ok(Some(commit)) => {
                        let selected = self.selected_resource().map(|row| row.entry);
                        if !commit.removed.is_empty() {
                            self.file_history
                                .update(|history| history.forget_packets(&commit.removed));
                            self.file_directories.update(|dirs| {
                                dirs.retain(|index, _| !commit.removed.contains(index))
                            });
                        }
                        self.data.set(ArchiveSnapshot {
                            document: commit.edit.archive,
                            edits: commit.edit.edits,
                            removed: commit.edit.removed,
                            ptx: Arc::new(commit.edit.ptx),
                        });
                        self.install_file_selection(
                            commit
                                .focus
                                .map(|i| FileSelection::one(RowSelection::Packet(i)))
                                .unwrap_or_default(),
                        );
                        if in_dialog {
                            self.dismiss_rsg_dialog();
                            self.dismiss_physical_deletion();
                        }
                        archive_log(Tone::Normal, "Edited RSG packet; archive is not saved");
                        self.status(notices::packet(commit.outcome), false);
                        if !self.scan.with_untracked(|scan| matches!(scan, Scan::Idle)) {
                            self.refresh(selected);
                        }
                    }
                    Ok(None) => {}
                    Err(error) => {
                        archive_log(Tone::Error, "Could not edit RSG packet");
                        if in_dialog {
                            self.file_error.set(Some(error));
                        } else {
                            self.status(nsh_core::t!("rsb.edit-error", error = error), true);
                        }
                    }
                }
            });
        });
    }

    pub(in crate::workspaces::rsb) fn selected_file_index(self) -> Option<usize> {
        match self.single_file_target() {
            Some(RowSelection::File(index)) => Some(index),
            _ => None,
        }
    }

    pub(super) fn focused_packet_file(self) -> Option<(Arc<PacketDocument>, usize)> {
        let packet = self.packet.get_untracked()?;
        let Some(RowSelection::File(index)) =
            self.file_selection.with_untracked(|s| s.only().cloned())
        else {
            return None;
        };
        (index < packet.files.len()).then_some((packet, index))
    }

    pub(in crate::workspaces::rsb) fn add_packet_files(self) {
        self.add_packet_files_at(self.packet_dir.get_untracked());
    }

    pub(in crate::workspaces::rsb) fn add_packet_files_at(self, directory: Vec<String>) {
        let Some(packet) = self.packet.get_untracked() else {
            return;
        };
        if !self.begin(nsh_core::t!("common.reading")) {
            return;
        }
        let pick = pick_packet_files(true, PHYSICAL_PICK_LIMIT);
        self.task(async move {
            let selection = pick.await;
            if !self.owner.is_live() {
                return;
            }
            batch(|| {
                self.operation.set(None);
                match selection {
                    Ok(files) if !files.is_empty() => {
                        self.file_error.set(None);
                        self.import_as_texture.set(false);
                        self.import_dialog.set(Some(ImportDraft {
                            packet,
                            directory,
                            files,
                        }));
                    }
                    Ok(_) => {}
                    Err(error) => self.status(nsh_core::t!("rsb.read-error", error = error), true),
                }
            });
        });
    }

    pub(in crate::workspaces::rsb) fn dismiss_import_dialog(self) {
        if !self.busy() {
            self.import_dialog.set(None);
            self.file_error.set(None);
        }
    }

    pub(in crate::workspaces::rsb) fn confirm_import_dialog(self) {
        if self.busy() {
            return;
        }
        let mut draft = None;
        self.import_dialog.update(|current| draft = current.take());
        let Some(mut draft) = draft else { return };
        if !self.same_packet(&draft.packet) {
            return;
        }
        if self.import_as_texture.get_untracked()
            && let Some(kind) = draft.texture()
        {
            let defaults = self.data.with_untracked(|data| {
                texture_edit::import_defaults(
                    &draft.files[0],
                    kind,
                    &draft.directory,
                    &draft.packet,
                    &data.ptx,
                )
            });
            match defaults {
                Ok(defaults) => batch(|| {
                    let file = Arc::new(draft.files.pop().expect("texture import has one file"));
                    self.file_error.set(None);
                    self.attributes_form
                        .set(AttributeForm::new(defaults.path, Some(defaults.attributes)));
                    self.texture_encoding
                        .set(encoding_key(defaults.encoding).into());
                    self.attributes_dialog.set(Some(AttributesDialog {
                        packet: draft.packet,
                        target: AttributesTarget::Add { file, kind },
                    }));
                }),
                Err(error) => batch(|| {
                    self.file_error.set(Some(error));
                    self.import_dialog.set(Some(draft));
                }),
            }
        } else if self.begin(nsh_core::t!("archive.adding")) {
            self.run_file_edit(draft.packet, false, async move {
                Ok(Some(FileChange::Add {
                    directory: draft.directory,
                    files: draft.files,
                }))
            });
        }
    }

    pub(in crate::workspaces::rsb) fn replace_packet_file(self) {
        let Some((packet, index)) = self.focused_packet_file() else {
            return;
        };
        if !self.begin(nsh_core::t!("rsb.reading-file")) {
            return;
        }
        let pick = pick_one_file(PHYSICAL_PICK_LIMIT);
        self.run_file_edit(packet, false, async move {
            Ok(pick.await?.map(|file| FileChange::Replace {
                index,
                data: file.data,
            }))
        });
    }

    fn same_packet(self, packet: &Arc<PacketDocument>) -> bool {
        self.packet.with_untracked(|current| {
            current
                .as_ref()
                .is_some_and(|current| Arc::ptr_eq(current, packet))
        })
    }

    pub(in crate::workspaces::rsb) fn open_file_attributes(self) {
        let Some((packet, index)) = self.focused_packet_file() else {
            return;
        };
        if self.busy() {
            return;
        }
        let file = &packet.files[index];
        let attributes = self
            .data
            .with_untracked(|data| TextureAttributes::for_file(&packet, file, &data.ptx));
        let form = AttributeForm::new(file.path.clone(), attributes);
        batch(|| {
            self.show_file_properties.set(false);
            self.file_error.set(None);
            self.attributes_form.set(form);
            self.attributes_dialog.set(Some(AttributesDialog {
                packet,
                target: AttributesTarget::File {
                    index,
                    has_texture: attributes.is_some(),
                },
            }));
        });
    }

    pub(in crate::workspaces::rsb) fn dismiss_attributes_dialog(self) {
        if !self.busy() {
            self.attributes_dialog.set(None);
            self.file_error.set(None);
        }
    }

    pub(in crate::workspaces::rsb) fn apply_attributes_dialog(self) {
        if self.busy() {
            return;
        }
        let Some(draft) = self.attributes_dialog.get_untracked() else {
            return;
        };
        if !self.same_packet(&draft.packet) {
            self.dismiss_attributes_dialog();
            return;
        }
        let form = self.attributes_form.get_untracked();
        let change = (|| {
            let change = match draft.target {
                AttributesTarget::Add { file, kind } => {
                    let attributes = form.texture()?;
                    let encoding = (kind == TextureImport::Raster)
                        .then(|| selected_encoding(&self.texture_encoding.get_untracked()));
                    FileChange::AddTexture {
                        path: form.path,
                        data: file.data.clone(),
                        encoding,
                        attributes,
                    }
                }
                AttributesTarget::File { index, has_texture } => {
                    let texture = has_texture.then(|| form.texture()).transpose()?;
                    FileChange::Properties {
                        index,
                        path: form.path,
                        texture,
                    }
                }
            };
            Ok::<_, String>(change)
        })();
        let change = match change {
            Ok(change) => change,
            Err(error) => {
                self.file_error.set(Some(error));
                return;
            }
        };
        if self.begin(nsh_core::t!("rsb.processing")) {
            self.file_error.set(None);
            self.run_file_edit(draft.packet, true, async move { Ok(Some(change)) });
        }
    }

    pub(in crate::workspaces::rsb) fn open_file_dialog(self, mode: FileDialogMode) {
        self.open_file_dialog_at(mode, self.packet_dir.get_untracked());
    }

    pub(in crate::workspaces::rsb) fn create_file_directory_at(self, parent: Vec<String>) {
        self.open_file_dialog_at(FileDialogMode::CreateDirectory, parent);
    }

    fn open_file_dialog_at(self, mode: FileDialogMode, parent: Vec<String>) {
        if self.busy() {
            return;
        }
        let Some(packet) = self.packet.get_untracked() else {
            return;
        };
        let (target, path, name) = if mode == FileDialogMode::CreateDirectory {
            let folders = self.virtual_dirs(packet.record.index);
            let items = packet
                .directory_index
                .items_with_virtual(&parent, folders.iter());
            let name = std::iter::once(nsh_core::t!("studio-folder-new"))
                .chain((2..).map(|suffix| nsh_core::t!("rsb.folder-name", suffix = suffix)))
                .find(|candidate| {
                    !items
                        .iter()
                        .any(|item| item.name().eq_ignore_ascii_case(candidate))
                })
                .expect("an unused folder name");
            let path = if parent.is_empty() {
                nsh_core::t!("rsb.root")
            } else {
                parent.join("/")
            };
            (RowSelection::Directory(parent), path, name)
        } else {
            let Some(target) = self.file_selection.with_untracked(|s| s.only().cloned()) else {
                return;
            };
            let path = match &target {
                RowSelection::File(index) => {
                    let Some(file) = packet.files.get(*index) else {
                        return;
                    };
                    file.path.clone()
                }
                RowSelection::Directory(path) => path.join("/"),
                RowSelection::Packet(_) => return,
            };
            let name = path.rsplit(['/', '\\']).next().unwrap_or(&path).to_string();
            (target, path, name)
        };
        batch(|| {
            self.file_error.set(None);
            self.file_name.set(name);
            self.file_dialog.set(Some(PacketFileDialog {
                packet,
                target,
                mode,
                path,
            }));
        });
    }

    pub(in crate::workspaces::rsb) fn dismiss_file_dialog(self) {
        if !self.busy() {
            self.file_dialog.set(None);
            self.file_error.set(None);
        }
    }

    pub(in crate::workspaces::rsb) fn apply_file_dialog(self) {
        let Some(draft) = self.file_dialog.get_untracked() else {
            return;
        };
        if !self.same_packet(&draft.packet) {
            self.dismiss_file_dialog();
            return;
        }
        let name = self.file_name.get_untracked().trim().to_string();
        let change = match (draft.mode, draft.target) {
            (FileDialogMode::CreateDirectory, RowSelection::Directory(parent)) => {
                FileChange::CreateDirectory { parent, name }
            }
            (FileDialogMode::Rename, RowSelection::File(index)) => {
                FileChange::Rename { index, name }
            }
            (FileDialogMode::Rename, RowSelection::Directory(path)) => {
                FileChange::RenameDirectory { path, name }
            }
            (FileDialogMode::Delete, RowSelection::File(index)) => FileChange::Delete { index },
            (FileDialogMode::Delete, RowSelection::Directory(path)) => {
                FileChange::DeleteDirectory { path }
            }
            _ => return,
        };
        if !self.begin(nsh_core::t!("rsb.editing")) {
            return;
        }
        self.file_error.set(None);
        self.run_file_edit(draft.packet, true, async move { Ok(Some(change)) });
    }

    fn run_file_edit(
        self,
        original: Arc<PacketDocument>,
        from_dialog: bool,
        change: impl Future<Output = Result<Option<FileChange>, String>> + 'static,
    ) {
        let snapshot = self.data.get_untracked();
        let index = original.record.index;
        let directories = self.virtual_dirs(index);
        self.task(async move {
            let result = async {
                let Some(change) = change.await? else {
                    return Ok(None);
                };
                self.operation.set(Some(nsh_core::t!("rsb.repacking")));
                let edit = FileEdit {
                    archive: snapshot.document,
                    packet: original.clone(),
                    edits: snapshot.edits,
                    ptx: Arc::unwrap_or_clone(snapshot.ptx),
                    directories,
                };
                let check = matches!(&change, FileChange::Replace { index, .. }
                    if original.files.get(*index).is_some_and(|file| rsb_tool::resources::is_manifest_path(&file.path)));
                let apply = async move {
                    let commit = edit.apply(change).await?;
                    let warning = if check && commit.packed {
                        rsb_tool::archive::checks::manifest_issues(&commit.edit.archive, &commit.edit.edits, &snapshot.removed)
                            .await.into_iter().next()
                    } else {
                        None
                    };
                    Ok::<_, String>((commit, warning))
                };
                #[cfg(target_arch = "wasm32")]
                let commit = apply.await?;
                #[cfg(not(target_arch = "wasm32"))]
                let commit = blocking(move || pollster::block_on(apply))
                    .await.map_err(|error| error.to_string())??;
                Ok::<_, String>(Some(commit))
            }
            .await;
            if !self.owner.is_live() {
                return;
            }
            batch(|| {
                self.operation.set(None);
                match result {
                    Ok(Some((commit, warning))) => {
                        let selected = self.selected_resource().map(|row| row.entry);
                        if commit.packed {
                            self.data.update(|data| {
                                data.document = commit.edit.archive;
                                data.edits = commit.edit.edits;
                                data.ptx = Arc::new(commit.edit.ptx);
                            });
                        }
                        self.file_directories.update(|dirs| {
                            if commit.edit.directories.is_empty() {
                                dirs.remove(&index);
                            } else {
                                dirs.insert(index, commit.edit.directories);
                            }
                        });
                        // Complete the edit for its original packet without
                        // changing a different view the user navigated to.
                        if self.same_packet(&original) {
                            self.install_file_edit(commit.edit.packet, commit.focus);
                        }
                        if from_dialog {
                            self.dismiss_file_dialog();
                            self.dismiss_physical_deletion();
                            self.dismiss_attributes_dialog();
                        }
                        archive_log(
                            Tone::Normal,
                            if commit.packed {
                                "Edited file in RSG; archive is not saved"
                            } else {
                                "Updated virtual RSG folders"
                            },
                        );
                        if let Some(issue) = warning {
                            self.status(notices::save_issue(issue), true);
                        } else {
                            self.status(notices::file(commit.outcome, commit.packed), false);
                        }
                        if commit.packed
                            && !self.scan.with_untracked(|scan| matches!(scan, Scan::Idle))
                        {
                            self.refresh(selected);
                        }
                    }
                    Ok(None) => {}
                    Err(error) => {
                        archive_log(Tone::Error, "Could not edit file in RSG");
                        if from_dialog {
                            self.file_error.set(Some(error));
                        } else {
                            self.status(nsh_core::t!("rsb.edit-error", error = error), true);
                        }
                    }
                }
            });
        });
    }

    fn install_file_edit(self, packet: Arc<PacketDocument>, focus: Option<RowSelection>) {
        if let Some(RowSelection::File(index)) = focus
            && let Some(file) = packet.files.get(index)
        {
            let mut parent = archive_path_components(&file.path);
            parent.pop();
            if parent != self.packet_dir.get_untracked() {
                self.visit_file_location(
                    Visit::New,
                    self.file_bookmark(),
                    Bookmark {
                        location: BrowserLocation::Packet {
                            packet_index: packet.record.index,
                            directory: parent,
                        },
                        kind: Some("all".into()),
                        selection: rsb_tool::archive::view_model::Selection::one(
                            SavedTarget::File(file.path.clone()),
                        ),
                        ..Bookmark::default()
                    },
                    Some(packet),
                );
                return;
            }
        }
        self.packet.set(Some(packet));
        self.install_file_selection(focus.map(FileSelection::one).unwrap_or_default());
    }
}
