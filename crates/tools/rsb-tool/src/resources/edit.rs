#[cfg(not(target_arch = "wasm32"))]
use crate::resources::manifest_edit::DefinitionJob;
#[cfg(target_arch = "wasm32")]
use crate::web::resource_edit::EditWorker;
use crate::{
    archive::domain::{ArchiveDocument, PacketDocument},
    archive::editing::{self, AddedFile, PacketEdits, RemovedPackets},
    resources::actions::can_extract,
    resources::manifest_edit::DefinitionChange,
    resources::{self, AtlasRegion, MappedResource, MappingState, ResourceCatalog, ResourceEntry},
};
use rsb_archive::{RsbPtxInfo, UnpackedFile};

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
use std::{
    collections::{BTreeMap, BTreeSet},
    io::Cursor,
    sync::Arc,
};

#[derive(Clone, Copy, PartialEq)]
pub enum ResourceEditMode {
    Edit,
    Add,
    Replace,
    Delete,
}

#[derive(Clone)]
pub struct ResourceDraft {
    pub mode: ResourceEditMode,
    before: Option<ResourceEntry>,
    pub entry: ResourceEntry,
    pub coordinates: [String; 4],
}

impl ResourceDraft {
    pub fn new(mode: ResourceEditMode, entry: ResourceEntry) -> Self {
        let region = entry.region.clone().unwrap_or_default();
        Self {
            mode,
            before: (mode != ResourceEditMode::Add).then(|| entry.clone()),
            entry,
            coordinates: [region.x, region.y, region.width, region.height].map(|n| n.to_string()),
        }
    }

    pub fn change(&self, replacement: Option<AddedFile>) -> Result<ResourceChange, String> {
        if self.mode == ResourceEditMode::Replace && replacement.is_none() {
            return Err("请先选择替换文件".into());
        }
        let mut entry = self.entry.clone();
        if matches!(self.mode, ResourceEditMode::Edit | ResourceEditMode::Add) {
            entry.region = if entry.parent.is_empty() {
                None
            } else {
                let values = self
                    .coordinates
                    .iter()
                    .map(|v| {
                        v.parse::<u32>()
                            .map_err(|_| "图集坐标必须是非负整数".to_string())
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                Some(AtlasRegion {
                    x: values[0],
                    y: values[1],
                    width: values[2],
                    height: values[3],
                })
            };
        }
        Ok(ResourceChange {
            before: self.before.clone(),
            after: (self.mode != ResourceEditMode::Delete).then_some(entry),
            replacement,
        })
    }
}

#[derive(Clone)]
pub struct ResourceChange {
    pub before: Option<ResourceEntry>,
    pub after: Option<ResourceEntry>,
    pub replacement: Option<AddedFile>,
}

#[derive(Clone)]
pub struct ResourceCommit {
    pub identity: usize,
    pub before_metadata: Option<Arc<Vec<u8>>>,
    pub before_edits: PacketEdits,
    pub before_removed: RemovedPackets,
    pub before_ptx: Vec<RsbPtxInfo>,
    pub edits: PacketEdits,
    pub ptx: Vec<RsbPtxInfo>,
    pub metadata: Option<Arc<Vec<u8>>>,
    /// None for content-only replacements.
    pub updated_manifests: Option<usize>,
}

fn same_key(a: &ResourceEntry, b: &ResourceEntry) -> bool {
    a.id.eq_ignore_ascii_case(&b.id)
        && a.subgroup.eq_ignore_ascii_case(&b.subgroup)
        && a.resolution == b.resolution
        && a.language.eq_ignore_ascii_case(&b.language)
}

pub fn validate(change: &ResourceChange, catalog: &ResourceCatalog) -> Result<(), String> {
    if change
        .replacement
        .as_ref()
        .is_some_and(|file| file.data.len() > 128 * 1024 * 1024)
    {
        return Err("替换文件不能超过 128 MiB".into());
    }
    if change.before.is_none() && change.after.is_none() {
        return Err("没有资源编辑内容".into());
    }
    // Physical/unlisted files have no logical ID. Content replacement must not
    // require creating a definition or normalizing the existing manifest first.
    if change.before == change.after {
        if change.replacement.is_none() {
            return Err("没有需要应用的修改".into());
        }
        return if catalog.rows.iter().any(|row| {
            change.before.as_ref() == Some(&row.entry)
                && crate::resources::actions::can_extract(row)
        }) {
            Ok(())
        } else {
            Err("资源内容必须能够唯一定位到包内文件".into())
        };
    }
    if let Some(before) = &change.before
        && catalog.rows.iter().any(|row| {
            row.state != MappingState::Unlisted
                && same_key(&row.entry, before)
                && row.entry != *before
        })
    {
        return Err("源清单存在同 ID 的冲突定义，不能安全同步；请先在清单编辑器中消除冲突".into());
    }
    if let Some(after) = &change.after {
        for (name, value) in [
            ("ID", &after.id),
            ("资源组", &after.group),
            ("子组", &after.subgroup),
        ] {
            if value.trim().is_empty()
                || value != value.trim()
                || value.chars().any(char::is_control)
            {
                return Err(format!("{name} 不能为空、包含控制字符或首尾空格"));
            }
        }
        if after.path.starts_with(['/', '\\'])
            || after.path.split(['/', '\\']).any(|p| p == "..")
            || after.path.contains(':')
            || after.path.chars().any(char::is_control)
        {
            return Err("逻辑路径必须是安全的归档相对路径".into());
        }
        if after.atlas && !after.parent.is_empty() {
            return Err("资源不能同时是图集和图集子图".into());
        }
        if !after.parent.is_empty() && after.parent.eq_ignore_ascii_case(&after.id) {
            return Err("资源不能把自己设置为父图集".into());
        }
        if after.atlas && after.kind != "Image" {
            return Err("父图集必须使用 Image 类型".into());
        }
        if !after.parent.is_empty()
            && (after.kind != "Image"
                || after.region.as_ref().is_none_or(|r| {
                    r.width == 0
                        || r.height == 0
                        || r.x.checked_add(r.width).is_none()
                        || r.y.checked_add(r.height).is_none()
                }))
        {
            return Err("图集子图需要 Image 类型和有效的裁剪区域".into());
        }
        if !after.resolution.is_empty() && after.resolution.parse::<u32>().is_err() {
            return Err("分辨率必须为非负整数或留空，0 表示默认值".into());
        }
        if after.language.len() > 4 || !after.language.is_ascii() {
            return Err("语言代码最多为 4 个 ASCII 字符".into());
        }
        if catalog
            .rows
            .iter()
            .filter(|r| r.state != MappingState::Unlisted)
            .any(|r| same_key(&r.entry, after) && change.before.as_ref() != Some(&r.entry))
        {
            return Err("目标子组/分辨率/语言中已有同 ID 的资源，请先解决冲突".into());
        }
    }
    if let Some(before) = &change.before {
        let children = catalog.rows.iter().any(|r| {
            r.entry.parent.eq_ignore_ascii_case(&before.id)
                && r.entry.subgroup.eq_ignore_ascii_case(&before.subgroup)
                && r.entry.resolution == before.resolution
        });
        if children
            && change.after.as_ref().is_none_or(|after| {
                after.subgroup != before.subgroup
                    || after.group != before.group
                    || after.resolution != before.resolution
                    || after.language != before.language
                    || !after.atlas
                    || after.kind != "Image"
            })
        {
            return Err(
                "这个图集仍有子图引用，不能删除、移组或改成非图集；请先处理子图定义".into(),
            );
        }
    }
    Ok(())
}

struct PacketDraft {
    original: Arc<PacketDocument>,
    files: Vec<UnpackedFile>,
}

/// Edits require every original file so the transaction can repack the RSG.
async fn edit_target(
    archive: &Arc<ArchiveDocument>,
    edits: &PacketEdits,
    removed: &RemovedPackets,
    row: &MappedResource,
) -> Result<(Arc<PacketDocument>, usize), String> {
    if !can_extract(row) {
        return Err(format!(
            "Resource {} has no unique extractable file ({:?})",
            row.entry.id, row.state
        ));
    }
    let location = &row.locations[0];
    if removed.contains(&location.packet_index) {
        return Err("所属 RSG 已移除，请重新扫描".into());
    }
    let packet = packet(archive, edits, location.packet_index).await?;
    let path = rsb_archive::path_key(&location.path);
    let mut matches = packet
        .files
        .iter()
        .enumerate()
        .filter(|(_, f)| rsb_archive::path_key(&f.path) == path);
    let index = match (matches.next(), matches.next()) {
        (Some((index, _)), None) => index,
        _ => return Err("包内路径缺失或有重名，请重新扫描".into()),
    };
    Ok((packet, index))
}

async fn packet(
    archive: &Arc<ArchiveDocument>,
    edits: &PacketEdits,
    index: usize,
) -> Result<Arc<PacketDocument>, String> {
    if let Some(edit) = edits.get(&index) {
        return Ok(edit.document.clone());
    }
    crate::processing::load_manifest_packet(archive.clone(), index)
        .await
        .map(Arc::new)
}

pub async fn apply(
    archive: Arc<ArchiveDocument>,
    edits: PacketEdits,
    removed: RemovedPackets,
    ptx: Vec<RsbPtxInfo>,
    catalog: Arc<ResourceCatalog>,
    change: ResourceChange,
) -> Result<ResourceCommit, String> {
    validate(&change, &catalog)?;
    let mut commit = ResourceCommit {
        identity: archive.identity(),
        before_metadata: archive.metadata_override.clone(),
        before_edits: edits.clone(),
        before_removed: removed.clone(),
        before_ptx: ptx.clone(),
        edits: edits.clone(),
        ptx,
        metadata: archive.metadata_override.clone(),
        updated_manifests: None,
    };
    let mut drafts = BTreeMap::<usize, PacketDraft>::new();
    #[cfg(target_arch = "wasm32")]
    let mut worker = EditWorker::default();
    let definition_changed = change.before != change.after;
    if definition_changed
        && let Some(after) = &change.after
        && change.before.as_ref().is_none_or(|before| {
            before.parent != after.parent
                || before.region != after.region
                || before.subgroup != after.subgroup
                || before.resolution != after.resolution
                || before.language != after.language
        })
    {
        validate_region(&archive, &edits, &removed, &commit.ptx, &catalog, after).await?;
    }
    if definition_changed {
        let mut indices = resources::physical_files(&archive, &edits, &removed)
            .into_iter()
            .filter(|f| resources::is_manifest_path(&f.path))
            .map(|f| f.packet_index)
            .collect::<BTreeSet<_>>();
        indices.extend(
            archive
                .packets
                .iter()
                .filter(|p| {
                    p.info.name.to_ascii_uppercase().contains("MANIFEST")
                        && !removed.contains(&p.index)
                })
                .map(|p| p.index),
        );
        #[cfg(not(target_arch = "wasm32"))]
        let mut job = DefinitionJob::default();
        for index in indices {
            let packet = packet(&archive, &edits, index).await?;
            for (file_index, file) in packet
                .files
                .iter()
                .enumerate()
                .filter(|(_, f)| resources::is_manifest_path(&f.path))
            {
                #[cfg(not(target_arch = "wasm32"))]
                job.add(index, file_index, &file.path, &file.data)?;
                #[cfg(target_arch = "wasm32")]
                worker
                    .add(index, file_index, &file.path, &file.data)
                    .await?;
            }
            drafts.insert(
                index,
                PacketDraft {
                    files: packet.files.as_ref().clone(),
                    original: packet,
                },
            );
        }
        let definition = DefinitionChange {
            before: change.before.clone(),
            after: change.after.clone(),
        };
        let metadata = archive.metadata_bytes()?;
        #[cfg(not(target_arch = "wasm32"))]
        let patches = job.apply(&definition, &metadata)?;
        #[cfg(target_arch = "wasm32")]
        let patches = worker.apply(&definition, &metadata).await?;
        commit.updated_manifests =
            Some(patches.files.len() + usize::from(patches.metadata.is_some()));
        for patch in patches.files {
            let file = drafts
                .get_mut(&patch.packet)
                .and_then(|draft| draft.files.get_mut(patch.file))
                .ok_or("已修改的清单索引已失效")?;
            file.data = patch.data;
        }
        if let Some(metadata) = patches.metadata {
            commit.metadata = Some(Arc::new(metadata));
        }
    }

    if let Some(replacement) = &change.replacement {
        let entry = change.after.as_ref().ok_or("删除定义时不能替换内容")?;
        let row = change
            .before
            .as_ref()
            .and_then(|e| catalog.rows.iter().find(|r| &r.entry == e))
            .cloned();
        if let Some(row) = row.filter(|r| {
            matches!(
                r.state,
                MappingState::File | MappingState::AtlasChild | MappingState::Unlisted
            )
        }) {
            replace_content(
                &archive,
                &edits,
                &removed,
                &mut drafts,
                &mut commit.ptx,
                &row,
                replacement,
            )
            .await?;
        } else if !entry.parent.is_empty() {
            return Err("新增子图请先保存定义，再替换它的图片内容".into());
        } else {
            let candidates = editing::visible_packet_records(&archive, &edits, &removed)
                .into_iter()
                .filter(|r| r.info.name.eq_ignore_ascii_case(&entry.subgroup))
                .collect::<Vec<_>>();
            if candidates.len() != 1 {
                return Err("添加文件需选择唯一且已存在的 RSG 子组".into());
            }
            let index = candidates[0].index;
            if let std::collections::btree_map::Entry::Vacant(entry) = drafts.entry(index) {
                let packet = packet(&archive, &edits, index).await?;
                entry.insert(PacketDraft {
                    files: packet.files.as_ref().clone(),
                    original: packet,
                });
            }
            let draft = drafts.get_mut(&index).unwrap();
            let path = entry.path.clone();
            if path.is_empty() || !path.rsplit('/').next().unwrap_or("").contains('.') {
                return Err("添加实际文件时，逻辑路径必须包含文件扩展名".into());
            }
            if draft
                .files
                .iter()
                .any(|f| resources::normalize_path(&f.path) == resources::normalize_path(&path))
            {
                return Err("子组中已有相同路径，不能覆盖".into());
            }
            if path.to_ascii_lowercase().ends_with(".ptx") {
                return Err("新增 PTX 请使用文件浏览视图的“添加纹理”；此处可添加普通文件或已有图集的子图定义".into());
            }
            draft.files.push(UnpackedFile {
                path,
                data: replacement.data.clone(),
                is_part1: false,
                part1_info: None,
            });
        }
    }
    let mut packer = editing::PacketPacker::new(&archive);
    for (_, draft) in drafts {
        if draft
            .files
            .iter()
            .zip(draft.original.files.iter())
            .all(|(a, b)| a.path == b.path && a.data == b.data)
            && draft.files.len() == draft.original.files.len()
        {
            continue;
        }
        let header = draft.original.header()?;
        let name = draft.original.record.info.name.clone();
        let rebuilt = packer
            .repack(
                &draft.original,
                name,
                header.version,
                header.flags,
                draft.files,
            )
            .await?;
        editing::record_edit(&mut commit.edits, &draft.original, rebuilt);
    }
    Ok(commit)
}

async fn validate_region(
    archive: &Arc<ArchiveDocument>,
    edits: &PacketEdits,
    removed: &RemovedPackets,
    ptx: &[RsbPtxInfo],
    catalog: &ResourceCatalog,
    after: &ResourceEntry,
) -> Result<(), String> {
    if after.parent.is_empty() {
        return Ok(());
    }
    let candidates = catalog
        .rows
        .iter()
        .filter(|r| {
            r.entry.id.eq_ignore_ascii_case(&after.parent)
                && r.entry.subgroup.eq_ignore_ascii_case(&after.subgroup)
                && r.entry.resolution == after.resolution
                && r.entry.language.eq_ignore_ascii_case(&after.language)
                && r.entry.parent.is_empty()
                && r.entry.kind == "Image"
        })
        .collect::<Vec<_>>();
    if candidates.len() != 1 {
        return Err("父图集必须在同一子组、分辨率和语言中存在且唯一".into());
    }
    let mut document = archive.as_ref().clone();
    document.ptx_infos = Arc::new(ptx.to_vec());
    let (packet, index) = edit_target(archive, edits, removed, candidates[0]).await?;
    let file = &packet.files[index];
    let (width, height) = if file.is_part1 {
        let metadata = document
            .texture_metadata(&packet.record, file)
            .ok_or("父图集缺少 PTX 元数据")?;
        (metadata.width, metadata.height)
    } else {
        image::ImageReader::new(Cursor::new(&file.data))
            .with_guessed_format()
            .map_err(|e| e.to_string())?
            .into_dimensions()
            .map_err(|e| e.to_string())?
    };
    let region = after.region.as_ref().ok_or("子图缺少裁剪范围")?;
    if u64::from(region.x) + u64::from(region.width) > u64::from(width)
        || u64::from(region.y) + u64::from(region.height) > u64::from(height)
    {
        return Err(format!("裁剪范围超出父图集 {width} × {height} 像素"));
    }
    Ok(())
}

async fn replace_content(
    archive: &Arc<ArchiveDocument>,
    edits: &PacketEdits,
    removed: &RemovedPackets,
    drafts: &mut BTreeMap<usize, PacketDraft>,
    ptx: &mut [RsbPtxInfo],
    row: &MappedResource,
    replacement: &AddedFile,
) -> Result<(), String> {
    let mut current = archive.as_ref().clone();
    current.ptx_infos = Arc::new(ptx.to_vec());
    let current = Arc::new(current);
    let (packet, index) = edit_target(&current, edits, removed, row).await?;
    let file = &packet.files[index];
    let data = if file.is_part1 || row.state == MappingState::AtlasChild || row.entry.atlas {
        let region = if row.state == MappingState::AtlasChild {
            Some(row.entry.region.clone().ok_or("子图缺少裁剪区域")?)
        } else {
            None
        };
        let source = crate::processing::ResourceImageFile::new(&current, packet.clone(), index)?;
        match crate::processing::replace_resource_image(source, &replacement.data, region).await? {
            rsb_preview_worker::ResourceImageReplacement::Png(png) => png.bytes,
            rsb_preview_worker::ResourceImageReplacement::Ptx(encoded) => {
                let metadata = current
                    .texture_metadata(&packet.record, file)
                    .ok_or("PTX 元数据缺失")?;
                let info = ptx
                    .get_mut(metadata.global_index)
                    .ok_or("PTX 元数据索引已失效")?;
                info.format = encoded.format;
                info.pitch = encoded.pitch;
                info.alpha_size = encoded.alpha_size;
                info.alpha_format = encoded.alpha_format;
                encoded.data
            }
        }
    } else {
        replacement.data.clone()
    };
    let draft = drafts
        .entry(packet.record.index)
        .or_insert_with(|| PacketDraft {
            files: packet.files.as_ref().clone(),
            original: packet.clone(),
        });
    draft.files[index].data = data;
    Ok(())
}
