//! Transactional edits of physical RSG entries. Unlike resource definition
//! edits, these don't change the RSB's logical manifests.

use std::{collections::BTreeSet, sync::Arc};

use rsb_archive::{
    ChannelOrder, PtxDescriptor, PtxFormatCode, PtxPayload, PtxRsbMetadata, RsbPtxInfo,
    UnpackedFile,
};

use crate::{
    domain::{ArchiveDocument, PacketDocument, archive_path_components},
    editing::{self, AddedFile, PacketEdits, join_archive_path, normalize_archive_path},
};

pub enum FileChange {
    Add {
        directory: Vec<String>,
        files: Vec<AddedFile>,
    },
    Replace {
        index: usize,
        data: Vec<u8>,
    },
    Rename {
        index: usize,
        name: String,
    },
    Delete {
        index: usize,
    },
}

/// Holds a private snapshot until packing and every dependent index change
/// have succeeded. Callers publish this transaction to their tab at once.
pub struct FileEdit {
    pub archive: Arc<ArchiveDocument>,
    pub packet: Arc<PacketDocument>,
    pub edits: PacketEdits,
    pub ptx: Vec<RsbPtxInfo>,
}

pub struct FileCommit {
    pub edit: FileEdit,
    pub focus: Option<usize>,
    pub message: String,
}

impl FileEdit {
    pub async fn apply(mut self, change: FileChange) -> Result<FileCommit, String> {
        let name = self.packet.record.info.name.clone();
        let flags = self
            .packet
            .record
            .header
            .as_ref()
            .ok_or("RSG 包头不可用，无法编辑")?
            .flags;
        #[cfg(target_arch = "wasm32")]
        {
            let extra = match &change {
                FileChange::Add { files, .. } => files
                    .iter()
                    .fold(0_usize, |sum, file| sum.saturating_add(file.data.len())),
                FileChange::Replace { data, .. } => data.len(),
                _ => 0,
            };
            let retained = self.packet.files.iter().enumerate()
                .filter(|(index, _)| !matches!(&change, FileChange::Replace { index: replaced, .. } | FileChange::Delete { index: replaced } if replaced == index))
                .fold(extra, |size, (_, file)| size.saturating_add(file.data.len()));
            crate::web_file::check_read_size(retained)?;
        }

        let mut files = Vec::new();
        let mut delta = 0;
        let (focus, message) = match change {
            FileChange::Add {
                directory,
                files: added,
            } => {
                if added.is_empty() {
                    return Err("没有选择文件".into());
                }
                let mut names = self
                    .packet
                    .files
                    .iter()
                    .map(|file| path_key(&file.path))
                    .collect::<BTreeSet<_>>();
                let mut additions = Vec::with_capacity(added.len());
                for file in added {
                    check_leaf(&file.name)?;
                    let path = join_archive_path(&directory, &file.name);
                    if !names.insert(path_key(&path)) {
                        return Err(format!("无法添加：{path} 已存在"));
                    }
                    additions.push(UnpackedFile {
                        path,
                        data: file.data,
                        is_part1: false,
                        part1_info: None,
                    });
                }
                files.extend(self.packet.files.iter().cloned());
                let first = files.len();
                let count = additions.len();
                files.extend(additions);
                (Some(first), format!("已添加 {count} 个文件"))
            }
            FileChange::Replace { index, data } => {
                let original = self.file(index)?;
                if original.is_part1 {
                    let local = original.part1_info.as_ref().ok_or("纹理缺少 Part 1 属性")?;
                    let global = self.global_texture(local.id)?;
                    validate_ptx(&data, local.width, local.height, &self.ptx[global])?;
                }
                let path = original.path.clone();
                for (i, file) in self.packet.files.iter().enumerate() {
                    if i == index {
                        files.push(UnpackedFile {
                            path: path.clone(),
                            is_part1: file.is_part1,
                            part1_info: file.part1_info.clone(),
                            data: Vec::new(),
                        });
                    } else {
                        files.push(file.clone());
                    }
                }
                files[index].data = data;
                (Some(index), format!("已替换 {path}"))
            }
            FileChange::Rename { index, name } => {
                let original = self.file(index)?;
                check_leaf(&name)?;
                let mut parent = archive_path_components(&original.path);
                parent.pop();
                let path = join_archive_path(&parent, &name);
                let key = path_key(&path);
                if self
                    .packet
                    .files
                    .iter()
                    .enumerate()
                    .any(|(i, file)| i != index && path_key(&file.path) == key)
                {
                    return Err(format!("无法重命名：{path} 已存在"));
                }
                files.extend(self.packet.files.iter().cloned());
                files[index].path.clone_from(&path);
                (Some(index), format!("已重命名为 {path}"))
            }
            FileChange::Delete { index } => {
                let original = self.file(index)?;
                let path = original.path.clone();
                let removed = if original.is_part1 {
                    let id = original
                        .part1_info
                        .as_ref()
                        .ok_or("纹理缺少 Part 1 属性")?
                        .id;
                    let global = self.global_texture(id)?;
                    self.validate_texture_ids()?;
                    self.ptx.remove(global);
                    for (i, info) in self.ptx.iter_mut().enumerate().skip(global) {
                        info.ptx_index = i32::try_from(i).map_err(|_| "全局 PTX 序号超过 i32")?;
                    }
                    delta = -1;
                    Some(id)
                } else {
                    None
                };
                files.extend(
                    self.packet
                        .files
                        .iter()
                        .enumerate()
                        .filter_map(|(i, file)| {
                            if i == index {
                                return None;
                            }
                            let mut file = file.clone();
                            if let Some(removed) = removed
                                && let Some(info) = file.part1_info.as_mut()
                                && info.id > removed
                            {
                                info.id -= 1;
                            }
                            Some(file)
                        }),
                );
                (None, format!("已删除 {path}"))
            }
        };

        #[cfg(not(target_arch = "wasm32"))]
        let rebuilt = editing::repack_packet(&self.packet, name, flags, files)?;
        #[cfg(target_arch = "wasm32")]
        let rebuilt = crate::web_resource_edit::EditWorker::default()
            .repack(&self.packet, name, flags, files)
            .await?;
        self.packet = editing::record_edit(&mut self.edits, &self.packet, rebuilt);
        if delta != 0 {
            self.archive = Arc::new(editing::shift_texture_ranges_after(
                &self.archive,
                &mut self.edits,
                self.packet.record.index,
                delta,
            )?);
        }
        Ok(FileCommit {
            edit: self,
            focus,
            message: format!("{message} · 尚未保存"),
        })
    }

    fn file(&self, index: usize) -> Result<&UnpackedFile, String> {
        self.packet
            .files
            .get(index)
            .ok_or_else(|| "包内文件索引已失效".into())
    }

    fn global_texture(&self, local: u32) -> Result<usize, String> {
        let info = &self.packet.record.info;
        let index = (local < info.ptx_number)
            .then(|| info.ptx_before_number.checked_add(local))
            .flatten()
            .and_then(|index| usize::try_from(index).ok())
            .filter(|&index| index < self.ptx.len());
        index.ok_or_else(|| "找不到对应的全局 PTX 元数据".into())
    }

    fn validate_texture_ids(&self) -> Result<(), String> {
        let mut ids = BTreeSet::new();
        for file in self.packet.files.iter().filter(|file| file.is_part1) {
            let local = file.part1_info.as_ref().ok_or("纹理缺少 Part 1 属性")?.id;
            self.global_texture(local)?;
            if !ids.insert(local) {
                return Err("RSG 内有重复的 PTX 序号，不能安全重新编号".into());
            }
        }
        if ids.len() != self.packet.record.info.ptx_number as usize {
            return Err("RSG 的 PTX 序号不完整，不能安全重新编号".into());
        }
        Ok(())
    }
}

fn check_leaf(name: &str) -> Result<(), String> {
    if name.trim().is_empty()
        || matches!(name, "." | "..")
        || name.contains(['/', '\\'])
        || name.chars().any(char::is_control)
    {
        Err("文件名不能为空，也不能包含目录分隔符或控制字符".into())
    } else {
        Ok(())
    }
}

fn path_key(path: &str) -> String {
    normalize_archive_path(path).to_ascii_lowercase()
}

fn validate_ptx(bytes: &[u8], width: u32, height: u32, info: &RsbPtxInfo) -> Result<(), String> {
    let metadata = PtxRsbMetadata {
        format_code: PtxFormatCode::new(info.format),
        alpha_size: info.alpha_size.and_then(|value| u32::try_from(value).ok()),
        alpha_format: info.alpha_format,
        row_pitch: u32::try_from(info.pitch).ok().filter(|pitch| *pitch > 0),
        channel_order: ChannelOrder::Rgba,
    };
    PtxDescriptor::from_rsb_payload(width, height, metadata, bytes)
        .and_then(|descriptor| PtxPayload::parse(bytes, descriptor))
        .map(|_| ())
        .map_err(|error| format!("替换 PTX 与当前尺寸/格式不匹配：{error}"))
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use crate::{editing::RemovedPackets, loader::open_memory};

    fn loaded(archive: &ArchiveDocument, name: &str) -> PacketDocument {
        let index = archive
            .packets
            .iter()
            .find(|packet| packet.info.name == name)
            .unwrap()
            .index;
        archive.load_packet(index).unwrap()
    }

    fn fixture(name: &str) -> FileEdit {
        let archive =
            Arc::new(open_memory("original.rsb".into(), crate::edit_fixture::bytes()).unwrap());
        FileEdit {
            packet: Arc::new(loaded(&archive, name)),
            ptx: archive.ptx_infos.as_ref().clone(),
            archive,
            edits: PacketEdits::new(),
        }
    }

    fn saved(result: &FileEdit) -> ArchiveDocument {
        let archive = &result.archive;
        let edit = editing::archive_edit(
            &result.edits,
            &RemovedPackets::new(),
            archive.packets.len(),
            &result.ptx,
            &archive.ptx_infos,
        );
        open_memory(
            "modified.rsb".into(),
            editing::rebuild_archive(archive, &edit).unwrap(),
        )
        .unwrap()
    }

    #[test]
    fn edits_physical_files_and_keeps_the_logical_manifest_byte_exact() {
        pollster::block_on(async {
            let source = fixture("Data_Common");
            let base_manifest = loaded(&source.archive, "__MANIFESTGROUP__");
            let base = source.packet.clone();
            let edit = source
                .apply(FileChange::Add {
                    directory: vec!["data".into()],
                    files: vec![AddedFile {
                        name: "extra.txt".into(),
                        data: b"extra bytes".to_vec(),
                    }],
                })
                .await
                .unwrap()
                .edit;
            let change = edit
                .apply(FileChange::Rename {
                    index: 1,
                    name: "reviewed.txt".into(),
                })
                .await
                .unwrap()
                .edit;
            let edit = change
                .apply(FileChange::Replace {
                    index: 0,
                    data: b"replacement".to_vec(),
                })
                .await
                .unwrap()
                .edit;
            assert_eq!(base.files[0].data, b"original config");
            let rebuilt = saved(&edit);
            let files = loaded(&rebuilt, "Data_Common").files;
            assert!(
                files
                    .iter()
                    .any(|file| file.path.eq_ignore_ascii_case("data/reviewed.txt")
                        && file.data == b"extra bytes")
            );
            assert!(
                files
                    .iter()
                    .any(|file| file.path.eq_ignore_ascii_case("data/config.txt")
                        && file.data == b"replacement")
            );
            assert_eq!(
                &*loaded(&rebuilt, "__MANIFESTGROUP__").raw,
                &*base_manifest.raw
            );
            let edited = edit
                .apply(FileChange::Delete { index: 1 })
                .await
                .unwrap()
                .edit;
            assert_eq!(loaded(&saved(&edited), "Data_Common").files.len(), 1);
        });
    }

    #[test]
    fn rejects_invalid_texture_replacements_and_updates_the_table_when_deleting() {
        pollster::block_on(async {
            let edit = fixture("Textures_768");
            assert!(
                edit.apply(FileChange::Replace {
                    index: 0,
                    data: vec![1]
                })
                .await
                .is_err()
            );
            let edit = fixture("Textures_768");
            let edit = edit
                .apply(FileChange::Replace {
                    index: 0,
                    data: [10, 20, 30, 255].repeat(16),
                })
                .await
                .unwrap()
                .edit;
            assert_eq!(edit.ptx.len(), 1);
            assert_eq!(edit.packet.files[0].data[..4], [10, 20, 30, 255]);
            let edited = edit
                .apply(FileChange::Delete { index: 0 })
                .await
                .unwrap()
                .edit;
            assert!(edited.ptx.is_empty());
            assert_eq!(edited.archive.header.ptx_number, 0);
            let archive = saved(&edited);
            assert!(archive.ptx_infos.is_empty());
            assert!(loaded(&archive, "Textures_768").files.is_empty());
        });
    }
}
