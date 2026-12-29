//! Reuse the codec's validated rebuild with tiny stand-ins for unchanged packets.
//! The resulting plan combines new metadata/packets with ranges of the original
//! file. No unedited payload enters WASM memory, even for multi-gigabyte archives.
use rsb_archive::{Rsb, RsbArchiveEdit, RsbWriter};
use std::{io::Cursor, sync::Arc};

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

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
            let actual = rebuild_native(&archive, &change).unwrap();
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
        put_u32(&mut metadata, offset, length).unwrap();
        let headers = archive
            .packets
            .iter()
            .map(|p| {
                archive
                    .source
                    .read_range(p.info.rsg_offset.into(), 80)
                    .unwrap()
            })
            .collect::<Vec<_>>();
        let plan = plan(metadata, &headers, &RsbArchiveEdit::default()).unwrap();
        assert!(plan.byte_len > length);
        assert!(plan.rebuilt.len() < 1024 * 1024);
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
        let saved = write_native(&copy, Some(&edit), destination.clone()).unwrap();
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

#[cfg_attr(target_arch = "wasm32", derive(serde::Serialize, serde::Deserialize))]
pub enum PacketSource {
    Original { offset: u64, length: usize },
    Rebuilt { offset: usize, length: usize },
}

pub struct SavePlan {
    pub metadata: Vec<u8>,
    pub rebuilt: Arc<Vec<u8>>,
    pub packets: Vec<PacketSource>,
    pub byte_len: u64,
}

fn put_u32(bytes: &mut [u8], offset: usize, value: u64) -> Result<(), String> {
    let value = u32::try_from(value).map_err(|_| "RSB 偏移或区段超过 4 GiB".to_string())?;
    bytes
        .get_mut(offset..offset + 4)
        .ok_or("RSB 索引记录越界")?
        .copy_from_slice(&value.to_le_bytes());
    Ok(())
}

pub fn plan(
    metadata: Vec<u8>,
    packet_headers: &[Vec<u8>],
    edit: &RsbArchiveEdit,
) -> Result<SavePlan, String> {
    let mut reader = Rsb::open(Cursor::new(&metadata)).map_err(|e| e.to_string())?;
    let mut header = reader.header.clone();
    let original_table = (header.rsg_info_begin_offset, header.rsg_info_each_length);
    let original = reader.read_rsg_info().map_err(|e| e.to_string())?;
    if packet_headers.len() != original.len() {
        return Err("RSG 包头数量不匹配".into());
    }
    let mut compact = metadata;
    compact.resize(compact.len().next_multiple_of(4096), 0);
    header.information_section_size = u32::try_from(compact.len()).map_err(|_| "RSB 索引过大")?;
    for (index, bytes) in packet_headers.iter().enumerate() {
        if bytes.len() != 80 {
            return Err("RSG 固定头部长度无效".into());
        }
        let offset = compact.len();
        let record =
            header.rsg_info_begin_offset as usize + index * header.rsg_info_each_length as usize;
        put_u32(&mut compact, record + 128, offset as u64)?;
        put_u32(&mut compact, record + 132, 4096)?;
        compact.extend_from_slice(bytes);
        compact.resize(offset + 4096, 0);
    }
    RsbWriter::new(Cursor::new(&mut compact))
        .write_header(&header)
        .map_err(|e| e.to_string())?;
    let rebuilt = rsb_archive::rebuild_rsb(&compact, edit).map_err(|e| e.to_string())?;
    drop(compact);
    let mut reader = Rsb::open(Cursor::new(&rebuilt)).map_err(|e| e.to_string())?;
    let header = reader.header.clone();
    let infos = reader.read_rsg_info().map_err(|e| e.to_string())?;
    let mut metadata = rebuilt
        .get(..header.information_section_size as usize)
        .ok_or("重建后的 RSB 索引越界")?
        .to_vec();
    // Structural rebuilds append a new table and preserve the old one as opaque
    // metadata. Restore the stand-in offsets in that now-unreferenced table.
    if header.rsg_info_begin_offset != original_table.0 {
        for (index, info) in original.iter().enumerate() {
            let record = original_table.0 as usize + index * original_table.1 as usize;
            put_u32(&mut metadata, record + 128, info.rsg_offset.into())?;
            put_u32(&mut metadata, record + 132, info.rsg_length.into())?;
        }
    }
    let mut packets = Vec::new();
    let mut position = metadata.len() as u64;
    let mut old_indices = (0..original.len()).filter(|i| !edit.removed_packets.contains(i));
    for (index, info) in infos.iter().enumerate() {
        let old = old_indices.next();
        let source = match old {
            Some(old) if !edit.packets.iter().any(|e| e.packet_index == old) => {
                PacketSource::Original {
                    offset: original[old].rsg_offset.into(),
                    length: original[old].rsg_length as usize,
                }
            }
            _ => PacketSource::Rebuilt {
                offset: info.rsg_offset as usize,
                length: info.rsg_length as usize,
            },
        };
        let length = match source {
            PacketSource::Original { length, .. } | PacketSource::Rebuilt { length, .. } => length,
        };
        let padded = length.next_multiple_of(4096);
        let record =
            header.rsg_info_begin_offset as usize + index * header.rsg_info_each_length as usize;
        put_u32(&mut metadata, record + 128, position)?;
        put_u32(&mut metadata, record + 132, padded as u64)?;
        position = position.checked_add(padded as u64).ok_or("RSB 长度溢出")?;
        if position > u64::from(u32::MAX) {
            return Err("重建后的 RSB 超过 4 GiB 格式上限".into());
        }
        packets.push(source);
    }
    Ok(SavePlan {
        metadata,
        rebuilt: Arc::new(rebuilt),
        packets,
        byte_len: position,
    })
}

#[cfg(target_arch = "wasm32")]
pub async fn prepare(
    archive: Arc<crate::archive::domain::ArchiveDocument>,
    edit: &RsbArchiveEdit,
) -> Result<SavePlan, String> {
    let metadata = archive.metadata_bytes()?;
    let mut reader = Rsb::open(Cursor::new(&metadata)).map_err(|e| e.to_string())?;
    let infos = reader.read_rsg_info().map_err(|e| e.to_string())?;
    let mut headers = Vec::with_capacity(infos.len());
    for info in infos {
        if info.rsg_length < 80
            || u64::from(info.rsg_offset) + u64::from(info.rsg_length) > archive.byte_len
        {
            return Err("RSG 包范围无效，不能安全保存".into());
        }
        let bytes = archive
            .source
            .read_range_async(info.rsg_offset.into(), 80)
            .await?;
        headers.push(bytes);
    }
    crate::web::resource_edit::EditWorker::default()
        .save_plan(metadata, headers, edit)
        .await
}

#[cfg(target_arch = "wasm32")]
pub async fn browser_file(
    archive: Arc<crate::archive::domain::ArchiveDocument>,
    edit: &RsbArchiveEdit,
) -> Result<web_sys::File, String> {
    use crate::archive::loader::ArchiveSource;
    let plan = prepare(archive.clone(), edit).await?;
    let parts = js_sys::Array::new();
    parts.push(&js_sys::Uint8Array::from(plan.metadata.as_slice()));
    for part in &plan.packets {
        let length = match *part {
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
                length
            }
            PacketSource::Rebuilt { offset, length } => {
                let bytes = plan
                    .rebuilt
                    .get(offset..offset + length)
                    .ok_or("重建后的 RSG 越界")?;
                parts.push(&js_sys::Uint8Array::from(bytes));
                length
            }
        };
        let padding = length.next_multiple_of(4096) - length;
        if padding != 0 {
            parts.push(&js_sys::Uint8Array::new_with_length(padding as u32));
        }
    }
    let file = web_sys::File::new_with_blob_sequence(&parts, &archive.display_name)
        .map_err(|e| format!("{e:?}"))?;
    if file.size() as u64 != plan.byte_len {
        return Err("重建后的归档长度校验失败".into());
    }
    Ok(file)
}

#[cfg(not(target_arch = "wasm32"))]
pub fn rebuild_native(
    archive: &crate::archive::domain::ArchiveDocument,
    edit: &RsbArchiveEdit,
) -> Result<Vec<u8>, String> {
    let plan = prepare_native(archive, edit)?;
    let mut output = Vec::new();
    output
        .try_reserve_exact(plan.byte_len as usize)
        .map_err(|_| "内存不足，无法重建归档")?;
    with_source(archive, |source| write_plan(source, plan, &mut output))?;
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
    edit: Option<&RsbArchiveEdit>,
    path: std::path::PathBuf,
) -> Result<crate::archive::domain::ArchiveDocument, String> {
    let plan = edit.map(|edit| prepare_native(archive, edit)).transpose()?;
    let mut saved = lawnforge_archive::export::write_verified(
        &lawnforge_archive::export::document_target(&path)?,
        |writer| {
            with_source(archive, |source| match plan {
                Some(plan) => write_plan(source, plan, writer),
                None => copy_exact(source, 0, archive.byte_len, writer),
            })
        },
        |temp| crate::archive::loader::open_native(temp.to_owned()),
    )?;
    saved.display_name = path
        .file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned();
    saved.source = crate::archive::loader::ArchiveSource::Native(Arc::new(path));
    saved.channel_order_mode = archive.channel_order_mode;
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
    plan: SavePlan,
    output: &mut impl std::io::Write,
) -> Result<(), String> {
    output
        .write_all(&plan.metadata)
        .map_err(|e| e.to_string())?;
    let zeros = [0; 4096];
    for part in plan.packets {
        let length = match part {
            PacketSource::Original { offset, length } => {
                copy_exact(source, offset, length as u64, output)?;
                length
            }
            PacketSource::Rebuilt { offset, length } => {
                let bytes = plan
                    .rebuilt
                    .get(offset..offset + length)
                    .ok_or("重建后的 RSG 越界")?;
                output.write_all(bytes).map_err(|e| e.to_string())?;
                length
            }
        };
        output
            .write_all(&zeros[..length.next_multiple_of(4096) - length])
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
fn prepare_native(
    archive: &crate::archive::domain::ArchiveDocument,
    edit: &RsbArchiveEdit,
) -> Result<SavePlan, String> {
    let metadata = archive.metadata_bytes()?;
    let mut reader = Rsb::open(Cursor::new(&metadata)).map_err(|e| e.to_string())?;
    let infos = reader.read_rsg_info().map_err(|e| e.to_string())?;
    let headers = infos
        .iter()
        .map(|i| archive.source.read_range(i.rsg_offset.into(), 80))
        .collect::<Result<Vec<_>, _>>()?;
    plan(metadata, &headers, edit)
}
