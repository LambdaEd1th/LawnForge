//! Resource catalog scanning, navigation, editing, and cross-tool handoff.

use std::sync::Arc;

use crate::{open_in_tool::CompanionSource, workspaces::archive_browser::entry};
use lawnforge_handoff::{EntryAction, ToolFile, ToolKind};
use nsh_core::prelude::*;
use rsb_tool::archive::domain::PacketDocument;
use rsb_tool::{
    resources::actions,
    resources::browser::{BrowserSelection, BrowserTarget, NavigationHistory},
    resources::edit::{self, ResourceDraft, ResourceEditMode},
    resources::{MappedResource, MappingState, ResourceCatalog, ResourceEntry},
};

use super::super::catalog;
use super::{
    ArchiveSnapshot, CatalogView, MAX_PICKED_BYTES, RsbTab, Scan, archive_log, pick_one_file,
};
use crate::{app_logs::push_application_log, file_io::Tone};

impl RsbTab {
    pub(in crate::workspaces::rsb) fn ensure_scan(self) {
        if self.scan.with_untracked(|scan| matches!(scan, Scan::Idle)) {
            self.refresh(None);
        }
    }

    pub(in crate::workspaces::rsb) fn rescan(self) {
        if !self.busy() && !self.scan.with(|scan| matches!(scan, Scan::Loading)) {
            self.refresh(self.selected_resource().map(|row| row.entry));
        }
    }

    pub(super) fn refresh(self, selection: Option<ResourceEntry>) {
        self.refresh_prepared(selection, None);
    }

    fn refresh_prepared(
        self,
        selection: Option<ResourceEntry>,
        prepared: Option<catalog::Prepared>,
    ) {
        let epoch = self.scan_epoch.get_untracked().wrapping_add(1);
        batch(|| {
            self.scan_epoch.set(epoch);
            self.scan.set(Scan::Loading);
            self.selection.set(BrowserSelection::default());
            self.viewer.close();
        });
        let snapshot = self.data.get_untracked();
        let imports = self.imports.get_untracked();
        self.task(async move {
            let result = catalog::scan(snapshot, imports, prepared).await;
            if !self.owner.is_live() || self.scan_epoch.get_untracked() != epoch {
                return;
            }
            batch(|| match result {
                Ok(ready) => {
                    if !self.history.with_untracked(|history| {
                        ready.tree.directories.contains_key(history.current())
                    }) {
                        self.history.set(NavigationHistory::default());
                    }
                    if let Some(entry) = selection
                        && let Some(index) = ready.catalog.rows.iter().position(|row| {
                            row.entry.id == entry.id
                                && row.entry.subgroup == entry.subgroup
                                && row.entry.path == entry.path
                                && row.entry.resolution == entry.resolution
                                && row.entry.language == entry.language
                        })
                    {
                        self.selection
                            .set(BrowserSelection::one(BrowserTarget::Resource(index)));
                    }
                    self.scan.set(Scan::Ready(Arc::new(ready)));
                    archive_log(Tone::Normal, "Indexed resources");
                }
                Err(error) => {
                    self.scan.set(Scan::Failed(error));
                    archive_log(Tone::Error, "Could not index resources");
                }
            });
        });
    }

    pub(in crate::workspaces::rsb) fn can_import(self) -> bool {
        !self.busy() && !self.scan.with(|scan| matches!(scan, Scan::Loading))
    }

    pub(in crate::workspaces::rsb) fn import_manifest(self) {
        if !self.can_import() || !self.begin(nsh_core::t!("rsb.importing")) {
            return;
        }
        let pick = catalog::pick_manifest(self.imports.get_untracked());
        self.task(async move {
            let result = pick.await;
            if !self.owner.is_live() {
                return;
            }
            batch(|| {
                self.operation.set(None);
                match result {
                    Ok(Some(import)) => {
                        let selection = self.selected_resource().map(|row| row.entry);
                        self.imports.set(import.imports);
                        archive_log(Tone::Normal, "Imported resource manifest for mapping");
                        self.status(
                            nsh_core::t!("rsb.imported", name = import.name, count = import.count),
                            false,
                        );
                        self.refresh_prepared(selection, import.prepared);
                    }
                    Ok(None) => {}
                    // A failed import never mutates the existing catalog or the archive.
                    Err(error) => {
                        archive_log(Tone::Error, "Could not import resource manifest");
                        self.status(nsh_core::t!("rsb.import-error", error = error), true);
                    }
                }
            });
        });
    }

    pub(in crate::workspaces::rsb) fn navigate(self, path: String, catalog: &CatalogView) {
        batch(|| {
            self.expanded
                .update(|expanded| expanded.extend(catalog.tree.breadcrumbs(&path)));
            self.history.update(|history| history.navigate(path));
            self.query.set(String::new());
            self.selection.set(BrowserSelection::default());
        });
    }

    pub(in crate::workspaces::rsb) fn go(self, forward: bool) {
        batch(|| {
            self.history.update(|history| {
                if forward {
                    history.forward()
                } else {
                    history.back()
                }
            });
            self.query.set(String::new());
            self.selection.set(BrowserSelection::default());
        });
    }

    pub(in crate::workspaces::rsb) fn selected_resource(self) -> Option<MappedResource> {
        let Some(BrowserTarget::Resource(index)) = self.selection.with(|sel| sel.only().cloned())
        else {
            return None;
        };
        self.scan.with(|scan| match scan {
            Scan::Ready(view) => view.catalog.rows.get(index).cloned(),
            _ => None,
        })
    }

    pub(in crate::workspaces::rsb) fn open_resource(self, row: MappedResource, mode: entry::Open) {
        if self.busy() || !actions::can_extract(&row) {
            return;
        }
        let action = mode.apply(actions::entry_action(&row));
        match action {
            EntryAction::Image if actions::uses_texture_metadata(&row) => self.preview_row(row),
            EntryAction::Archive => self.nested_archive(),
            _ => self.open_entry(OpenEntry::Logical(Box::new(row)), action),
        }
    }

    pub(super) fn open_packet_file(
        self,
        packet: Arc<PacketDocument>,
        index: usize,
        mode: entry::Open,
    ) {
        let Some(file) = packet.files.get(index) else {
            return;
        };
        let action = mode.apply(super::packet_action(file));
        match action {
            EntryAction::Archive => self.nested_archive(),
            _ => self.open_entry(OpenEntry::Physical(packet, index), action),
        }
    }

    fn nested_archive(self) {
        self.status(nsh_core::t!("archive.nested"), false);
        archive_log(Tone::Normal, "Skipped nested archive");
    }

    fn open_entry(self, input: OpenEntry, action: EntryAction) {
        let pam = action == EntryAction::Tool(ToolKind::Pam);
        if !self.begin(if pam {
            nsh_core::t!("rsb.pam")
        } else {
            nsh_core::t!("rsb.reading-resource")
        }) {
            return;
        }
        let snapshot = self.data.get_untracked();
        let scan = self.scan.get_untracked();
        let imports = self.imports.get_untracked();
        self.task(async move {
            // Only a physical PAM can need a manifest before the logical view
            // has been visited. Never change the logical selection or filters.
            let catalog = match scan {
                Scan::Ready(ready) => Some(ready.catalog.clone()),
                _ if pam => catalog::scan(snapshot.clone(), imports, None)
                    .await
                    .ok()
                    .map(|view| view.catalog),
                _ => None,
            };
            let job = files_for_tool(snapshot, input, action, catalog);
            #[cfg(target_arch = "wasm32")]
            let result = job.await;
            #[cfg(not(target_arch = "wasm32"))]
            let result = blocking(move || pollster::block_on(job))
                .await
                .map_err(|error| error.to_string())
                .and_then(|result| result);
            if !self.owner.is_live() {
                return;
            }
            batch(|| {
                self.operation.set(None);
                match result {
                    Ok(Opened::Archive) => self.nested_archive(),
                    Ok(Opened::Preview(action, file)) => {
                        self.show_file_properties.set(false);
                        self.viewer.open(action, file);
                    }
                    Ok(Opened::Bank(file, origin)) => {
                        self.handoff.enqueue_bank(file, origin);
                        archive_log(Tone::Normal, "Sent bank and archive source to BNK");
                    }
                    Ok(Opened::Files(kind, files, warnings)) => {
                        if !warnings.is_empty() {
                            push_application_log(
                                "RSB",
                                "WARN",
                                "OPEN",
                                format!(
                                    "{} notice(s) while gathering linked assets",
                                    warnings.len()
                                ),
                            );
                        }
                        archive_log(Tone::Normal, "Sent resource to another tool");
                        self.status(
                            nsh_core::t!(
                                "rsb.sent",
                                tool = kind.label(),
                                images = files.len().saturating_sub(1),
                                notes = warnings.len()
                            ),
                            false,
                        );
                        self.handoff.enqueue(kind, files);
                    }
                    Err(error) => {
                        archive_log(Tone::Error, "Could not read resource for another tool");
                        self.status(nsh_core::t!("rsb.open-error", error = error), true);
                    }
                }
            });
        });
    }

    pub(in crate::workspaces::rsb) fn open_draft(self, mode: ResourceEditMode) {
        if self.busy() {
            return;
        }
        let Scan::Ready(ready) = self.scan.get_untracked() else {
            return;
        };
        let current = self.selected_resource();
        let mut entry = current
            .as_ref()
            .map(|row| row.entry.clone())
            .unwrap_or_default();
        if mode == ResourceEditMode::Add {
            if entry.source.is_empty()
                || current.is_some_and(|row| row.state == MappingState::Unlisted)
            {
                entry = ready
                    .catalog
                    .rows
                    .iter()
                    .find(|row| row.state != MappingState::Unlisted)
                    .map(|row| row.entry.clone())
                    .unwrap_or_default();
            }
            entry.id.clear();
            entry.path.clear();
            entry.parent.clear();
            entry.atlas = false;
            entry.region = None;
            entry.kind = "File".into();
        }
        batch(|| {
            self.replacement.set(None);
            self.draft_error.set(None);
            self.draft.set(Some(ResourceDraft::new(mode, entry)));
        });
    }

    pub(in crate::workspaces::rsb) fn cancel_draft(self) {
        if !self.busy() {
            batch(|| {
                self.draft.set(None);
                self.draft_error.set(None);
                self.replacement.set(None);
            });
        }
    }

    pub(in crate::workspaces::rsb) fn choose_replacement(self) {
        if !self.begin(nsh_core::t!("rsb.reading-content")) {
            return;
        }
        let pick = pick_one_file(MAX_PICKED_BYTES);
        self.task(async move {
            let result = pick.await;
            if !self.owner.is_live() {
                return;
            }
            batch(|| {
                self.operation.set(None);
                match result {
                    Ok(Some(file)) => {
                        self.replacement.set(Some(Arc::new(file)));
                        self.draft_error.set(None);
                    }
                    Ok(None) => {}
                    Err(error) => self.draft_error.set(Some(error)),
                }
            });
        });
    }

    pub(in crate::workspaces::rsb) fn apply_draft(self) {
        let (Some(draft), Scan::Ready(ready)) =
            (self.draft.get_untracked(), self.scan.get_untracked())
        else {
            return;
        };
        if !self.begin(nsh_core::t!("rsb.applying")) {
            return;
        }
        let change = draft.change(
            self.replacement
                .with_untracked(|file| file.as_deref().cloned()),
        );
        let change = match change {
            Ok(change) => change,
            Err(error) => {
                archive_log(Tone::Error, "Could not edit resource");
                self.operation.set(None);
                self.draft_error.set(Some(error));
                return;
            }
        };
        let selection = change.after.clone();
        let snapshot = self.data.get_untracked();
        self.draft_error.set(None);
        self.task(async move {
            let apply = edit::apply(
                snapshot.document.clone(),
                snapshot.edits,
                snapshot.removed,
                Arc::unwrap_or_clone(snapshot.ptx),
                ready.catalog.clone(),
                change,
            );
            #[cfg(target_arch = "wasm32")]
            let result = apply.await;
            #[cfg(not(target_arch = "wasm32"))]
            let result = blocking(move || pollster::block_on(apply))
                .await
                .map_err(|error| error.to_string())
                .and_then(|result| result);
            if !self.owner.is_live() {
                return;
            }
            batch(|| {
                self.operation.set(None);
                match result {
                    Ok(commit) => {
                        self.data.update(|data| {
                            Arc::make_mut(&mut data.document).metadata_override = commit.metadata;
                            data.edits = commit.edits;
                            data.ptx = Arc::new(commit.ptx);
                        });
                        self.packet.set(None);
                        self.invalidate_file_preview();
                        self.file_selection.set(Default::default());
                        self.cancel_draft();
                        self.refresh(selection);
                        archive_log(Tone::Normal, "Edited resource; archive is not saved");
                        let message = match commit.updated_manifests {
                            Some(count) => nsh_core::t!("rsb-edit.definitions", count = count),
                            None => nsh_core::t!("rsb-edit.content"),
                        };
                        self.status(message, false);
                    }
                    Err(error) => {
                        archive_log(Tone::Error, "Could not edit resource");
                        self.draft_error.set(Some(error));
                    }
                }
            });
        });
    }
}

enum OpenEntry {
    Logical(Box<MappedResource>),
    Physical(Arc<PacketDocument>, usize),
}

enum Opened {
    Archive,
    Preview(EntryAction, lawnforge_handoff::EntryFile),
    Files(ToolKind, Vec<ToolFile>, Vec<String>),
    Bank(ToolFile, CompanionSource),
}

async fn files_for_tool(
    snapshot: ArchiveSnapshot,
    source: OpenEntry,
    action: EntryAction,
    catalog: Option<Arc<ResourceCatalog>>,
) -> Result<Opened, String> {
    let mut reader = snapshot.reader();
    let file = match &source {
        OpenEntry::Logical(row) => reader.export_entry(row).await?,
        OpenEntry::Physical(packet, index) => actions::packet_file(packet, *index)?,
    };
    let action = entry::resolve(action, &file.name, file.bytes());
    let kind = match action {
        EntryAction::Archive => return Ok(Opened::Archive),
        EntryAction::Image
        | EntryAction::Text
        | EntryAction::Hex
        | EntryAction::Audio(_)
        | EntryAction::Unknown => {
            return Ok(Opened::Preview(action, file));
        }
        EntryAction::Tool(kind) => kind,
    };
    let mut file = file.into_file();
    if kind == ToolKind::Bnk {
        let location = match &source {
            OpenEntry::Logical(row) => row.locations[0].clone(),
            OpenEntry::Physical(packet, index) => rsb_tool::resources::ResourceLocation {
                packet_index: packet.record.index,
                packet_name: packet.record.info.name.clone(),
                path: packet.files[*index].path.clone(),
            },
        };
        return Ok(Opened::Bank(file, CompanionSource::new(snapshot, location)));
    }
    if kind != ToolKind::Pam {
        return Ok(Opened::Files(kind, vec![file], Vec::new()));
    }
    file.ensure_pam_extension();
    let Some(catalog) = catalog else {
        return Ok(Opened::Files(kind, vec![file], Vec::new()));
    };
    let entry = match &source {
        OpenEntry::Logical(row) => &row.entry,
        OpenEntry::Physical(packet, index) => {
            let path = rsb_tool::resources::normalize_path(&packet.files[*index].path);
            let row = catalog.rows.iter().find(|row| {
                actions::can_extract(row)
                    && row.locations[0].packet_index == packet.record.index
                    && rsb_tool::resources::normalize_path(&row.locations[0].path) == path
            });
            let Some(row) = row else {
                return Ok(Opened::Files(kind, vec![file], Vec::new()));
            };
            &row.entry
        }
    };
    let (files, warnings) = reader
        .pam_with_images(file, entry, &catalog, || false)
        .await?;
    Ok(Opened::Files(kind, files, warnings))
}
