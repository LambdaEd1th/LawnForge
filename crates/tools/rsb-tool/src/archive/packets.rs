//! Transactional RSG-level operations. The original archive remains the source
//! of unchanged bytes; the new index and PTX table are published together.

use std::{
    collections::{BTreeMap, BTreeSet},
    io::Cursor,
    sync::Arc,
};

use rsb_archive::{RsbPtxInfo, RsgHeader, UnpackedFile};

use crate::{
    archive::domain::{ArchiveDocument, PacketDocument, PacketRecord},
    archive::editing::{self, PacketEdits, RemovedPackets},
    processing,
};

pub struct PacketEdit {
    pub archive: Arc<ArchiveDocument>,
    pub edits: PacketEdits,
    pub removed: RemovedPackets,
    pub ptx: Vec<RsbPtxInfo>,
}

pub enum PacketChange {
    Add {
        name: String,
        flags: u32,
    },
    Change {
        index: usize,
        name: String,
        flags: Option<u32>,
    },
    Replace {
        index: usize,
        raw: Vec<u8>,
    },
    Remove {
        index: usize,
    },
    RemoveMany {
        indices: RemovedPackets,
    },
}

pub struct PacketCommit {
    pub edit: PacketEdit,
    pub focus: Option<usize>,
    pub removed: RemovedPackets,
    pub outcome: PacketOutcome,
}

/// The committed operation, independent of the active UI language.
#[derive(Debug, PartialEq, Eq)]
pub enum PacketOutcome {
    Created(String),
    Unchanged,
    Modified(String),
    Renamed(String),
    Replaced {
        name: String,
        files: usize,
    },
    Removed {
        first: String,
        packets: usize,
        textures: usize,
    },
}

impl PacketEdit {
    pub async fn apply(mut self, change: PacketChange) -> Result<PacketCommit, String> {
        let mut removed = RemovedPackets::new();
        let (focus, outcome) = match change {
            PacketChange::Add { name, flags } => {
                let name = self.check_name(&name, None)?;
                if !matches!(flags, 0 | 2) {
                    return Err("空 RSG 只支持 Raw 或 Part 0 · zlib".into());
                }
                self.validate_structure()?;
                let version = self
                    .archive
                    .packets
                    .iter()
                    .filter_map(|record| record.header.as_ref())
                    .map(|header| header.version)
                    .chain([self.archive.header.version])
                    .find(|version| matches!(version, 3 | 4))
                    .unwrap_or(4);
                let index =
                    editing::next_added_packet_index(self.archive.packets.len(), &self.edits);
                let mut packet =
                    editing::create_empty_packet(index, name.to_owned(), version, flags)?;
                packet.record.info.ptx_before_number = self.archive.header.ptx_number;
                editing::record_addition(&mut self.edits, packet);
                (Some(index), PacketOutcome::Created(name.to_owned()))
            }
            PacketChange::Change { index, name, flags } => {
                let name = self.check_name(&name, Some(index))?.to_owned();
                let original = self.load(index).await?;
                let header = original
                    .record
                    .header
                    .as_ref()
                    .ok_or("RSG 包头不可用，无法编辑")?;
                let change_flags = flags.is_some();
                let next_flags = flags.unwrap_or(header.flags);
                if next_flags > 3 {
                    return Err("压缩标志必须是 0 到 3".into());
                }
                if name == original.record.info.name && next_flags == header.flags {
                    return Ok(PacketCommit {
                        edit: self,
                        focus: Some(index),
                        removed,
                        outcome: PacketOutcome::Unchanged,
                    });
                }
                let next = repack(
                    &original,
                    name.clone(),
                    header.version,
                    next_flags,
                    original.files.as_ref().clone(),
                )
                .await?;
                editing::record_edit(&mut self.edits, &original, next);
                let outcome = if change_flags {
                    PacketOutcome::Modified(name)
                } else {
                    PacketOutcome::Renamed(name)
                };
                (Some(index), outcome)
            }
            PacketChange::Replace { index, raw } => {
                let record = self.record(index)?;
                let header = RsgHeader::read_from(&mut Cursor::new(&raw))
                    .map_err(|error| error.to_string())?;
                let files = processing::unpack_imported_packet(raw, &header).await?;
                let range = self.texture_range(&record)?;
                validate_replacement_textures(&files, &self.ptx[range])?;
                let original = self.load(index).await?;
                let name = record.info.name;
                let count = files.len();
                let next =
                    repack(&original, name.clone(), header.version, header.flags, files).await?;
                editing::record_edit(&mut self.edits, &original, next);
                (Some(index), PacketOutcome::Replaced { name, files: count })
            }
            PacketChange::Remove { index } => {
                removed.insert(index);
                (None, self.remove_packets(&removed)?)
            }
            PacketChange::RemoveMany { indices } => {
                removed = indices;
                (None, self.remove_packets(&removed)?)
            }
        };
        Ok(PacketCommit {
            edit: self,
            focus,
            removed,
            outcome,
        })
    }

    fn remove_packets(&mut self, indices: &RemovedPackets) -> Result<PacketOutcome, String> {
        let &first = indices.first().ok_or("没有选择 RSG 包")?;
        let name = self.record(first)?.info.name;
        // Discarding only unsaved additions never rewrites original records.
        if first < self.archive.packets.len() {
            self.validate_structure()?;
        }
        let mut changes = BTreeMap::new();
        let mut ranges = Vec::new();
        let mut count = 0;
        for &index in indices {
            let range = self.texture_range(&self.record(index)?)?;
            if !range.is_empty() {
                changes.insert(
                    index,
                    -i64::try_from(range.len()).map_err(|_| "RSG PTX 数量超出范围")?,
                );
                count += range.len();
                ranges.push(range);
            }
        }
        ranges.sort_unstable_by_key(|range| range.start);
        if ranges.windows(2).any(|pair| pair[0].end > pair[1].start) {
            return Err("所选 RSG 的 PTX 范围重叠".into());
        }
        for &index in indices {
            self.edits.remove(&index);
            if index < self.archive.packets.len() {
                self.removed.insert(index);
            }
        }
        if count != 0 {
            // Both tables are rebuilt once, without unpacking any RSG payload.
            let mut deleted = ranges.into_iter().flatten().peekable();
            let mut index = 0;
            self.ptx.retain(|_| {
                let keep = deleted.next_if_eq(&index).is_none();
                index += 1;
                keep
            });
            for (i, info) in self.ptx.iter_mut().enumerate() {
                info.ptx_index = i32::try_from(i).map_err(|_| "全局 PTX 序号超过 i32")?;
            }
            self.archive = Arc::new(editing::shift_texture_ranges(
                &self.archive,
                &mut self.edits,
                changes,
            )?);
        }
        Ok(PacketOutcome::Removed {
            first: name,
            packets: indices.len(),
            textures: count,
        })
    }

    fn validate_structure(&self) -> Result<(), String> {
        // Match the indexed codec's structural-rebuild layouts. Unlike a
        // content replacement, adding/removing a packet rewrites all three
        // tables; opaque records with different widths cannot be preserved.
        let header = &self.archive.header;
        if header.rsg_info_each_length == 204
            && (header.composite_number == 0 || header.composite_info_each_length == 1156)
            && header.autopool_info_each_length == 152
        {
            Ok(())
        } else {
            Err("当前归档的 RSG、资源组或 AutoPool 结构不支持新增或删除 RSG".into())
        }
    }

    fn record(&self, index: usize) -> Result<PacketRecord, String> {
        (!self.removed.contains(&index))
            .then(|| editing::packet_record(&self.archive, &self.edits, index))
            .flatten()
            .ok_or_else(|| "RSG 包已移除或索引已失效".into())
    }

    async fn load(&self, index: usize) -> Result<Arc<PacketDocument>, String> {
        self.record(index)?;
        if let Some(edit) = self.edits.get(&index) {
            Ok(edit.document.clone())
        } else {
            processing::load_manifest_packet(self.archive.clone(), index)
                .await
                .map(Arc::new)
        }
    }

    fn check_name<'a>(&self, name: &'a str, except: Option<usize>) -> Result<&'a str, String> {
        let name = name.trim();
        if name.is_empty()
            || name.len() >= 128
            || name.contains(['/', '\\'])
            || name.chars().any(char::is_control)
        {
            return Err("RSG 名称必须少于 128 字节，且不含路径分隔符或控制字符".into());
        }
        // Added packets are serialized as simple groups. The group has a
        // fixed-size name field including the suffix written by the codec.
        if except.is_none_or(|index| index >= self.archive.packets.len())
            && name.len() + "_CompositeShell".len() >= 128
        {
            return Err("新建 RSG 的名称连同归档组后缀不得超过 127 字节".into());
        }
        if editing::visible_packet_records(&self.archive, &self.edits, &self.removed)
            .iter()
            .any(|record| {
                Some(record.index) != except && record.info.name.eq_ignore_ascii_case(name)
            })
        {
            return Err(format!("RSG 名称与现有数据包重复：{name} 已存在"));
        }
        Ok(name)
    }

    fn texture_range(&self, packet: &PacketRecord) -> Result<std::ops::Range<usize>, String> {
        let start = packet.info.ptx_before_number as usize;
        let end = start
            .checked_add(packet.info.ptx_number as usize)
            .filter(|&end| end <= self.ptx.len())
            .ok_or("对应的全局 PTX 范围无效")?;
        Ok(start..end)
    }
}

fn validate_replacement_textures(
    files: &[UnpackedFile],
    infos: &[RsbPtxInfo],
) -> Result<(), String> {
    let count = files.iter().filter(|file| file.is_part1).count();
    if count != infos.len() {
        return Err(format!(
            "替换 RSG 必须保持 {} 个 Part 1 纹理，导入文件包含 {count} 个",
            infos.len()
        ));
    }
    let mut ids = BTreeSet::new();
    for file in files.iter().filter(|file| file.is_part1) {
        let local = file.part1_info.as_ref().ok_or("纹理缺少 Part 1 属性")?;
        if local.id as usize >= infos.len() {
            return Err("替换 RSG 的 PTX 序号超出原有范围".into());
        }
        if !ids.insert(local.id) {
            return Err("替换 RSG 包含重复的 PTX 序号".into());
        }
    }
    Ok(())
}

async fn repack(
    original: &PacketDocument,
    name: String,
    version: u32,
    flags: u32,
    files: Vec<UnpackedFile>,
) -> Result<PacketDocument, String> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let raw = editing::pack_files(&files, version, flags)?;
        editing::repacked_packet(original, name, raw, files)
    }
    #[cfg(target_arch = "wasm32")]
    crate::web::resource_edit::EditWorker::default()
        .repack_version(original, name, version, flags, files)
        .await
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use crate::{archive::loader, archive::save, edit_fixture};

    fn fixture() -> PacketEdit {
        let archive = Arc::new(
            loader::open_memory("packets.rsb".into(), edit_fixture::wide_preview_bytes()).unwrap(),
        );
        let ptx = archive.ptx_infos.as_ref().clone();
        PacketEdit {
            archive,
            edits: PacketEdits::new(),
            removed: RemovedPackets::new(),
            ptx,
        }
    }

    fn apply(edit: PacketEdit, change: PacketChange) -> PacketCommit {
        pollster::block_on(edit.apply(change)).unwrap()
    }

    fn index(archive: &ArchiveDocument, name: &str) -> usize {
        archive
            .packets
            .iter()
            .find(|packet| packet.info.name == name)
            .unwrap()
            .index
    }

    #[test]
    fn saves_packet_operations_without_touching_other_payloads() {
        let original = fixture();
        let archive = original.archive.clone();
        let old_atlas = index(&archive, "Textures_768");
        let old_wide = index(&archive, "Preview_Wide");
        let add = apply(
            original,
            PacketChange::Add {
                name: "NewRsg".into(),
                flags: 2,
            },
        );
        let new = add.focus.unwrap();
        assert_eq!(
            add.edit.edits[&new].document.record.info.ptx_before_number,
            2
        );
        assert!(add.edit.edits[&new].document.files.is_empty());
        let replace = apply(
            add.edit,
            PacketChange::Replace {
                index: new,
                raw: edit_fixture::replacement_packet_bytes(),
            },
        );
        let rename = apply(
            replace.edit,
            PacketChange::Change {
                index: new,
                name: "Review".into(),
                flags: None,
            },
        );
        let flags = apply(
            rename.edit,
            PacketChange::Change {
                index: new,
                name: "Review".into(),
                flags: Some(0),
            },
        );
        assert!(flags.edit.edits[&new].original_paths.is_empty());
        let remove = apply(flags.edit, PacketChange::Remove { index: old_atlas });
        assert_eq!(remove.removed, BTreeSet::from([old_atlas]));
        let edit = remove.edit;
        assert_eq!(edit.ptx.len(), 1);
        assert_eq!(edit.ptx[0].ptx_index, 0);
        assert_eq!(edit.ptx[0].width, 1024);
        assert_eq!(edit.archive.packets[old_wide].info.ptx_before_number, 0);
        assert_eq!(edit.edits[&new].document.record.info.ptx_before_number, 1);
        let change = editing::archive_edit(
            &edit.edits,
            &edit.removed,
            edit.archive.packets.len(),
            &edit.ptx,
            &edit.archive.ptx_infos,
        );
        let serialized = save::rebuild_native(&edit.archive, &change).unwrap();
        let saved = loader::open_memory("saved.rsb".into(), serialized).unwrap();
        assert!(
            saved
                .packets
                .iter()
                .all(|record| record.info.name != "Textures_768")
        );
        assert!(
            saved
                .file_index
                .iter()
                .all(|file| !file.name_path.eq_ignore_ascii_case("atlases/test.ptx"))
        );
        let added = saved.load_packet(index(&saved, "Review")).unwrap();
        assert_eq!(added.record.header.as_ref().unwrap().flags, 0);
        assert_eq!(added.files.len(), 1);
        assert!(added.files[0].path.eq_ignore_ascii_case("packet/new.txt"));
        assert_eq!(added.files[0].data, b"imported packet content");
        assert_eq!(saved.ptx_infos.as_slice(), &edit.ptx);
        for name in ["__MANIFESTGROUP__", "Data_Common", "Preview_Wide"] {
            assert_eq!(
                saved.read_packet_raw(index(&saved, name)).unwrap().1,
                archive.read_packet_raw(index(&archive, name)).unwrap().1
            );
        }
    }

    #[test]
    fn removing_multiple_packets_rebuilds_texture_indices_and_discards_unsaved_additions() {
        let original = fixture();
        let archive = original.archive.clone();
        let add = apply(
            original,
            PacketChange::Add {
                name: "Temporary".into(),
                flags: 0,
            },
        );
        let temporary = add.focus.unwrap();
        let keep = apply(
            add.edit,
            PacketChange::Add {
                name: "Keep".into(),
                flags: 2,
            },
        );
        let remaining = keep.focus.unwrap();
        let indices = BTreeSet::from([
            index(&archive, "Textures_768"),
            index(&archive, "Preview_Wide"),
            temporary,
        ]);
        let result = apply(
            keep.edit,
            PacketChange::RemoveMany {
                indices: indices.clone(),
            },
        );
        assert_eq!(result.removed, indices);
        let edit = result.edit;
        assert!(!edit.removed.contains(&temporary));
        assert!(!edit.edits.contains_key(&temporary));
        assert_eq!(
            edit.edits[&remaining]
                .document
                .record
                .info
                .ptx_before_number,
            0
        );
        assert!(edit.ptx.is_empty());
        assert_eq!(edit.archive.header.ptx_number, 0);
        let delta = editing::archive_edit(
            &edit.edits,
            &edit.removed,
            edit.archive.packets.len(),
            &edit.ptx,
            &edit.archive.ptx_infos,
        );
        let bytes = save::rebuild_native(&edit.archive, &delta).unwrap();
        let saved = loader::open_memory("remaining.rsb".into(), bytes).unwrap();
        assert!(saved.ptx_infos.is_empty());
        assert_eq!(saved.packets.len(), 3);
        assert!(
            saved
                .load_packet(index(&saved, "Keep"))
                .unwrap()
                .files
                .is_empty()
        );
        for name in ["Data_Common", "__MANIFESTGROUP__"] {
            assert_eq!(
                saved.read_packet_raw(index(&saved, name)).unwrap().1,
                archive.read_packet_raw(index(&archive, name)).unwrap().1
            );
        }
    }

    #[test]
    fn rejects_a_batch_with_a_missing_packet_or_overlapping_texture_ranges() {
        let mut edit = fixture();
        let first = index(&edit.archive, "Textures_768");
        let last = index(&edit.archive, "Preview_Wide");
        assert!(
            edit.remove_packets(&BTreeSet::from([first, usize::MAX]))
                .is_err()
        );
        assert!(edit.removed.is_empty());
        let document = Arc::make_mut(&mut edit.archive);
        Arc::make_mut(&mut document.packets)[last]
            .info
            .ptx_before_number = 0;
        assert!(edit.remove_packets(&BTreeSet::from([first, last])).is_err());
        assert!(edit.removed.is_empty());
        assert_eq!(edit.ptx.len(), 2);
    }

    #[test]
    fn rejected_changes_do_not_create_an_edit_and_uncommitted_addition_can_be_discarded() {
        let edit = fixture();
        let old = index(&edit.archive, "Textures_768");
        let clone_edit = || PacketEdit {
            archive: edit.archive.clone(),
            ptx: edit.ptx.clone(),
            removed: edit.removed.clone(),
            edits: edit.edits.clone(),
        };
        assert!(
            pollster::block_on(clone_edit().apply(PacketChange::Add {
                name: "data_COMMON".into(),
                flags: 2
            }))
            .err()
            .unwrap()
            .contains("已存在")
        );
        assert!(
            pollster::block_on(clone_edit().apply(PacketChange::Replace {
                index: old,
                raw: edit_fixture::replacement_packet_bytes()
            }))
            .err()
            .unwrap()
            .contains("必须保持 1 个 Part 1")
        );
        let add = apply(
            edit,
            PacketChange::Add {
                name: "Discard".into(),
                flags: 0,
            },
        );
        let removed = apply(
            add.edit,
            PacketChange::Remove {
                index: add.focus.unwrap(),
            },
        );
        assert!(removed.edit.edits.is_empty());
        assert!(removed.edit.removed.is_empty());
        assert_eq!(&removed.edit.ptx, removed.edit.archive.ptx_infos.as_ref());
    }
}
