use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use nsh_core::prelude::*;
use rsb_tool::{
    domain::PacketDocument,
    resource_actions::{ResourceReader, ResourceZip, output_path},
    resources::ResourceCatalog,
};
use toolkit_ui::ToolFile;

use crate::rsb_workspace::save_small_file;

pub(super) async fn physical_directory(
    packet: Arc<PacketDocument>,
    path: Vec<String>,
) -> Result<Option<usize>, String> {
    let (count, _) = packet.directory_index.directory_summary(&path);
    if count == 0 {
        return Err("当前位置没有可提取的文件".into());
    }
    #[cfg(target_arch = "wasm32")]
    {
        let mut zip = ResourceZip::memory();
        for (i, (_, file)) in packet
            .directory_index
            .files_below(&packet.files, &path)
            .into_iter()
            .enumerate()
        {
            if i.is_multiple_of(16) {
                timer(std::time::Duration::from_millis(1)).await;
            }
            zip.add(&file.path, &file.data)?;
        }
        let name = format!("{}.zip", packet.record.info.name);
        Ok(save_small_file(&name, Arc::new(zip.into_bytes()?))
            .await?
            .then_some(count))
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let dialog = nsh_core::file_dialog::OpenDialog::folders().title("选择提取目录");
        let Some(root) = pick_paths(dialog)
            .await?
            .and_then(|paths| paths.into_iter().next())
        else {
            return Ok(None);
        };
        blocking(move || extract_physical_to(&root, &packet, &path))
            .await
            .map_err(|error| error.to_string())??;
        Ok(Some(count))
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn extract_physical_to(
    root: &std::path::Path,
    packet: &PacketDocument,
    path: &[String],
) -> Result<(), String> {
    use std::{fs, io::Write};
    let root = fs::canonicalize(root).map_err(|error| error.to_string())?;
    for (_, file) in packet.directory_index.files_below(&packet.files, path) {
        let safe = rsb_tool::resource_actions::safe_path(&file.path, "entry.bin");
        let mut parts = safe.split('/').peekable();
        let mut parent = root.clone();
        while let Some(part) = parts.next() {
            let target = parent.join(part);
            if parts.peek().is_none() {
                let mut temp =
                    tempfile::NamedTempFile::new_in(&parent).map_err(|error| error.to_string())?;
                temp.write_all(&file.data)
                    .map_err(|error| error.to_string())?;
                temp.persist_noclobber(&target)
                    .map_err(|error| format!("无法保存 {}：{}", target.display(), error.error))?;
                break;
            }
            match fs::create_dir(&target) {
                Ok(()) => {}
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error.to_string()),
            }
            parent = fs::canonicalize(&target).map_err(|error| error.to_string())?;
            if !parent.starts_with(&root) || !parent.is_dir() {
                return Err(format!("提取目录超出所选位置：{}", target.display()));
            }
        }
    }
    Ok(())
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod physical_tests {
    use super::*;
    use rsb_tool::editing::{create_empty_packet, repack_packet};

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
    pub(super) fn message(&self) -> String {
        match self {
            Self::Saved {
                resources,
                skipped,
                parts: 0 | 1,
            } => {
                format!("已导出 {resources} 个资源 · 跳过 {skipped} 项")
            }
            Self::Saved {
                resources,
                skipped,
                parts,
            } => {
                format!("已导出 {resources} 个资源 · 跳过 {skipped} 项 · 共 {parts} 个 ZIP")
            }
            Self::Cancelled { parts: 0 } => "已取消导出，未保存文件".into(),
            Self::Cancelled { parts } => format!("已取消导出，已保存前 {parts} 个分卷"),
            Self::Dismissed => "已取消保存".into(),
        }
    }
}

pub(super) async fn selected(
    mut reader: ResourceReader,
    catalog: Arc<ResourceCatalog>,
    indices: Arc<Vec<usize>>,
    display_name: &str,
    stop: Arc<AtomicBool>,
) -> Result<Outcome, String> {
    if let [index] = indices.as_slice() {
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
    let stem = display_name
        .rsplit_once('.')
        .map_or(display_name, |(stem, _)| stem);
    let name = format!("{stem}-resources.zip");
    let batch = Batch {
        reader,
        catalog,
        indices,
        next: 0,
        issues: Vec::new(),
    };
    #[cfg(target_arch = "wasm32")]
    {
        web_zip(batch, &name, &stop).await
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let dialog = nsh_core::file_dialog::SaveDialog::new().file_name(name);
        let Some(path) = pick_save_path(dialog).await? else {
            return Ok(Outcome::Dismissed);
        };
        blocking(move || pollster::block_on(native_zip(batch, &path, &stop)))
            .await
            .map_err(|error| error.to_string())?
    }
}

fn stopped(stop: &AtomicBool) -> bool {
    stop.load(Ordering::Relaxed)
}

struct Batch {
    reader: ResourceReader,
    catalog: Arc<ResourceCatalog>,
    indices: Arc<Vec<usize>>,
    next: usize,
    issues: Vec<String>,
}

impl Batch {
    fn group_by_location(&mut self) {
        // The reader caches one RSG and one decoded atlas. Visit their
        // resources together to avoid reading/decoding the packet again.
        Arc::make_mut(&mut self.indices).sort_unstable_by(|a, b| {
            self.catalog.rows[*a]
                .locations
                .cmp(&self.catalog.rows[*b].locations)
                .then(a.cmp(b))
        });
    }

    async fn next_file(&mut self, stop: &AtomicBool) -> Option<ToolFile> {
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
            let row = &self.catalog.rows[index];
            let file = self.reader.extract(row).await;
            if stopped(stop) {
                return None;
            }
            match file {
                Ok(file) => return Some(file),
                Err(error) => self.issues.push(format!(
                    "{} [{}]：{error}",
                    output_path(row),
                    row.entry.subgroup
                )),
            }
        }
        None
    }

    fn add_report<W: std::io::Write + std::io::Seek>(
        &self,
        zip: &mut ResourceZip<W>,
    ) -> Result<(), String> {
        if !self.issues.is_empty() {
            zip.add("_export-errors.txt", self.issues.join("\n").as_bytes())?;
        }
        Ok(())
    }

    fn empty_error(&self) -> String {
        format!(
            "没有可导出的资源（{} 项未映射或读取失败）",
            self.issues.len()
        )
    }
}

#[cfg(not(target_arch = "wasm32"))]
async fn native_zip(
    mut batch: Batch,
    path: &std::path::Path,
    stop: &AtomicBool,
) -> Result<Outcome, String> {
    let directory = path
        .parent()
        .filter(|dir| !dir.as_os_str().is_empty())
        .unwrap_or(std::path::Path::new("."));
    let mut temp = tempfile::NamedTempFile::new_in(directory).map_err(|error| error.to_string())?;
    let mut zip = ResourceZip::new(std::io::BufWriter::new(temp.as_file_mut()));
    batch.group_by_location();
    while let Some(file) = batch.next_file(stop).await {
        zip.add(&file.name, &file.bytes)?;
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
) -> Result<bool, String> {
    if stopped(stop) {
        return Ok(false);
    }
    temp.persist(path)
        .map(|_| true)
        .map_err(|error| format!("无法保存 {}：{}", path.display(), error.error))
}

#[cfg(target_arch = "wasm32")]
async fn web_zip(mut batch: Batch, name: &str, stop: &AtomicBool) -> Result<Outcome, String> {
    use rsb_tool::resource_actions::MAX_EXPORT_BYTES;

    let mut zip = ResourceZip::memory();
    let mut resources = 0;
    let mut parts = 0;
    batch.group_by_location();
    while let Some(file) = batch.next_file(stop).await {
        let size = file.bytes.len() as u64;
        if size > MAX_EXPORT_BYTES as u64 {
            batch
                .issues
                .push(format!("{}：单个文件超过 512 MiB，已跳过", file.name));
            continue;
        }
        if zip.count > 0 && zip.total_bytes + size > MAX_EXPORT_BYTES as u64 {
            resources += zip.count;
            parts += 1;
            download_part(zip, name, parts)?;
            zip = ResourceZip::memory();
        }
        zip.add(&file.name, &file.bytes)?;
    }
    if stopped(stop) {
        return Ok(Outcome::Cancelled { parts });
    }
    if zip.count == 0 {
        return Err(batch.empty_error());
    }
    resources += zip.count;
    parts += 1;
    batch.add_report(&mut zip)?;
    download_part(zip, name, parts)?;
    Ok(Outcome::Saved {
        resources,
        skipped: batch.issues.len(),
        parts,
    })
}

#[cfg(target_arch = "wasm32")]
fn download_part(
    zip: ResourceZip<std::io::Cursor<Vec<u8>>>,
    name: &str,
    part: usize,
) -> Result<(), String> {
    let name = if part == 1 {
        std::borrow::Cow::Borrowed(name)
    } else {
        let stem = name.strip_suffix(".zip").unwrap_or(name);
        std::borrow::Cow::Owned(format!("{stem}-part{part:02}.zip"))
    };
    crate::browser_files::download(&name, &zip.into_bytes()?)
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use std::io::{Read as _, Write as _};

    #[test]
    fn desktop_zip_streams_extracted_resources_and_reports_skipped_entries() {
        use rsb_tool::{
            catalog::{CatalogData, CatalogInputs},
            editing::{PacketEdits, RemovedPackets},
            processing, resource_actions,
            resources::{self, MappedResource, MappingState, ResourceEntry},
        };
        pollster::block_on(async {
            let archive = Arc::new(
                processing::open_memory(
                    "sample.rsb".into(),
                    include_bytes!("../../../scripts/ui-tests/fixtures/rsb-sort.rsb").to_vec(),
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
                .filter(|(_, row)| resource_actions::can_extract(row))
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
                explanation: "test fixture lacks this file".into(),
                search: String::new(),
            });
            let batch = Batch {
                reader,
                catalog: Arc::new(catalog),
                indices: Arc::new(indices),
                next: 0,
                issues: Vec::new(),
            };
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
