//! Host-side RSB export dialogs, downloads and localized feedback.
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use crate::i18n::{Message, message};
use crate::platform::files::save_file;
#[cfg(not(target_arch = "wasm32"))]
use nsh_core::prelude::*;
#[cfg(target_arch = "wasm32")]
use rsb_tool::web::zip::ZipDownload;
use rsb_tool::{
    archive::{domain::PacketDocument, snapshot::ArchiveSnapshot},
    export::{self, Batch, ExportError, Outcome},
};

pub(super) async fn physical_directory(
    packet: Arc<PacketDocument>,
    path: Vec<String>,
) -> Result<Option<usize>, String> {
    let (count, _) = packet.directory_index.directory_summary(&path);
    if count == 0 {
        return Err(nsh_core::t!("rsb.nothing"));
    }
    #[cfg(target_arch = "wasm32")]
    {
        let name = format!("{}.zip", packet.record.info.name);
        download_zip(&name, export::physical_zip(&packet, &path).await?)?;
        Ok(Some(count))
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let Some(root) =
            crate::platform::files::choose_directory(&nsh_core::t!("rsb.extract-location")).await?
        else {
            return Ok(None);
        };
        blocking(move || export::extract_physical_to(&root, &packet, &path))
            .await
            .map_err(|error| error.to_string())?
            .map_err(|error| match error {
                lawnforge_archive::export::DirectoryError::Outside(path) => {
                    nsh_core::t!("rsb.outside", path = path.display())
                }
                error => Message::from(error).resolve(),
            })?;
        Ok(Some(count))
    }
}

pub(super) async fn packet(snapshot: ArchiveSnapshot, index: usize) -> Result<bool, String> {
    match export::packet(snapshot, index)
        .await
        .map_err(|error| Message::from(error).resolve())?
    {
        export::PacketExport::File(file) => {
            let name = file.name.clone();
            save_file(&name, "RSG", &[], file).await
        }
        #[cfg(target_arch = "wasm32")]
        export::PacketExport::Slice { name, blob } => {
            crate::platform::files::web::download_blob(&name, &blob).map(|()| true)
        }
    }
}

impl From<ExportError> for Message {
    fn from(error: ExportError) -> Self {
        match error {
            #[cfg(target_arch = "wasm32")]
            ExportError::OutsideFile => message!("rsb.outside-file"),
            ExportError::EmptyFolder => message!("rsb.empty-folder"),
            ExportError::StalePacket => message!("rsb.stale-packet"),
            ExportError::NothingToExtract => message!("archive.nothing-to-extract"),
            ExportError::NothingExported(count) => message!("rsb.nothing-exported", count = count),
            #[cfg(not(target_arch = "wasm32"))]
            ExportError::Save(path, error) => {
                message!("rsb.save-error", path = path.display(), error = error)
            }
            ExportError::Detail(detail) => Message::Detail(detail),
        }
    }
}

pub(super) fn message(result: &Outcome, physical: bool) -> String {
    match result {
        Outcome::Saved {
            resources,
            skipped,
            parts,
        } => {
            let mut message = if physical {
                nsh_core::t!("rsb.extracted", resources = resources)
            } else {
                nsh_core::t!("rsb.exported", resources = resources)
            };
            if !physical || *skipped > 0 {
                message.push_str(&nsh_core::t!("rsb.skipped", skipped = skipped));
            }
            if *parts > 1 {
                message.push_str(&nsh_core::t!("rsb.zip-count", parts = parts));
            }
            message
        }
        Outcome::Cancelled { parts: 0 } => nsh_core::t!("rsb.cancelled"),
        Outcome::Cancelled { parts } => nsh_core::t!("rsb.cancelled-parts", parts = parts),
    }
}

/// A dismissed dialog has no export outcome. Cancellation of an active job
/// carries the number of ZIP parts already handed to the browser.
pub(super) async fn save(
    mut batch: Batch,
    stop: Arc<AtomicBool>,
) -> Result<Option<Outcome>, String> {
    let single = batch.single_resource().await;
    if stop.load(Ordering::Relaxed) {
        return Ok(Some(Outcome::Cancelled { parts: 0 }));
    }
    if let Some(file) = single? {
        let name = file.leaf_name().to_owned();
        let saved = save_file(&name, "RSB", &[], file).await?;
        return Ok(saved.then_some(Outcome::Saved {
            resources: 1,
            skipped: 0,
            parts: 0,
        }));
    }
    #[cfg(target_arch = "wasm32")]
    let result = export::web_zip(batch, &stop, download_zip, describe_issue).await;
    #[cfg(not(target_arch = "wasm32"))]
    let result = {
        let dialog = FileDialog::new().file_name(batch.name().to_owned());
        let Some(path) = dialog.save_file().await? else {
            return Ok(None);
        };
        blocking(move || pollster::block_on(export::native_zip(batch, &path, &stop)))
            .await
            .map_err(|error| error.to_string())?
    };
    result
        .map(Some)
        .map_err(|error| Message::from(error).resolve())
}

#[cfg(target_arch = "wasm32")]
fn describe_issue(issue: export::Issue) -> String {
    match issue {
        export::Issue::Detail(detail) => detail,
        export::Issue::LargePacket(name) => nsh_core::t!("rsb.skip-rsg", name = name),
        export::Issue::LargeFile(name) => nsh_core::t!("rsb.skip-file", name = name),
    }
}

#[cfg(target_arch = "wasm32")]
fn download_zip(name: &str, zip: ZipDownload) -> Result<(), String> {
    let url = crate::platform::files::web::start_blob_download(name, &zip.blob)?;
    zip.release_after_download(url);
    Ok(())
}
