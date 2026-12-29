use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

#[cfg(any(target_arch = "wasm32", test))]
use lawnforge_archive::export::MAX_EXPORT_BYTES;
use nsh_core::prelude::*;
#[cfg(not(target_arch = "wasm32"))]
use rsb_tool::resources::actions::ResourceZip;
#[cfg(target_arch = "wasm32")]
use rsb_tool::web::zip::{ZipClient, ZipDownload};
use rsb_tool::{
    archive::domain::{ArchiveDocument, PacketDocument, RowSelection},
    archive::editing::{self, PacketEdits},
    archive::packet_edit::selected_file_indices,
    processing,
    resources::ResourceCatalog,
    resources::actions::{ResourceExport, ResourceReader, output_path},
};

use super::session::ArchiveSnapshot;
use crate::i18n::{Message, message};
use crate::platform::files::save_small_file;
use std::collections::BTreeSet;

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
        let mut zip = ZipClient::new()?;
        for (_, file) in packet.directory_index.files_below(&packet.files, &path) {
            zip.add(&file.path, &file.data).await?;
        }
        let name = format!("{}.zip", packet.record.info.name);
        download_zip(&name, zip.finish().await?)?;
        Ok(Some(count))
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let Some(root) =
            crate::platform::files::choose_directory(&nsh_core::t!("rsb.extract-location")).await?
        else {
            return Ok(None);
        };
        blocking(move || extract_physical_to(&root, &packet, &path))
            .await
            .map_err(|error| error.to_string())?
            .map_err(Message::resolve)?;
        Ok(Some(count))
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn extract_physical_to(
    root: &std::path::Path,
    packet: &PacketDocument,
    path: &[String],
) -> Result<(), Message> {
    use std::{fs, io::Write};
    let root = fs::canonicalize(root).map_err(|error| error.to_string())?;
    for (_, file) in packet.directory_index.files_below(&packet.files, path) {
        let safe = rsb_tool::resources::actions::safe_path(&file.path, "entry.bin");
        let mut parts = safe.split('/').peekable();
        let mut parent = root.clone();
        while let Some(part) = parts.next() {
            let target = parent.join(part);
            if parts.peek().is_none() {
                let mut temp =
                    tempfile::NamedTempFile::new_in(&parent).map_err(|error| error.to_string())?;
                temp.write_all(&file.data)
                    .map_err(|error| error.to_string())?;
                temp.persist_noclobber(&target).map_err(|error| {
                    message!(
                        "rsb.save-error",
                        path = target.display(),
                        error = error.error
                    )
                })?;
                break;
            }
            match fs::create_dir(&target) {
                Ok(()) => {}
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error.to_string().into()),
            }
            parent = fs::canonicalize(&target).map_err(|error| error.to_string())?;
            if !parent.starts_with(&root) || !parent.is_dir() {
                return Err(message!("rsb.outside", path = target.display()));
            }
        }
    }
    Ok(())
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod physical_tests {
    use super::*;
    use rsb_tool::archive::editing::{create_empty_packet, repack_packet};

    fn packet() -> PacketDocument {
        let empty = create_empty_packet(0, "Review".into(), 4, 0).unwrap();
        repack_packet(
            &empty,
            "Review".into(),
            0,
            vec![rsb_archive::UnpackedFile {
                path: "data/file.txt".into(),
                data: b"archive copy".to_vec(),
                is_part1: false,
                part1_info: None,
            }],
        )
        .unwrap()
    }

    #[test]
    fn physical_zip_reads_unsaved_packet_bytes_and_preserves_original_files() {
        use std::io::Read;
        let archive = rsb_tool::archive::loader::open_memory(
            "sample.rsb".into(),
            include_bytes!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../scripts/ui-tests/fixtures/rsb-sort.rsb"
            ))
            .to_vec(),
        )
        .unwrap();
        let mut snapshot = ArchiveSnapshot::new(archive);
        let original = snapshot.document.read_packet_raw(0).unwrap();
        let mut addition = packet();
        let added = snapshot.document.packets.len();
        addition.record.index = added;
        let changed = editing::record_addition(&mut snapshot.edits, addition);
        let selected = BTreeSet::from([RowSelection::Packet(0), RowSelection::Packet(added)]);
        let request = Batch::physical(&snapshot, None, &selected).unwrap();
        let out = tempfile::tempdir().unwrap();
        let path = out.path().join(&request.name);
        let result =
            pollster::block_on(native_zip(request, &path, &AtomicBool::new(false))).unwrap();
        assert!(matches!(
            result,
            Outcome::Saved {
                resources: 2,
                skipped: 0,
                parts: 1
            }
        ));
        let mut zip = zip::ZipArchive::new(std::fs::File::open(path).unwrap()).unwrap();
        for (name, expected) in [
            (original.0.info.name, original.1.as_slice()),
            ("Review".into(), changed.raw.as_slice()),
        ] {
            let mut bytes = Vec::new();
            zip.by_name(&format!("{name}.rsg"))
                .unwrap()
                .read_to_end(&mut bytes)
                .unwrap();
            assert_eq!(bytes, expected);
        }
    }

    #[test]
    fn selected_directory_keeps_paths_and_does_not_overwrite() {
        let dir = tempfile::tempdir().unwrap();
        let packet = packet();
        let path = vec!["data".to_string()];
        extract_physical_to(dir.path(), &packet, &path).unwrap();
        let file = dir.path().join("data/file.txt");
        assert_eq!(std::fs::read(&file).unwrap(), b"archive copy");
        std::fs::write(&file, b"existing local contents").unwrap();
        assert!(extract_physical_to(dir.path(), &packet, &path).is_err());
        assert_eq!(std::fs::read(&file).unwrap(), b"existing local contents");
    }

    #[cfg(unix)]
    #[test]
    fn selected_directory_cannot_escape_through_a_symlink() {
        let destination = tempfile::tempdir().unwrap();
        let external = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(external.path(), destination.path().join("data")).unwrap();
        assert!(extract_physical_to(destination.path(), &packet(), &["data".into()]).is_err());
        assert!(!external.path().join("file.txt").exists());
    }
}

pub(super) enum Outcome {
    Saved {
        resources: usize,
        skipped: usize,
        parts: usize,
    },
    Cancelled {
        parts: usize,
    },
    Dismissed,
}

impl Outcome {
    pub(super) fn message(&self, physical: bool) -> String {
        match self {
            Self::Saved {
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
            Self::Cancelled { parts: 0 } => nsh_core::t!("rsb.cancelled"),
            Self::Cancelled { parts } => nsh_core::t!("rsb.cancelled-parts", parts = parts),
            Self::Dismissed => nsh_core::t!("rsb.save-cancelled"),
        }
    }
}

fn stopped(stop: &AtomicBool) -> bool {
    stop.load(Ordering::Relaxed)
}

enum Source {
    Resources(Box<ResourceReader>, Arc<ResourceCatalog>),
    Packets(Arc<ArchiveDocument>, PacketEdits),
    Files(Arc<PacketDocument>),
}

impl Source {
    async fn read(&mut self, index: usize) -> Result<ResourceExport, String> {
        match self {
            Self::Resources(reader, catalog) => {
                let row = &catalog.rows[index];
                reader.export_entry(row).await.map_err(|error| {
                    format!("{} [{}]：{error}", output_path(row), row.entry.subgroup)
                })
            }
            Self::Packets(archive, edits) => {
                let record = editing::packet_record(archive, edits, index)
                    .ok_or_else(|| format!("Missing RSG packet #{index}"))?;
                let name = record.info.name;
                #[cfg(target_arch = "wasm32")]
                if record.info.rsg_length as usize > MAX_EXPORT_BYTES {
                    return Err(nsh_core::t!("rsb.skip-rsg", name = name));
                }
                let raw = match edits.get(&index) {
                    Some(edit) => edit.document.raw.clone(),
                    None => Arc::new(
                        processing::packet_raw(archive.clone(), index)
                            .await
                            .map_err(|error| format!("{name}.rsg：{error}"))?,
                    ),
                };
                Ok(ResourceExport::raw_packet(&name, raw))
            }
            Self::Files(packet) => ResourceExport::packet_file(packet.clone(), index),
        }
    }
}

/// One export, with a stable set of rows even if the active filter changes.
/// Only the logical view needs a reader and the full presentation PTX table.
pub(super) struct Batch {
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

    pub(super) fn resources(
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

    pub(super) fn physical(
        snapshot: &ArchiveSnapshot,
        packet: Option<Arc<PacketDocument>>,
        targets: &BTreeSet<RowSelection>,
    ) -> Result<Self, String> {
        if let Some(packet) = packet {
            let files = selected_file_indices(&packet, targets)?;
            if files.is_empty() {
                return Err(nsh_core::t!("rsb.empty-folder"));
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
                        && editing::packet_record(&snapshot.document, &snapshot.edits, *index)
                            .is_some() =>
                {
                    Ok(*index)
                }
                _ => Err(nsh_core::t!("rsb.stale-packet")),
            })
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Self::new(
            Source::Packets(snapshot.document.clone(), snapshot.edits.clone()),
            Arc::new(indices),
            zip_name(&snapshot.document.display_name, "packets"),
        ))
    }

    pub(super) fn is_physical(&self) -> bool {
        !matches!(self.source, Source::Resources(..))
    }

    pub(super) async fn save(mut self, stop: Arc<AtomicBool>) -> Result<Outcome, String> {
        if let Source::Resources(reader, catalog) = &mut self.source
            && let [index] = self.indices.as_slice()
        {
            let result = reader.extract(&catalog.rows[*index]).await;
            if stopped(&stop) {
                return Ok(Outcome::Cancelled { parts: 0 });
            }
            let file = result?;
            return if save_small_file(file.leaf_name(), file.bytes.clone()).await? {
                Ok(Outcome::Saved {
                    resources: 1,
                    skipped: 0,
                    parts: 0,
                })
            } else {
                Ok(Outcome::Dismissed)
            };
        }
        let name = std::mem::take(&mut self.name);
        #[cfg(target_arch = "wasm32")]
        {
            web_zip(self, &name, &stop).await
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let dialog = FileDialog::new().file_name(name);
            let Some(path) = dialog.save_file().await? else {
                return Ok(Outcome::Dismissed);
            };
            blocking(move || pollster::block_on(native_zip(self, &path, &stop)))
                .await
                .map_err(|error| error.to_string())?
                .map_err(Message::resolve)
        }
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

    async fn next_file(&mut self, stop: &AtomicBool) -> Option<ResourceExport> {
        while !stopped(stop) {
            let index = *self.indices.get(self.next)?;
            #[cfg(target_arch = "wasm32")]
            if self.next.is_multiple_of(16) {
                // Cached/invalid rows can finish without an async read. Give
                // the Web event loop time to paint and deliver cancellation.
                timer(std::time::Duration::from_millis(1)).await;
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
                Err(error) => self.issues.push(error),
            }
        }
        None
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn add_report<W: std::io::Write + std::io::Seek>(
        &self,
        zip: &mut ResourceZip<W>,
    ) -> Result<(), String> {
        if !self.issues.is_empty() {
            zip.add("_export-errors.txt", self.issues.join("\n").as_bytes())?;
        }
        Ok(())
    }

    fn empty_error(&self) -> Message {
        if self.is_physical() {
            return self
                .issues
                .first()
                .cloned()
                .map(Message::from)
                .unwrap_or_else(|| message!("archive.nothing-to-extract"));
        }
        message!("rsb.nothing-exported", count = self.issues.len())
    }
}

#[cfg(not(target_arch = "wasm32"))]
async fn native_zip(
    mut batch: Batch,
    path: &std::path::Path,
    stop: &AtomicBool,
) -> Result<Outcome, Message> {
    let directory = path
        .parent()
        .filter(|dir| !dir.as_os_str().is_empty())
        .unwrap_or(std::path::Path::new("."));
    let mut temp = tempfile::NamedTempFile::new_in(directory).map_err(|error| error.to_string())?;
    let mut zip = ResourceZip::new(std::io::BufWriter::new(temp.as_file_mut()));
    batch.group_by_location();
    while let Some(file) = batch.next_file(stop).await {
        zip.add(&file.name, file.bytes())?;
    }
    if stopped(stop) {
        return Ok(Outcome::Cancelled { parts: 0 });
    }
    let resources = zip.count;
    if resources == 0 {
        return Err(batch.empty_error());
    }
    batch.add_report(&mut zip)?;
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

#[cfg(not(target_arch = "wasm32"))]
fn commit_temp(
    temp: tempfile::NamedTempFile,
    path: &std::path::Path,
    stop: &AtomicBool,
) -> Result<bool, Message> {
    if stopped(stop) {
        return Ok(false);
    }
    temp.persist(path)
        .map(|_| true)
        .map_err(|error| message!("rsb.save-error", path = path.display(), error = error.error))
}

#[cfg(target_arch = "wasm32")]
async fn web_zip(mut batch: Batch, name: &str, stop: &AtomicBool) -> Result<Outcome, String> {
    let mut zip = WebPart::new()?;
    let mut resources = 0;
    let mut parts = 0;
    batch.group_by_location();
    while let Some(Some(file)) = stop_or(stop, batch.next_file(stop)).await {
        let bytes = file.bytes();
        if bytes.len() > MAX_EXPORT_BYTES {
            batch
                .issues
                .push(nsh_core::t!("rsb.skip-file", name = file.name));
            continue;
        }
        if starts_new_part(zip.count, zip.bytes, bytes.len()) {
            let count = zip.count;
            if !zip.download(name, parts + 1, stop).await? {
                return Ok(Outcome::Cancelled { parts });
            }
            resources += count;
            parts += 1;
            zip = WebPart::new()?;
        }
        if !zip.add(&file.name, bytes, stop).await? {
            return Ok(Outcome::Cancelled { parts });
        }
    }
    if stopped(stop) {
        return Ok(Outcome::Cancelled { parts });
    }
    if zip.count == 0 {
        return Err(batch.empty_error().resolve());
    }
    resources += zip.count;
    if !batch.issues.is_empty()
        && !zip
            .add(
                "_export-errors.txt",
                batch.issues.join("\n").as_bytes(),
                stop,
            )
            .await?
    {
        return Ok(Outcome::Cancelled { parts });
    }
    if !zip.download(name, parts + 1, stop).await? {
        return Ok(Outcome::Cancelled { parts });
    }
    Ok(Outcome::Saved {
        resources,
        skipped: batch.issues.len(),
        parts: parts + 1,
    })
}

#[cfg(target_arch = "wasm32")]
struct WebPart {
    zip: ZipClient,
    count: usize,
    bytes: usize,
}

#[cfg(target_arch = "wasm32")]
impl WebPart {
    fn new() -> Result<Self, String> {
        Ok(Self {
            zip: ZipClient::new()?,
            count: 0,
            bytes: 0,
        })
    }

    async fn add(&mut self, name: &str, bytes: &[u8], stop: &AtomicBool) -> Result<bool, String> {
        let Some(result) = stop_or(stop, self.zip.add(name, bytes)).await else {
            return Ok(false);
        };
        result?;
        self.count += 1;
        self.bytes += bytes.len();
        Ok(true)
    }

    async fn download(self, name: &str, part: usize, stop: &AtomicBool) -> Result<bool, String> {
        let Some(blob) = stop_or(stop, self.zip.finish()).await else {
            return Ok(false);
        };
        download_zip(&part_name(name, part), blob?)?;
        Ok(true)
    }
}

#[cfg(target_arch = "wasm32")]
fn download_zip(name: &str, zip: ZipDownload) -> Result<(), String> {
    let url = crate::platform::files::web::start_blob_download(name, &zip.blob)?;
    zip.release_after_download(url);
    Ok(())
}

#[cfg(any(target_arch = "wasm32", test))]
fn starts_new_part(entries: usize, size: usize, next_size: usize) -> bool {
    entries != 0 && size.saturating_add(next_size) > MAX_EXPORT_BYTES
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

/// The current part is owned by this operation; dropping it on cancellation
/// releases its worker even if a chunk or the final ZIP is still pending.
#[cfg(target_arch = "wasm32")]
async fn stop_or<T>(stop: &AtomicBool, work: impl std::future::Future<Output = T>) -> Option<T> {
    use futures_util::future::{Either, select};
    use std::{pin::pin, time::Duration};

    if stopped(stop) {
        return None;
    }
    let cancelled = async {
        while !stopped(stop) {
            timer(Duration::from_millis(16)).await;
        }
    };
    match select(pin!(work), pin!(cancelled)).await {
        Either::Left((result, _)) if !stopped(stop) => Some(result),
        _ => None,
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use std::io::{Read as _, Write as _};

    #[test]
    fn browser_parts_split_only_above_the_payload_limit() {
        let limit = 512 * 1024 * 1024;
        assert_eq!(MAX_EXPORT_BYTES, limit);
        assert!(!starts_new_part(0, 0, limit));
        assert!(!starts_new_part(3, limit - 1, 1));
        assert!(!starts_new_part(4, limit, 0));
        assert!(starts_new_part(4, limit, 1));
        assert!(starts_new_part(2, limit - 1, 2));
        assert_eq!(
            part_name("archive-resources.zip", 1),
            "archive-resources.zip"
        );
        assert_eq!(
            part_name("archive-resources.zip", 2),
            "archive-resources-part02.zip"
        );
    }

    #[test]
    fn desktop_zip_streams_extracted_resources_and_reports_skipped_entries() {
        use rsb_tool::{
            archive::editing::{PacketEdits, RemovedPackets},
            processing,
            resources::actions,
            resources::catalog::{CatalogData, CatalogInputs},
            resources::{self, MappedResource, MappingState, ResourceEntry},
        };
        pollster::block_on(async {
            let archive = Arc::new(
                processing::open_memory(
                    "sample.rsb".into(),
                    include_bytes!(concat!(
                        env!("CARGO_MANIFEST_DIR"),
                        "/../scripts/ui-tests/fixtures/rsb-sort.rsb"
                    ))
                    .to_vec(),
                )
                .await
                .unwrap(),
            );
            let edits = PacketEdits::new();
            let removed = RemovedPackets::new();
            let manifest =
                resources::load_manifests(archive.clone(), edits.clone(), removed.clone()).await;
            let files = resources::physical_files(&archive, &edits, &removed);
            let mut catalog = CatalogData::build(
                manifest,
                CatalogInputs {
                    files,
                    sizes: Default::default(),
                },
            )
            .catalog;
            let mut indices: Vec<_> = catalog
                .rows
                .iter()
                .enumerate()
                .filter(|(_, row)| actions::can_extract(row))
                .take(2)
                .map(|(index, _)| index)
                .collect();
            assert_eq!(indices.len(), 2);
            let mut reader = ResourceReader::new(archive, edits, removed);
            let mut expected = Vec::new();
            for &index in &indices {
                expected.push(reader.extract(&catalog.rows[index]).await.unwrap());
            }
            indices.push(catalog.rows.len());
            catalog.rows.push(MappedResource {
                entry: ResourceEntry {
                    id: "MISSING".into(),
                    path: "missing/file".into(),
                    ..Default::default()
                },
                locations: Vec::new(),
                state: MappingState::Missing,
                size: None,
                parent_issue: None,
                search: String::new(),
            });
            let batch = Batch::new(
                Source::Resources(Box::new(reader), Arc::new(catalog)),
                Arc::new(indices),
                "archive-resources.zip".into(),
            );
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("archive-resources.zip");
            let result = native_zip(batch, &path, &AtomicBool::new(false))
                .await
                .unwrap();
            assert!(matches!(
                result,
                Outcome::Saved {
                    resources: 2,
                    skipped: 1,
                    parts: 1
                }
            ));
            let mut zip = zip::ZipArchive::new(std::fs::File::open(path).unwrap()).unwrap();
            assert_eq!(zip.len(), 3);
            for file in expected {
                let mut bytes = Vec::new();
                zip.by_name(&file.name)
                    .unwrap()
                    .read_to_end(&mut bytes)
                    .unwrap();
                assert_eq!(bytes, *file.bytes);
            }
            let mut issues = String::new();
            zip.by_name("_export-errors.txt")
                .unwrap()
                .read_to_string(&mut issues)
                .unwrap();
            assert!(issues.contains("missing/file"));
        });
    }

    #[test]
    fn cancellation_before_commit_preserves_an_existing_download_and_cleans_the_temp() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("resources.zip");
        std::fs::write(&path, b"previous").unwrap();
        let mut temp = tempfile::NamedTempFile::new_in(directory.path()).unwrap();
        temp.write_all(b"new").unwrap();
        let temporary_path = temp.path().to_owned();
        assert!(!commit_temp(temp, &path, &AtomicBool::new(true)).unwrap());
        assert_eq!(std::fs::read(&path).unwrap(), b"previous");
        assert!(!temporary_path.exists());

        let mut temp = tempfile::NamedTempFile::new_in(directory.path()).unwrap();
        temp.write_all(b"new").unwrap();
        assert!(commit_temp(temp, &path, &AtomicBool::new(false)).unwrap());
        assert_eq!(std::fs::read(path).unwrap(), b"new");
    }
}
