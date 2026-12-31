//! One stable selection per operation. The host owns dialogs, cancellation
//! controls, localized diagnostics and browser downloads.
use std::{
    collections::BTreeSet,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use crate::{
    archive::{
        domain::{ArchiveDocument, PacketDocument, RowSelection},
        editing::{self, PacketEdits},
        packet_edit::selected_file_indices,
        snapshot::ArchiveSnapshot,
    },
    processing,
    resources::{
        ResourceCatalog,
        actions::{ResourceFile, ResourceReader, output_path, packet_file},
    },
};
use lawnforge_handoff::EntryFile;

#[cfg(not(target_arch = "wasm32"))]
mod native;
#[cfg(not(target_arch = "wasm32"))]
pub use native::{extract_physical_to, native_zip};
#[cfg(target_arch = "wasm32")]
mod web;
#[cfg(target_arch = "wasm32")]
pub use web::{physical_zip, web_zip};
#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;

#[derive(Debug)]
pub enum ExportError {
    #[cfg(target_arch = "wasm32")]
    OutsideFile,
    EmptyFolder,
    StalePacket,
    NothingToExtract,
    NothingExported(usize),
    #[cfg(not(target_arch = "wasm32"))]
    Save(std::path::PathBuf, std::io::Error),
    Detail(String),
}

impl From<String> for ExportError {
    fn from(detail: String) -> Self {
        Self::Detail(detail)
    }
}

#[derive(Debug)]
pub enum Outcome {
    Saved {
        resources: usize,
        skipped: usize,
        parts: usize,
    },
    Cancelled {
        parts: usize,
    },
}

/// The browser supplies localized text for entries too large to process.
#[derive(Debug)]
pub enum Issue {
    Detail(String),
    #[cfg(target_arch = "wasm32")]
    LargePacket(String),
    #[cfg(target_arch = "wasm32")]
    LargeFile(String),
}

impl From<String> for Issue {
    fn from(detail: String) -> Self {
        Self::Detail(detail)
    }
}

fn stopped(stop: &AtomicBool) -> bool {
    stop.load(Ordering::Relaxed)
}

pub enum PacketExport {
    File(EntryFile),
    #[cfg(target_arch = "wasm32")]
    Slice {
        name: String,
        blob: web_sys::Blob,
    },
}

fn packet_name(name: &str) -> String {
    format!(
        "{}.rsg",
        lawnforge_archive::export::safe_path(name, "packet")
    )
}

async fn packet_bytes(
    archive: &Arc<ArchiveDocument>,
    edits: &PacketEdits,
    index: usize,
) -> Result<Arc<Vec<u8>>, String> {
    match edits.get(&index) {
        Some(edit) => Ok(edit.document.raw.clone()),
        None => processing::packet_raw(archive.clone(), index)
            .await
            .map(Arc::new),
    }
}

/// Prefer unsaved edits. For an untouched browser file, hand a bounded
/// slice to the download API without loading the whole packet into Wasm.
pub async fn packet(snapshot: ArchiveSnapshot, index: usize) -> Result<PacketExport, ExportError> {
    let record = editing::packet_record_ref(&snapshot.document, &snapshot.edits, index)
        .filter(|_| !snapshot.removed.contains(&index))
        .ok_or(ExportError::StalePacket)?;
    let name = packet_name(&record.info.name);
    #[cfg(target_arch = "wasm32")]
    if !snapshot.edits.contains_key(&index)
        && let Some(file) = snapshot.document.browser_file()
    {
        let start = u64::from(record.info.rsg_offset);
        let end = start + u64::from(record.info.rsg_length);
        if end > snapshot.document.byte_len {
            return Err(ExportError::OutsideFile);
        }
        let blob = file
            .slice_with_f64_and_f64(start as f64, end as f64)
            .map_err(lawnforge_worker::js_error_string)?;
        return Ok(PacketExport::Slice { name, blob });
    }
    let bytes = packet_bytes(&snapshot.document, &snapshot.edits, index).await?;
    Ok(PacketExport::File(ResourceFile { name, bytes }.into()))
}

enum Source {
    Resources(Box<ResourceReader>, Arc<ResourceCatalog>),
    Packets(Arc<ArchiveDocument>, PacketEdits),
    Files(Arc<PacketDocument>),
}

impl Source {
    async fn read(&mut self, index: usize) -> Result<EntryFile, Issue> {
        match self {
            Self::Resources(reader, catalog) => {
                let row = &catalog.rows[index];
                reader.export_entry(row).await.map_err(|error| {
                    Issue::Detail(format!(
                        "{} [{}]：{error}",
                        output_path(row),
                        row.entry.subgroup
                    ))
                })
            }
            Self::Packets(archive, edits) => {
                let record = editing::packet_record(archive, edits, index)
                    .ok_or_else(|| format!("Missing RSG packet #{index}"))?;
                let name = record.info.name;
                #[cfg(target_arch = "wasm32")]
                if record.info.rsg_length as usize > lawnforge_archive::export::MAX_EXPORT_BYTES {
                    return Err(Issue::LargePacket(name));
                }
                let bytes = packet_bytes(archive, edits, index)
                    .await
                    .map_err(|error| format!("{name}.rsg：{error}"))?;
                Ok(ResourceFile {
                    name: packet_name(&name),
                    bytes,
                }
                .into())
            }
            Self::Files(packet) => packet_file(packet, index).map_err(Issue::from),
        }
    }
}

/// One export, with a stable set of rows even if the active filter changes.
/// Only the logical view needs a reader and the full presentation PTX table.
pub struct Batch {
    source: Source,
    name: String,
    indices: Arc<Vec<usize>>,
    next: usize,
    issues: Vec<String>,
}

fn zip_name(display_name: &str, suffix: &str) -> String {
    let stem = display_name
        .rsplit_once('.')
        .map_or(display_name, |(stem, _)| stem);
    format!("{stem}-{suffix}.zip")
}

impl Batch {
    fn new(source: Source, indices: Arc<Vec<usize>>, name: String) -> Self {
        Self {
            source,
            indices,
            name,
            next: 0,
            issues: Vec::new(),
        }
    }

    pub fn resources(
        snapshot: &ArchiveSnapshot,
        catalog: Arc<ResourceCatalog>,
        indices: Arc<Vec<usize>>,
    ) -> Self {
        Self::new(
            Source::Resources(Box::new(snapshot.reader()), catalog),
            indices,
            zip_name(&snapshot.document.display_name, "resources"),
        )
    }

    pub fn physical(
        snapshot: &ArchiveSnapshot,
        packet: Option<Arc<PacketDocument>>,
        targets: &BTreeSet<RowSelection>,
    ) -> Result<Self, ExportError> {
        if let Some(packet) = packet {
            let files = selected_file_indices(&packet, targets)?;
            if files.is_empty() {
                return Err(ExportError::EmptyFolder);
            }
            let name = format!("{}-files.zip", packet.record.info.name);
            return Ok(Self::new(
                Source::Files(packet),
                Arc::new(files.into_iter().collect()),
                name,
            ));
        }
        let indices = targets
            .iter()
            .map(|key| match key {
                RowSelection::Packet(index)
                    if !snapshot.removed.contains(index)
                        && editing::packet_record_ref(
                            &snapshot.document,
                            &snapshot.edits,
                            *index,
                        )
                        .is_some() =>
                {
                    Ok(*index)
                }
                _ => Err(ExportError::StalePacket),
            })
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Self::new(
            Source::Packets(snapshot.document.clone(), snapshot.edits.clone()),
            Arc::new(indices),
            zip_name(&snapshot.document.display_name, "packets"),
        ))
    }

    pub fn is_physical(&self) -> bool {
        !matches!(self.source, Source::Resources(..))
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    /// A single logical resource uses the normal file save dialog. Physical
    /// selections and batches use the ZIP path.
    pub async fn single_resource(&mut self) -> Result<Option<EntryFile>, String> {
        if let Source::Resources(reader, catalog) = &mut self.source
            && let [index] = self.indices.as_slice()
        {
            return reader.export_entry(&catalog.rows[*index]).await.map(Some);
        }
        Ok(None)
    }

    fn group_by_location(&mut self) {
        // The logical reader caches a packet and a decoded atlas. Physical
        // selections already arrive in packet/file order.
        if let Source::Resources(_, catalog) = &self.source {
            Arc::make_mut(&mut self.indices).sort_unstable_by(|a, b| {
                catalog.rows[*a]
                    .locations
                    .cmp(&catalog.rows[*b].locations)
                    .then(a.cmp(b))
            });
        }
    }

    async fn next_file(
        &mut self,
        stop: &AtomicBool,
        describe: fn(Issue) -> String,
    ) -> Option<EntryFile> {
        while !stopped(stop) {
            let index = *self.indices.get(self.next)?;
            #[cfg(target_arch = "wasm32")]
            if self.next.is_multiple_of(16) {
                // Cached/invalid rows can finish without an async read. Give
                // the Web event loop time to paint and deliver cancellation.
                gloo_timers::future::TimeoutFuture::new(1).await;
                if stopped(stop) {
                    return None;
                }
            }
            self.next += 1;
            let file = self.source.read(index).await;
            if stopped(stop) {
                return None;
            }
            match file {
                Ok(file) => return Some(file),
                Err(error) => self.issues.push(describe(error)),
            }
        }
        None
    }

    fn empty_error(self) -> ExportError {
        if self.is_physical() {
            return self
                .issues
                .into_iter()
                .next()
                .map(ExportError::Detail)
                .unwrap_or(ExportError::NothingToExtract);
        }
        ExportError::NothingExported(self.issues.len())
    }
}

#[cfg(any(target_arch = "wasm32", test))]
fn starts_new_part(entries: usize, size: usize, next_size: usize) -> bool {
    entries != 0 && lawnforge_archive::export::exceeds_limit(size, next_size)
}

#[cfg(any(target_arch = "wasm32", test))]
fn part_name(name: &str, part: usize) -> std::borrow::Cow<'_, str> {
    if part == 1 {
        std::borrow::Cow::Borrowed(name)
    } else {
        let stem = name.strip_suffix(".zip").unwrap_or(name);
        std::borrow::Cow::Owned(format!("{stem}-part{part:02}.zip"))
    }
}
