//! Resource catalog scanning, navigation, editing, and cross-tool handoff.

use std::sync::Arc;

use lawnforge_handoff::{ToolFile, ToolKind};
use nsh_core::prelude::*;
use rsb_tool::{
    resource_actions,
    resource_browser::{BrowserSelection, BrowserTarget, NavigationHistory},
    resource_edit::{self, ResourceDraft, ResourceEditMode},
    resources::{MappedResource, MappingState, ResourceCatalog, ResourceEntry},
};

use super::super::catalog;
use super::{
    ArchiveSnapshot, CatalogView, MAX_PICKED_BYTES, RsbTab, Scan, archive_log, pick_one_file,
};
use crate::{app_logs::push_application_log, file_io::Tone, open_in_tool::OpenInTool};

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
            self.close_preview();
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
                        self.selection.update(|selection| {
                            let target = BrowserTarget::Resource(index);
                            selection.targets.insert(target.clone());
                            selection.focused = Some(target);
                        });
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
        if !self.can_import() || !self.begin("正在导入资源清单…") {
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
                            format!(
                                "已导入 {} · {} 个资源，仅用于映射",
                                import.name, import.count
                            ),
                            false,
                        );
                        self.refresh_prepared(selection, import.prepared);
                    }
                    Ok(None) => {}
                    // A failed import never mutates the existing catalog or the archive.
                    Err(error) => {
                        archive_log(Tone::Error, "Could not import resource manifest");
                        self.status(format!("导入失败：{error}"), true);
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
        let Some(BrowserTarget::Resource(index)) = self.selection.with(|sel| sel.focused.clone())
        else {
            return None;
        };
        self.scan.with(|scan| match scan {
            Scan::Ready(view) => view.catalog.rows.get(index).cloned(),
            _ => None,
        })
    }

    pub(in crate::workspaces::rsb) fn open_resource(self, row: MappedResource) {
        if !resource_actions::can_extract(&row) {
            return;
        }
        let explicit = self
            .open_as
            .with_untracked(|mode| OpenInTool::destination(mode));
        if explicit.is_none() && resource_actions::can_preview(&row) {
            self.preview_row(row);
            return;
        }
        let Some(kind) = explicit.or_else(|| resource_actions::tool_kind(&row)) else {
            self.status(
                "没有可用的对应工具。请从“打开方式”选择工具，或导出原始文件。",
                true,
            );
            archive_log(
                Tone::Warning,
                "No compatible tool for the selected resource",
            );
            return;
        };
        let Scan::Ready(ready) = self.scan.get_untracked() else {
            return;
        };
        if !self.begin(if kind == ToolKind::Pam {
            "正在读取 PAM 并收集引用的图集子图…"
        } else {
            "正在读取资源…"
        }) {
            return;
        }
        let snapshot = self.data.get_untracked();
        self.task(async move {
            let job = files_for_tool(snapshot, row, kind, ready.catalog.clone());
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
                    Ok((files, warnings)) => {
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
                            format!(
                                "发送到 {} · {} 个附带图片 · {} 条提示",
                                kind.label(),
                                files.len().saturating_sub(1),
                                warnings.len(),
                            ),
                            false,
                        );
                        self.handoff.enqueue(kind, files);
                    }
                    Err(error) => {
                        archive_log(Tone::Error, "Could not read resource for another tool");
                        self.status(format!("打开失败：{error}"), true);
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
        if !self.begin("正在读取内容文件…") {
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
        if !self.begin("正在应用修改…") {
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
            let apply = resource_edit::apply(
                snapshot.document.clone(),
                snapshot.edits,
                snapshot.removed,
                snapshot.ptx,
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
                            data.ptx = commit.ptx;
                        });
                        self.packet.set(None);
                        self.invalidate_file_preview();
                        self.file_selection.set(None);
                        self.cancel_draft();
                        self.refresh(selection);
                        archive_log(Tone::Normal, "Edited resource; archive is not saved");
                        self.status(commit.message, false);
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

async fn files_for_tool(
    snapshot: ArchiveSnapshot,
    row: MappedResource,
    kind: ToolKind,
    catalog: Arc<ResourceCatalog>,
) -> Result<(Vec<ToolFile>, Vec<String>), String> {
    let mut reader = snapshot.reader();
    if kind == ToolKind::Pam {
        reader.pam_files(&row, &catalog, || false).await
    } else {
        let file = reader.extract(&row).await?;
        Ok((vec![file], Vec::new()))
    }
}
