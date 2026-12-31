//! Save original file ranges and already packed edits using the codec's layout.
//! Only the index and packet descriptors travel to the Web planning worker.
#[cfg(any(test, target_arch = "wasm32"))]
use rsb_archive::RsbPacketSource as PacketSource;
use rsb_archive::RsbPlanEdit;
#[cfg(not(target_arch = "wasm32"))]
use rsb_archive::RsbSavePlan;
#[cfg(not(target_arch = "wasm32"))]
use std::io::Cursor;
use std::sync::Arc;

#[derive(Clone, Default)]
pub struct SaveEdit {
    pub layout: RsbPlanEdit,
    pub packed: Vec<Arc<Vec<u8>>>,
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use rsb_archive::RsbArchiveEdit;

    fn prepared(edit: &RsbArchiveEdit) -> SaveEdit {
        let (layout, bytes) = edit.prepare().unwrap();
        SaveEdit {
            layout,
            packed: bytes.into_iter().map(Arc::new).collect(),
        }
    }

    #[test]
    fn composed_save_matches_full_rebuild_for_edits_and_structural_changes() {
        let source = crate::edit_fixture::bytes();
        let archive =
            crate::archive::loader::open_memory("test.rsb".into(), source.clone()).unwrap();
        let edit = rsb_archive::RsgPacketEdit {
            packet_index: 2,
            original_paths: vec!["data/config.txt".into()],
            name: "RENAMED".into(),
            version: 4,
            compression_flags: 2,
            files: vec![crate::edit_fixture::file(
                "data/new.txt",
                b"changed".to_vec(),
            )],
        };
        let addition = rsb_archive::RsgPacketAddition {
            name: "ADDED".into(),
            version: 4,
            compression_flags: 3,
            files: vec![crate::edit_fixture::file(
                "data/added.txt",
                b"added".to_vec(),
            )],
            group: None,
        };
        for change in [
            RsbArchiveEdit::default(),
            RsbArchiveEdit {
                packets: vec![edit.clone()],
                ..Default::default()
            },
            RsbArchiveEdit {
                removed_packets: vec![0],
                added_packets: vec![addition],
                packets: vec![edit],
                ..Default::default()
            },
        ] {
            let expected = rsb_archive::rebuild_rsb(&source, &change).unwrap();
            let actual = rebuild_native(&archive, &prepared(&change)).unwrap();
            let differences = actual
                .iter()
                .zip(&expected)
                .enumerate()
                .filter(|(_, (a, b))| a != b)
                .map(|(i, (a, b))| (i, *a, *b))
                .take(20)
                .collect::<Vec<_>>();
            assert!(
                actual == expected,
                "length {} / {}, first differences {differences:?}",
                actual.len(),
                expected.len()
            );
        }
    }

    #[test]
    fn large_unchanged_packet_is_a_range_not_an_allocation() {
        let archive = crate::edit_fixture::archive();
        let mut metadata = archive.metadata_bytes().unwrap();
        let last = archive.packets.last().unwrap();
        let length = 1_073_741_824_u64;
        let offset = archive.header.rsg_info_begin_offset as usize
            + last.index * archive.header.rsg_info_each_length as usize
            + 132;
        metadata[offset..offset + 4].copy_from_slice(&(length as u32).to_le_bytes());
        let plan = RsbSavePlan::build(metadata, u32::MAX.into(), &Default::default()).unwrap();
        assert!(plan.byte_len > length);
        assert!(plan.metadata.len() < 1024 * 1024);
        assert!(matches!(
            plan.packets.last(),
            Some(PacketSource::Original {
                length: 1_073_741_824,
                ..
            })
        ));
    }

    #[test]
    fn native_save_can_copy_then_atomically_replace_the_source_path() {
        let directory = tempfile::tempdir().unwrap();
        let destination = directory.path().join("rsb-streaming-save.rsb");
        let source = crate::edit_fixture::bytes();
        let archive =
            crate::archive::loader::open_memory("source.rsb".into(), source.clone()).unwrap();
        let copy = write_native(&archive, None, destination.clone()).unwrap();
        assert_eq!(copy.source_path(), Some(destination.as_path()));
        assert_eq!(copy.source_bytes().unwrap(), source);
        let edit = RsbArchiveEdit {
            packets: vec![rsb_archive::RsgPacketEdit {
                packet_index: 2,
                original_paths: vec!["data/config.txt".into()],
                name: "Data_Common".into(),
                version: 4,
                compression_flags: 3,
                files: vec![crate::edit_fixture::file(
                    "data/config.txt",
                    b"updated".to_vec(),
                )],
            }],
            ..Default::default()
        };
        let saved = write_native(&copy, Some(&prepared(&edit)), destination.clone()).unwrap();
        assert_eq!(saved.source_path(), copy.source_path());
        assert_eq!(
            saved.source_bytes().unwrap(),
            rsb_archive::rebuild_rsb(&source, &edit).unwrap()
        );
        assert_eq!(saved.load_packet(2).unwrap().files[0].data, b"updated");
    }

    #[cfg(unix)]
    #[test]
    fn streaming_save_preserves_the_selected_link_and_detects_open_aliases() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("data.rsb");
        let link = dir.path().join("alias.rsb");
        std::os::unix::fs::symlink("data.rsb", &link).unwrap();
        let bytes = crate::edit_fixture::bytes();
        let archive =
            crate::archive::loader::open_memory("original.rsb".into(), bytes.clone()).unwrap();
        assert!(write_native(&archive, None, link.clone()).is_err());
        assert!(!target.exists());
        std::fs::write(&target, b"old").unwrap();
        assert!(target_in_use(&link, std::slice::from_ref(&target)));
        assert!(target_in_use(&target, std::slice::from_ref(&link)));
        assert!(!target_in_use(&link, &[dir.path().join("other.rsb")]));
        let saved = write_native(&archive, None, link.clone()).unwrap();
        assert!(link.is_symlink());
        assert_eq!(saved.source_path(), Some(link.as_path()));
        assert_eq!(saved.display_name, "alias.rsb");
        assert_eq!(std::fs::read(target).unwrap(), bytes);
    }
}

#[cfg(target_arch = "wasm32")]
pub async fn rebuild_browser(
    archive: Arc<crate::archive::domain::ArchiveDocument>,
    edit: &SaveEdit,
) -> Result<crate::archive::domain::ArchiveDocument, String> {
    use crate::archive::loader::ArchiveSource;
    use crate::web::file::{ManifestCache, open_browser};
    let plan = crate::web::resource_edit::EditWorker::default()
        .save_plan(archive.metadata_bytes()?, archive.byte_len, &edit.layout)
        .await?;
    let parts = js_sys::Array::new();
    parts.push(&js_sys::Uint8Array::from(plan.metadata.as_slice()));
    let manifest_slot = ManifestCache::edited_slot(&edit.layout);
    let mut cached = None;
    let mut position = plan.metadata.len() as u64;
    for part in &plan.packets {
        match *part {
            PacketSource::Original { offset, length } => {
                if offset
                    .checked_add(length as u64)
                    .is_none_or(|end| end > archive.byte_len)
                {
                    return Err("原始 RSG 包超出文件范围".into());
                }
                match &archive.source {
                    ArchiveSource::WebFile { file, .. } => {
                        let blob = file
                            .slice_with_f64_and_f64(offset as f64, (offset + length as u64) as f64)
                            .map_err(|e| format!("{e:?}"))?;
                        parts.push(&blob);
                    }
                    ArchiveSource::Memory(_) => {
                        parts.push(&js_sys::Uint8Array::from(
                            archive.source.read_range(offset, length)?.as_slice(),
                        ));
                    }
                }
            }
            PacketSource::Packed { slot, length } => {
                let bytes = edit
                    .packed
                    .get(slot)
                    .filter(|data| data.len() == length)
                    .ok_or("重建后的 RSG 长度不匹配")?;
                let array = js_sys::Uint8Array::from(bytes.as_slice());
                parts.push(&array);
                if manifest_slot == Some(slot) {
                    cached = Some((position, array));
                }
            }
        }
        let padding = part.padding();
        position += (part.length() + padding) as u64;
        if padding != 0 {
            parts.push(&js_sys::Uint8Array::new_with_length(padding as u32));
        }
    }
    let file = web_sys::File::new_with_blob_sequence(&parts, &archive.display_name)
        .map_err(|e| format!("{e:?}"))?;
    if file.size() as u64 != plan.byte_len {
        return Err("重建后的归档长度校验失败".into());
    }
    let document = open_browser(file).await?;
    if let Some((start, data)) = cached
        && let ArchiveSource::WebFile { manifest, .. } = &document.source
    {
        manifest.store(start, data);
    }
    Ok(document)
}

#[cfg(not(target_arch = "wasm32"))]
pub fn rebuild_native(
    archive: &crate::archive::domain::ArchiveDocument,
    edit: &SaveEdit,
) -> Result<Vec<u8>, String> {
    let plan = prepare_native(archive, edit)?;
    let mut output = Vec::new();
    output
        .try_reserve_exact(plan.byte_len as usize)
        .map_err(|_| "内存不足，无法重建归档")?;
    with_source(archive, |source| {
        write_plan(source, &plan, edit, &mut output)
    })?;
    Ok(output)
}

/// Run on the file I/O pool. The selected file can also be open through
/// another link or a parent directory alias in a different tab.
#[cfg(not(target_arch = "wasm32"))]
pub fn target_in_use(path: &std::path::Path, open: &[std::path::PathBuf]) -> bool {
    if open.is_empty() {
        return false;
    }
    if open.iter().any(|other| other == path) {
        return true;
    }
    path.canonicalize().is_ok_and(|target| {
        open.iter()
            .any(|other| other == &target || other.canonicalize().is_ok_and(|p| p == target))
    })
}

/// Write and verify a copy before replacing the destination. A large unchanged
/// packet is copied through a fixed-size I/O buffer, never a packet-sized Vec.
#[cfg(not(target_arch = "wasm32"))]
pub fn write_native(
    archive: &crate::archive::domain::ArchiveDocument,
    edit: Option<&SaveEdit>,
    path: std::path::PathBuf,
) -> Result<crate::archive::domain::ArchiveDocument, String> {
    let plan = edit
        .map(|change| prepare_native(archive, change).map(|plan| (plan, change)))
        .transpose()?;
    let mut saved = lawnforge_archive::export::write_verified(
        &lawnforge_archive::export::document_target(&path)?,
        |writer| {
            with_source(archive, |source| match plan {
                Some((plan, change)) => write_plan(source, &plan, change, writer),
                None => copy_exact(source, 0, archive.byte_len, writer),
            })
        },
        |temp| {
            let mut saved = crate::archive::loader::open_native(temp.to_owned())?;
            saved.inherit_settings(archive)?;
            Ok(saved)
        },
    )?;
    saved.display_name = path
        .file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned();
    saved.source = crate::archive::loader::ArchiveSource::Native(Arc::new(path));
    Ok(saved)
}

#[cfg(not(target_arch = "wasm32"))]
trait ReadSeek: std::io::Read + std::io::Seek {}

#[cfg(not(target_arch = "wasm32"))]
impl<T: std::io::Read + std::io::Seek> ReadSeek for T {}

#[cfg(not(target_arch = "wasm32"))]
fn with_source<T>(
    archive: &crate::archive::domain::ArchiveDocument,
    read: impl FnOnce(&mut dyn ReadSeek) -> Result<T, String>,
) -> Result<T, String> {
    use crate::archive::loader::ArchiveSource;
    match &archive.source {
        ArchiveSource::Native(path) => read(
            &mut std::fs::File::open(path.as_ref())
                .map_err(|e| format!("无法读取 {}：{e}", path.display()))?,
        ),
        ArchiveSource::Memory(bytes) => read(&mut Cursor::new(bytes.as_slice())),
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn copy_exact(
    source: &mut dyn ReadSeek,
    offset: u64,
    length: u64,
    output: &mut impl std::io::Write,
) -> Result<(), String> {
    use std::io::{Read, SeekFrom};
    source
        .seek(SeekFrom::Start(offset))
        .map_err(|e| e.to_string())?;
    if std::io::copy(&mut source.take(length), output).map_err(|e| e.to_string())? != length {
        return Err("原始 RSG 包超出文件范围".into());
    }
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
fn write_plan(
    source: &mut dyn ReadSeek,
    plan: &RsbSavePlan,
    change: &SaveEdit,
    output: &mut impl std::io::Write,
) -> Result<(), String> {
    let packed: Vec<_> = change
        .packed
        .iter()
        .map(|packet| packet.as_slice())
        .collect();
    plan.write_to(source, &packed, output)
        .map_err(|error| error.to_string())
}

#[cfg(not(target_arch = "wasm32"))]
fn prepare_native(
    archive: &crate::archive::domain::ArchiveDocument,
    edit: &SaveEdit,
) -> Result<RsbSavePlan, String> {
    RsbSavePlan::build(archive.metadata_bytes()?, archive.byte_len, &edit.layout)
        .map_err(|error| error.to_string())
}
