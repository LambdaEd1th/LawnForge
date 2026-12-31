use super::{Batch, ExportError, Issue, Outcome, PacketDocument, stopped};
use crate::resources::actions::ResourceZip;
use lawnforge_archive::export::{
    Directory, DirectoryError, DirectoryLinks, ExistingFile, safe_path,
};
use std::{path::Path, sync::atomic::AtomicBool};

pub fn extract_physical_to(
    root: &Path,
    packet: &PacketDocument,
    path: &[String],
) -> Result<(), DirectoryError> {
    let output = Directory::open(root, ExistingFile::Refuse, DirectoryLinks::WithinRoot)?;
    for (_, file) in packet.directory_index.files_below(&packet.files, path) {
        let safe = safe_path(&file.path, "entry.bin");
        output.write(Path::new(&safe), &file.data)?;
    }
    Ok(())
}

pub async fn native_zip(
    mut batch: Batch,
    path: &Path,
    stop: &AtomicBool,
) -> Result<Outcome, ExportError> {
    let directory = path
        .parent()
        .filter(|dir| !dir.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut temp = tempfile::NamedTempFile::new_in(directory).map_err(|error| error.to_string())?;
    let mut zip = ResourceZip::new(std::io::BufWriter::new(temp.as_file_mut()));
    batch.group_by_location();
    while let Some(file) = batch.next_file(stop, |Issue::Detail(detail)| detail).await {
        zip.add(&file.name, file.bytes())?;
    }
    if stopped(stop) {
        return Ok(Outcome::Cancelled { parts: 0 });
    }
    let resources = zip.count;
    if resources == 0 {
        return Err(batch.empty_error());
    }
    if !batch.issues.is_empty() {
        zip.add("_export-errors.txt", batch.issues.join("\n").as_bytes())?;
    }
    use std::io::Write as _;
    zip.finish()?.flush().map_err(|error| error.to_string())?;
    temp.as_file()
        .sync_all()
        .map_err(|error| error.to_string())?;
    if !commit_temp(temp, path, stop)? {
        return Ok(Outcome::Cancelled { parts: 0 });
    }
    Ok(Outcome::Saved {
        resources,
        skipped: batch.issues.len(),
        parts: 1,
    })
}

pub(super) fn commit_temp(
    temp: tempfile::NamedTempFile,
    path: &Path,
    stop: &AtomicBool,
) -> Result<bool, ExportError> {
    if stopped(stop) {
        return Ok(false);
    }
    temp.persist(path)
        .map(|_| true)
        .map_err(|error| ExportError::Save(path.into(), error.error))
}
