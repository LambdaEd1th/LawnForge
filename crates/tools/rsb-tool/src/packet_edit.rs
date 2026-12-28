//! Transactional edits of physical RSG entries. Unlike resource definition
//! edits, these don't change the RSB's logical manifests.

use std::{collections::BTreeSet, sync::Arc};

use rsb_archive::{
    ChannelOrder, Part1Extra, PtxDescriptor, PtxFormatCode, PtxPayload, PtxRsbMetadata, RsbPtxInfo,
    UnpackedFile,
};

use crate::{
    domain::{ArchiveDocument, BrowserItem, PacketDocument, RowSelection, archive_path_components},
    editing::{self, AddedFile, PacketEdits, join_archive_path, normalize_archive_path},
    texture_edit::{self, TextureAttributes, TextureEncoding, TextureImport},
};

pub type VirtualDirectories = BTreeSet<Vec<String>>;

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
    DeleteMany {
        targets: BTreeSet<RowSelection>,
    },
    CreateDirectory {
        parent: Vec<String>,
        name: String,
    },
    RenameDirectory {
        path: Vec<String>,
        name: String,
    },
    DeleteDirectory {
        path: Vec<String>,
    },
    AddTexture {
        path: String,
        data: Vec<u8>,
        encoding: Option<TextureEncoding>,
        attributes: TextureAttributes,
    },
    Properties {
        index: usize,
        path: String,
        texture: Option<TextureAttributes>,
    },
}

/// Expand selected physical rows to file indices exactly once per file.
/// Empty session-only directories contribute no payload.
pub fn selected_file_indices(
    packet: &PacketDocument,
    targets: &BTreeSet<RowSelection>,
) -> Result<BTreeSet<usize>, String> {
    let mut indices = BTreeSet::new();
    for target in targets {
        match target {
            RowSelection::File(index) if *index < packet.files.len() => {
                indices.insert(*index);
            }
            RowSelection::Directory(path) if !path.is_empty() => {
                indices.extend(
                    packet
                        .directory_index
                        .files_below(&packet.files, path)
                        .into_iter()
                        .map(|(index, _)| index),
                );
            }
            _ => return Err("选择的包内项目无效".into()),
        }
    }
    Ok(indices)
}

/// Holds a private snapshot until packing and every dependent index change
/// have succeeded. Callers publish this transaction to their tab at once.
pub struct FileEdit {
    pub archive: Arc<ArchiveDocument>,
    pub packet: Arc<PacketDocument>,
    pub edits: PacketEdits,
    pub ptx: Vec<RsbPtxInfo>,
    pub directories: VirtualDirectories,
}

pub struct FileCommit {
    pub edit: FileEdit,
    pub focus: Option<RowSelection>,
    pub packed: bool,
    pub message: String,
}

impl FileEdit {
    pub async fn apply(mut self, change: FileChange) -> Result<FileCommit, String> {
        if let FileChange::CreateDirectory { mut parent, name } = change {
            self.check_directory(&parent)?;
            check_directory_name(&name)?;
            self.check_sibling(&parent, &name, None)?;
            parent.push(name.clone());
            self.directories.insert(parent.clone());
            return Ok(self.empty_folder_commit(
                Some(RowSelection::Directory(parent)),
                format!("已创建文件夹 {name} · 添加文件后会写入 RSG"),
            ));
        }
        let name = self.packet.record.info.name.clone();
        let flags = self
            .packet
            .record
            .header
            .as_ref()
            .ok_or("RSG 包头不可用，无法编辑")?
            .flags;
        let deleted = if let FileChange::DeleteMany { targets } = &change {
            if targets.is_empty() {
                return Err("没有选择包内项目".into());
            }
            for target in targets {
                if let RowSelection::Directory(path) = target {
                    self.check_directory(path)?;
                }
            }
            selected_file_indices(&self.packet, targets)?
        } else {
            BTreeSet::new()
        };
        #[cfg(target_arch = "wasm32")]
        {
            let extra = match &change {
                FileChange::Add { files, .. } => files
                    .iter()
                    .fold(0_usize, |sum, file| sum.saturating_add(file.data.len())),
                FileChange::Replace { data, .. } => data.len(),
                FileChange::AddTexture {
                    data,
                    encoding: None,
                    ..
                } => data.len(),
                _ => 0,
            };
            let retained = self.packet.files.iter().enumerate()
                .filter(|(index, _)| !deleted.contains(index) && !matches!(&change, FileChange::Replace { index: replaced, .. } | FileChange::Delete { index: replaced } if replaced == index))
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
                self.check_directory(&directory)?;
                let mut names = self
                    .packet
                    .files
                    .iter()
                    .map(|file| path_key(&file.path))
                    .collect::<BTreeSet<_>>();
                let mut additions = Vec::with_capacity(added.len());
                for file in added {
                    check_leaf(&file.name)?;
                    self.check_sibling(&directory, &file.name, None)?;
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
                (
                    Some(RowSelection::File(first)),
                    format!("已添加 {count} 个文件"),
                )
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
                (Some(RowSelection::File(index)), format!("已替换 {path}"))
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
                (
                    Some(RowSelection::File(index)),
                    format!("已重命名为 {path}"),
                )
            }
            FileChange::DeleteMany { targets } => {
                self.directories.retain(|path| {
                    !targets.iter().any(|key| matches!(key, RowSelection::Directory(parent) if path.starts_with(parent)))
                });
                let message = format!("已删除 {} 项 · {} 个文件", targets.len(), deleted.len());
                if deleted.is_empty() {
                    return Ok(self.empty_folder_commit(None, message));
                }
                (files, delta) = self.delete_files(&deleted)?;
                (None, message)
            }
            FileChange::Delete { index } => {
                let path = self.file(index)?.path.clone();
                (files, delta) = self.delete_files(&BTreeSet::from([index]))?;
                (None, format!("已删除 {path}"))
            }
            FileChange::RenameDirectory { path, name } => {
                self.check_directory(&path)?;
                check_directory_name(&name)?;
                let (_, parent) = path.split_last().ok_or("不能重命名 RSG 根目录")?;
                self.check_sibling(parent, &name, Some(&path))?;
                let mut next = parent.to_vec();
                next.push(name);
                self.directories = self
                    .directories
                    .iter()
                    .map(|directory| {
                        directory.strip_prefix(path.as_slice()).map_or_else(
                            || directory.clone(),
                            |tail| [next.as_slice(), tail].concat(),
                        )
                    })
                    .collect();
                let selection = Some(RowSelection::Directory(next.clone()));
                let message = format!("已将文件夹重命名为 {}", next.join("/"));
                if self.packet.directory_index.directory_summary(&path).0 == 0 || path == next {
                    return Ok(self.empty_folder_commit(selection, message));
                }
                files.extend(self.packet.files.iter().cloned().map(|mut file| {
                    let parts = archive_path_components(&file.path);
                    if let Some(tail) = parts.strip_prefix(path.as_slice())
                        && !tail.is_empty()
                    {
                        file.path = [next.as_slice(), tail].concat().join("/");
                    }
                    file
                }));
                (selection, message)
            }
            FileChange::DeleteDirectory { path } => {
                self.check_directory(&path)?;
                if path.is_empty() {
                    return Err("不能删除 RSG 根目录".into());
                }
                let indices: BTreeSet<_> = self
                    .packet
                    .directory_index
                    .files_below(&self.packet.files, &path)
                    .into_iter()
                    .map(|(index, _)| index)
                    .collect();
                self.directories
                    .retain(|directory| !directory.starts_with(&path));
                if indices.is_empty() {
                    return Ok(self
                        .empty_folder_commit(None, format!("已删除空文件夹 {}", path.join("/"))));
                }
                (files, delta) = self.delete_files(&indices)?;
                (
                    None,
                    format!("已删除 {} · {} 个文件", path.join("/"), indices.len()),
                )
            }
            FileChange::AddTexture {
                path,
                mut data,
                encoding,
                mut attributes,
            } => {
                let path = self.check_file_path(&path, None)?;
                if texture_edit::import_kind(&path) != Some(TextureImport::Raw) {
                    return Err("纹理路径必须以 .ptx 结尾".into());
                }
                self.validate_texture_ids()?;
                let record = &self.packet.record.info;
                let id = record.ptx_number;
                let global = record
                    .ptx_before_number
                    .checked_add(id)
                    .map(|index| index as usize)
                    .filter(|index| *index <= self.ptx.len())
                    .ok_or("找不到新纹理的全局 PTX 插入位置")?;
                if let Some(encoding) = encoding {
                    data = texture_edit::encode(
                        data,
                        &mut attributes,
                        encoding,
                        &self.archive,
                        &self.ptx,
                    )
                    .await?;
                }
                let info =
                    attributes.into_info(self.archive.header.ptx_info_each_length, global)?;
                attributes.validate(&data)?;
                #[cfg(target_arch = "wasm32")]
                crate::web_file::check_read_size(
                    self.packet
                        .files
                        .iter()
                        .fold(data.len(), |sum, file| sum.saturating_add(file.data.len())),
                )?;
                self.ptx.insert(global, info);
                self.reindex_textures_from(global)?;
                delta = 1;
                files.extend(self.packet.files.iter().cloned());
                let focus = RowSelection::File(files.len());
                files.push(UnpackedFile {
                    path: path.clone(),
                    data,
                    is_part1: true,
                    part1_info: Some(Part1Extra {
                        id,
                        width: attributes.width,
                        height: attributes.height,
                    }),
                });
                (Some(focus), format!("已新增纹理 {path}"))
            }
            FileChange::Properties {
                index,
                path,
                texture,
            } => {
                let original = self.file(index)?;
                let path = self.check_file_path(&path, Some(index))?;
                let previous = TextureAttributes::for_file(&self.packet, original, &self.ptx);
                let changed_metadata = texture.filter(|attributes| Some(*attributes) != previous);
                let changed_path = path != normalize_archive_path(&original.path);
                let selection = Some(RowSelection::File(index));
                if !changed_path && changed_metadata.is_none() {
                    return Ok(self.empty_folder_commit(selection, "文件属性未改变".into()));
                }
                let info = if let Some(attributes) = changed_metadata {
                    let local = original.part1_info.as_ref().ok_or("纹理缺少 Part 1 属性")?;
                    let global = self.global_texture(local.id)?;
                    let info =
                        attributes.into_info(self.archive.header.ptx_info_each_length, global)?;
                    attributes.validate(&original.data)?;
                    Some((
                        global,
                        info,
                        Part1Extra {
                            id: local.id,
                            width: attributes.width,
                            height: attributes.height,
                        },
                    ))
                } else {
                    None
                };
                files.extend(self.packet.files.iter().cloned());
                files[index].path.clone_from(&path);
                if let Some((global, info, local)) = info {
                    files[index].part1_info = Some(local);
                    self.ptx[global] = info;
                }
                (selection, format!("已修改 {path} 的属性"))
            }
            FileChange::CreateDirectory { .. } => unreachable!(),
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
            packed: true,
            message: format!("{message} · 尚未保存"),
        })
    }

    fn empty_folder_commit(self, focus: Option<RowSelection>, message: String) -> FileCommit {
        FileCommit {
            edit: self,
            focus,
            packed: false,
            message,
        }
    }

    fn check_directory(&self, path: &[String]) -> Result<(), String> {
        if path.is_empty()
            || self.packet.directory_index.has_directory(path)
            || self
                .directories
                .iter()
                .any(|directory| directory.starts_with(path))
        {
            Ok(())
        } else {
            Err("文件夹已不存在".into())
        }
    }

    fn check_sibling(
        &self,
        parent: &[String],
        name: &str,
        excluded: Option<&[String]>,
    ) -> Result<(), String> {
        let collision = self.packet.directory_index.items_with_virtual(parent, self.directories.iter()).iter().any(|item| {
            !matches!(item, BrowserItem::Directory { path, .. } if excluded == Some(path.as_slice())) && item.name().eq_ignore_ascii_case(name)
        });
        if collision {
            Err(format!("{name} 已存在"))
        } else {
            Ok(())
        }
    }

    fn check_file_path(&self, path: &str, except: Option<usize>) -> Result<String, String> {
        let input = path.trim();
        for component in input
            .split(['/', '\\'])
            .filter(|component| !component.is_empty())
        {
            check_leaf(component)?;
        }
        let path = normalize_archive_path(input);
        if path.is_empty() {
            return Err("文件路径不能为空".into());
        }
        let key = path.to_ascii_lowercase();
        let below = |path: &str, directory: &str| {
            path.strip_prefix(directory)
                .is_some_and(|suffix| suffix.starts_with('/'))
        };
        let conflict = self.packet.files.iter().enumerate().any(|(index, file)| {
            let previous = path_key(&file.path);
            Some(index) != except
                && (previous == key || below(&previous, &key) || below(&key, &previous))
        }) || self.directories.iter().any(|path| {
            let directory = path.join("/").to_ascii_lowercase();
            key == directory || below(&directory, &key)
        });
        if conflict {
            Err(format!("{path} 已存在或与现有路径冲突"))
        } else {
            Ok(path)
        }
    }

    fn delete_files(
        &mut self,
        indices: &BTreeSet<usize>,
    ) -> Result<(Vec<UnpackedFile>, i64), String> {
        let mut locals = BTreeSet::new();
        for &index in indices {
            let file = self.file(index)?;
            if file.is_part1 {
                locals.insert(file.part1_info.as_ref().ok_or("纹理缺少 Part 1 属性")?.id);
            }
        }
        let locals: Vec<_> = locals.into_iter().collect();
        if !locals.is_empty() {
            self.validate_texture_ids()?;
            let globals = locals
                .iter()
                .map(|id| self.global_texture(*id))
                .collect::<Result<BTreeSet<_>, _>>()?;
            let mut global = 0;
            self.ptx.retain(|_| {
                let keep = !globals.contains(&global);
                global += 1;
                keep
            });
            self.reindex_textures_from(*globals.first().expect("at least one deleted texture"))?;
        }
        let kept = self
            .packet
            .files
            .iter()
            .enumerate()
            .filter(|(index, _)| !indices.contains(index))
            .map(|(_, file)| {
                let mut file = file.clone();
                if let Some(info) = file.part1_info.as_mut() {
                    let shift = locals.partition_point(|id| *id < info.id) as u32;
                    info.id -= shift;
                }
                file
            })
            .collect();
        Ok((kept, -(locals.len() as i64)))
    }

    fn reindex_textures_from(&mut self, start: usize) -> Result<(), String> {
        for (index, info) in self.ptx.iter_mut().enumerate().skip(start) {
            info.ptx_index = i32::try_from(index).map_err(|_| "全局 PTX 序号超过 i32")?;
        }
        Ok(())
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

fn check_directory_name(name: &str) -> Result<(), String> {
    check_leaf(name)?;
    if name.len() >= 128 {
        Err("文件夹名称必须少于 128 字节".into())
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
        fixture_bytes(name, crate::edit_fixture::bytes())
    }

    fn fixture_bytes(name: &str, bytes: Vec<u8>) -> FileEdit {
        let archive = Arc::new(open_memory("original.rsb".into(), bytes).unwrap());
        FileEdit {
            packet: Arc::new(loaded(&archive, name)),
            ptx: archive.ptx_infos.as_ref().clone(),
            archive,
            edits: PacketEdits::new(),
            directories: VirtualDirectories::new(),
        }
    }

    #[test]
    fn virtual_folder_only_becomes_part_of_the_archive_when_it_has_files() {
        pollster::block_on(async {
            let source = fixture("Data_Common");
            let created = source
                .apply(FileChange::CreateDirectory {
                    parent: vec![],
                    name: "Draft".into(),
                })
                .await
                .unwrap();
            assert!(!created.packed);
            assert!(created.edit.edits.is_empty());
            let added = created
                .edit
                .apply(FileChange::Add {
                    directory: vec!["Draft".into()],
                    files: vec![AddedFile {
                        name: "contents.txt".into(),
                        data: b"unchanged bytes".to_vec(),
                    }],
                })
                .await
                .unwrap();
            let renamed = added
                .edit
                .apply(FileChange::RenameDirectory {
                    path: vec!["Draft".into()],
                    name: "Saved".into(),
                })
                .await
                .unwrap();
            assert!(renamed.packed);
            let loaded = loaded(&saved(&renamed.edit), "Data_Common");
            assert!(
                loaded
                    .files
                    .iter()
                    .any(|file| file.path.eq_ignore_ascii_case("Saved/contents.txt")
                        && file.data == b"unchanged bytes")
            );
            assert!(
                !loaded
                    .files
                    .iter()
                    .any(|file| file.path.to_ascii_lowercase().starts_with("draft/"))
            );
        });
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
    fn mixed_deletion_deduplicates_descendants_and_keeps_unselected_siblings() {
        pollster::block_on(async {
            let mut edit = fixture("Data_Common")
                .apply(FileChange::Add {
                    directory: vec![],
                    files: vec![
                        AddedFile {
                            name: "memo.txt".into(),
                            data: vec![42],
                        },
                        AddedFile {
                            name: "keep.bin".into(),
                            data: vec![99],
                        },
                    ],
                })
                .await
                .unwrap()
                .edit;
            let index = |name: &str| {
                edit.packet
                    .files
                    .iter()
                    .position(|file| file.path.eq_ignore_ascii_case(name))
                    .unwrap()
            };
            let config = index("data/config.txt");
            let folder = archive_path_components(&edit.packet.files[config].path)[..1].to_vec();
            edit.directories
                .insert(vec!["draft".into(), "empty".into()]);
            edit.directories.insert(vec!["other".into()]);
            let targets = BTreeSet::from([
                RowSelection::Directory(folder),
                RowSelection::File(config),
                RowSelection::Directory(vec!["draft".into()]),
                RowSelection::File(index("memo.txt")),
            ]);
            assert_eq!(
                selected_file_indices(&edit.packet, &targets).unwrap().len(),
                2
            );
            let result = edit
                .apply(FileChange::DeleteMany { targets })
                .await
                .unwrap();
            assert!(result.packed);
            assert_eq!(
                result.edit.directories,
                BTreeSet::from([vec!["other".to_string()]])
            );
            let kept = loaded(&saved(&result.edit), "Data_Common");
            assert_eq!(kept.files.len(), 1);
            assert!(kept.files[0].path.eq_ignore_ascii_case("keep.bin"));
            assert_eq!(kept.files[0].data, [99]);
        });
    }

    #[test]
    fn deleting_only_virtual_folders_does_not_repack_or_dirty_the_archive() {
        let mut edit = fixture("Data_Common");
        let packet = edit.packet.clone();
        edit.directories = BTreeSet::from([vec!["first".into()], vec!["second".into()]]);
        let targets = edit
            .directories
            .iter()
            .cloned()
            .map(RowSelection::Directory)
            .collect();
        let result = pollster::block_on(edit.apply(FileChange::DeleteMany { targets })).unwrap();
        assert!(!result.packed);
        assert!(result.edit.edits.is_empty());
        assert!(result.edit.directories.is_empty());
        assert!(Arc::ptr_eq(&packet, &result.edit.packet));
    }

    #[test]
    fn rejects_invalid_targets_in_a_file_batch() {
        for target in [
            RowSelection::Packet(0),
            RowSelection::File(usize::MAX),
            RowSelection::Directory(vec![]),
            RowSelection::Directory(vec!["missing".into()]),
        ] {
            let targets = BTreeSet::from([RowSelection::File(0), target]);
            assert!(
                pollster::block_on(
                    fixture("Data_Common").apply(FileChange::DeleteMany { targets })
                )
                .is_err()
            );
        }
    }

    #[test]
    fn deleting_a_texture_subtree_reindexes_several_local_ids_and_later_packets() {
        pollster::block_on(async {
            let source = fixture_bytes("Textures_768", crate::edit_fixture::wide_preview_bytes());
            let mut folder = archive_path_components(&source.packet.files[0].path);
            folder.pop();
            let wide = loaded(&source.archive, "Preview_Wide");
            let attrs = TextureAttributes {
                width: 4,
                height: 4,
                format: 0,
                pitch: 16,
                ..Default::default()
            };
            let raw = [9, 21, 63, 255].repeat(16);
            let duplicate = source
                .apply(FileChange::AddTexture {
                    path: join_archive_path(&folder, "raw.ptx"),
                    data: raw.clone(),
                    encoding: None,
                    attributes: attrs,
                })
                .await
                .unwrap()
                .edit;
            let fresh = duplicate
                .apply(FileChange::AddTexture {
                    path: "keep/retained.ptx".into(),
                    data: raw.clone(),
                    encoding: None,
                    attributes: attrs,
                })
                .await
                .unwrap()
                .edit;
            let edited = fresh
                .apply(FileChange::Properties {
                    index: 2,
                    path: "keep/reviewed.ptx".into(),
                    texture: Some(TextureAttributes {
                        width: 2,
                        height: 8,
                        pitch: 8,
                        alpha_format: Some(100),
                        ..attrs
                    }),
                })
                .await
                .unwrap()
                .edit;
            assert_eq!(
                edited.archive.packets[wide.record.index]
                    .info
                    .ptx_before_number,
                3
            );
            let result = edited
                .apply(FileChange::DeleteDirectory { path: folder })
                .await
                .unwrap()
                .edit;
            let rebuilt = saved(&result);
            let file = loaded(&rebuilt, "Textures_768");
            assert_eq!(file.files.len(), 1);
            assert_eq!(file.files[0].data, raw);
            assert!(file.files[0].path.eq_ignore_ascii_case("keep/reviewed.ptx"));
            let local = file.files[0].part1_info.as_ref().unwrap();
            assert_eq!((local.id, local.width, local.height), (0, 2, 8));
            let info = &rebuilt.ptx_infos[0];
            assert_eq!(
                (info.ptx_index, info.pitch, info.alpha_format),
                (0, 8, Some(100))
            );
            let after = loaded(&rebuilt, "Preview_Wide");
            assert_eq!(after.record.info.ptx_before_number, 1);
            assert_eq!(&*after.raw, &*wide.raw);
        });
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
