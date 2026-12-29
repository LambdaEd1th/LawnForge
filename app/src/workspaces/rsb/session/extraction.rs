//! Extract archive entries and resources, including cancellable ZIP exports.

use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use nsh_core::prelude::*;
use rsb_tool::{
    archive::domain::{PacketDocument, RowSelection},
    archive::editing,
    processing,
    resources::actions,
};

use super::super::export;
use super::{CatalogView, RsbTab, Scan, archive_log, save_small_file};
use crate::file_io::Tone;

impl RsbTab {
    pub(in crate::workspaces::rsb) fn export_selected(
        self,
        ready: &Arc<CatalogView>,
        indices: Arc<Vec<usize>>,
    ) {
        if indices.is_empty()
            || !self.scan.with_untracked(
                |scan| matches!(scan, Scan::Ready(current) if Arc::ptr_eq(ready, current)),
            )
            || !self.begin(nsh_core::t!("rsb.exporting"))
        {
            return;
        }
        let request = self
            .data
            .with_untracked(|data| export::Batch::resources(data, ready.catalog.clone(), indices));
        self.run_export(request);
    }

    fn run_export(self, request: export::Batch) {
        let physical = request.is_physical();
        let log = move |tone, resources, entries| {
            archive_log(tone, if physical { entries } else { resources });
        };
        let stop = Arc::new(AtomicBool::new(false));
        self.export_cancel.set(Some(stop.clone()));
        self.task(async move {
            let result = request.save(stop).await;
            if self.owner.is_live() {
                batch(|| {
                    self.export_cancel.set(None);
                    self.operation.set(None);
                    match result {
                        Ok(result) => {
                            use export::Outcome;
                            match result {
                                Outcome::Saved { skipped: 0, .. } => log(
                                    Tone::Normal,
                                    "Exported selected resources",
                                    "Extracted selected archive entries",
                                ),
                                Outcome::Saved { .. } => log(
                                    Tone::Warning,
                                    "Exported resources with skipped entries",
                                    "Extracted archive entries with skipped items",
                                ),
                                Outcome::Cancelled { parts: 1.. } => log(
                                    Tone::Warning,
                                    "Cancelled resource export after saving some ZIP parts",
                                    "Cancelled archive extraction after saving some ZIP parts",
                                ),
                                Outcome::Cancelled { parts: 0 } | Outcome::Dismissed => {}
                            }
                            self.status(result.message(physical), false);
                        }
                        Err(error) => {
                            log(
                                Tone::Error,
                                "Could not export selected resources",
                                "Could not extract selected archive entries",
                            );
                            self.status(nsh_core::t!("rsb.export-error", error = error), true);
                        }
                    }
                });
            }
        });
    }

    pub(in crate::workspaces::rsb) fn cancel_export(self) {
        if self.stop_export() {
            self.operation.set(Some(nsh_core::t!("rsb.cancelling")));
        }
    }

    pub(super) fn stop_export(self) -> bool {
        self.export_cancel.with_untracked(|stop| {
            stop.as_deref().is_some_and(|flag| {
                flag.store(true, Ordering::Relaxed);
                true
            })
        })
    }

    pub(in crate::workspaces::rsb) fn export_packet(self, index: usize, name: String) {
        if !self.begin(nsh_core::t!("rsb.extracting-rsg")) {
            return;
        }
        let snapshot = self.data.get_untracked();
        let name = format!("{}.rsg", actions::safe_path(&name, "packet"));
        self.task(async move {
            let result = async {
                if let Some(edit) = snapshot.edits.get(&index) {
                    return save_small_file(&name, edit.document.raw.clone()).await;
                }
                #[cfg(target_arch = "wasm32")]
                if let Some(file) = snapshot.document.browser_file()
                    && let Some(record) = snapshot.document.packets.get(index)
                {
                    let start = u64::from(record.info.rsg_offset);
                    let end = start + u64::from(record.info.rsg_length);
                    if end > snapshot.document.byte_len {
                        return Err(nsh_core::t!("rsb.outside-file"));
                    }
                    let part = file
                        .slice_with_f64_and_f64(start as f64, end as f64)
                        .map_err(crate::platform::js_error)?;
                    return crate::platform::files::web::download_blob(&name, &part).map(|()| true);
                }
                let bytes = processing::packet_raw(snapshot.document, index).await?;
                save_small_file(&name, Arc::new(bytes)).await
            }
            .await;
            if self.owner.is_live() {
                self.finish_export(
                    result,
                    "Extracted RSG packet",
                    "Could not extract RSG packet",
                );
            }
        });
    }

    pub(in crate::workspaces::rsb) fn export_file(
        self,
        name: String,
        packet: Arc<PacketDocument>,
        index: usize,
    ) {
        if !self.begin(nsh_core::t!("rsb.extracting-file")) {
            return;
        }
        self.task(async move {
            let result = save_small_file(&name, Arc::new(packet.files[index].data.clone())).await;
            if self.owner.is_live() {
                self.finish_export(
                    result,
                    "Extracted file from RSG",
                    "Could not extract file from RSG",
                );
            }
        });
    }

    pub(in crate::workspaces::rsb) fn extract_physical_selection(self) {
        if self.busy() {
            return;
        }
        let Some(selection) = self.single_file_target() else {
            if self.multiple_file_targets() {
                let request = self.file_selection.with_untracked(|selection| {
                    self.data.with_untracked(|data| {
                        export::Batch::physical(
                            data,
                            self.packet.get_untracked(),
                            &selection.targets,
                        )
                    })
                });
                match request {
                    Ok(request) if self.begin(nsh_core::t!("rsb.extracting-items")) => {
                        self.run_export(request)
                    }
                    Ok(_) => {}
                    Err(error) => self.status(error, true),
                }
            }
            return;
        };
        match selection {
            RowSelection::Packet(index) => {
                if let Some(record) = self.data.with_untracked(|data| {
                    editing::packet_record(&data.document, &data.edits, index)
                }) {
                    self.export_packet(index, record.info.name);
                }
            }
            RowSelection::File(index) => {
                if let Some(packet) = self.packet.get_untracked()
                    && let Some(file) = packet.files.get(index)
                {
                    let name = file
                        .path
                        .rsplit(['/', '\\'])
                        .next()
                        .unwrap_or(&file.path)
                        .to_string();
                    self.export_file(name, packet, index);
                }
            }
            RowSelection::Directory(path) => {
                if let Some(packet) = self.packet.get_untracked()
                    && self.begin(nsh_core::t!("rsb.extracting-folder"))
                {
                    self.task(async move {
                        let result = export::physical_directory(packet, path).await;
                        if self.owner.is_live() {
                            self.operation.set(None);
                            match result {
                                Ok(Some(count)) => {
                                    archive_log(Tone::Normal, "Extracted directory from RSG");
                                    self.status(
                                        nsh_core::t!("rsb.extracted-files", count = count),
                                        false,
                                    )
                                }
                                Ok(None) => {}
                                Err(error) => {
                                    archive_log(
                                        Tone::Error,
                                        "Could not extract directory from RSG",
                                    );
                                    self.status(
                                        nsh_core::t!("archive.extract-failed", error = error),
                                        true,
                                    );
                                }
                            }
                        }
                    });
                }
            }
        }
    }

    pub(super) fn finish_export(
        self,
        result: Result<bool, String>,
        success: &'static str,
        failure: &'static str,
    ) {
        batch(|| {
            self.operation.set(None);
            match result {
                Ok(true) => {
                    archive_log(Tone::Normal, success);
                    self.status(nsh_core::t!("studio-rsb-exported"), false);
                }
                Ok(false) => {}
                Err(error) => {
                    archive_log(Tone::Error, failure);
                    self.status(error, true);
                }
            }
        });
    }
}
