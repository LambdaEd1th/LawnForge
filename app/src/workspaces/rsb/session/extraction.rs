//! Extract archive entries and resources, including cancellable ZIP exports.

use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use nsh_core::prelude::*;
use rsb_tool::{
    archive::domain::{PacketDocument, RowSelection},
    export::{Batch, Outcome},
    resources::actions::packet_file,
};

use super::super::export;
use super::{CatalogView, RsbTab, Scan, archive_log};
use crate::file_io::Tone;
use crate::platform::files::save_file;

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
            .with_untracked(|data| Batch::resources(data, ready.catalog.clone(), indices));
        self.run_export(request);
    }

    fn run_export(self, request: Batch) {
        let physical = request.is_physical();
        let log = move |tone, resources, entries| {
            archive_log(tone, if physical { entries } else { resources });
        };
        let stop = Arc::new(AtomicBool::new(false));
        self.export_cancel.set(Some(stop.clone()));
        self.task(async move {
            let result = export::save(request, stop).await;
            if self.owner.is_live() {
                batch(|| {
                    self.export_cancel.set(None);
                    self.operation.set(None);
                    match result {
                        Ok(None) => self.status(nsh_core::t!("rsb.save-cancelled"), false),
                        Ok(Some(result)) => {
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
                                Outcome::Cancelled { parts: 0 } => {}
                            }
                            self.status(export::message(&result, physical), false);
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

    fn export_packet(self, index: usize) {
        if !self.begin(nsh_core::t!("rsb.extracting-rsg")) {
            return;
        }
        let snapshot = self.data.get_untracked();
        self.task(async move {
            let result = export::packet(snapshot, index).await;
            if self.owner.is_live() {
                self.finish_export(
                    result,
                    "Extracted RSG packet",
                    "Could not extract RSG packet",
                );
            }
        });
    }

    fn export_file(self, name: String, packet: Arc<PacketDocument>, index: usize) {
        if !self.begin(nsh_core::t!("rsb.extracting-file")) {
            return;
        }
        self.task(async move {
            let result = match packet_file(&packet, index) {
                Ok(file) => save_file(&name, "RSG", &[], file).await,
                Err(error) => Err(error),
            };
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
                        Batch::physical(data, self.packet.get_untracked(), &selection.targets)
                    })
                });
                match request {
                    Ok(request) if self.begin(nsh_core::t!("rsb.extracting-items")) => {
                        self.run_export(request)
                    }
                    Ok(_) => {}
                    Err(error) => self.status(crate::i18n::Message::from(error).resolve(), true),
                }
            }
            return;
        };
        match selection {
            RowSelection::Packet(index) => self.export_packet(index),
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
