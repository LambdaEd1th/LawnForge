//! Read-only extraction over the logical catalog. All actions use the same resolver.
use crate::archive::domain::{ArchiveDocument, PacketDocument};
use crate::archive::editing::{PacketEdits, RemovedPackets};
use crate::processing::{ResourceImageFile, ResourceImages};
use crate::resources::{
    AtlasRegion, MappedResource, MappingState, ResourceCatalog, ResourceEntry, ResourceLocation,
    normalize_path,
};
use image::RgbaImage;
pub use lawnforge_handoff::ToolFile as ResourceFile;
use lawnforge_handoff::{EntryAction, ToolKind};
pub use rsb_preview_worker::ResourcePng;
use std::collections::{BTreeSet, HashMap};
#[cfg(test)]
use std::io::Cursor;
use std::io::{Seek, Write};
use std::sync::Arc;

use lawnforge_archive::export::MAX_EXPORT_BYTES;

pub fn can_extract(row: &MappedResource) -> bool {
    row.locations.len() == 1
        && matches!(
            row.state,
            MappingState::File | MappingState::AtlasChild | MappingState::Unlisted
        )
}

pub fn can_preview(row: &MappedResource) -> bool {
    can_extract(row) && entry_action(row) == EntryAction::Image
}

/// Physical paths protect against misleading manifest aliases. Atlas children
/// keep using the crop-aware reader even if they have no filename extension.
pub fn entry_action(row: &MappedResource) -> EntryAction {
    let path = row
        .locations
        .first()
        .map_or("", |location| location.path.as_str());
    let physical = EntryAction::from_path(path);
    let logical = if row.entry.path == path {
        physical
    } else {
        EntryAction::from_path(&row.entry.path)
    };
    if physical == EntryAction::Archive
        || logical == EntryAction::Archive
        || row.entry.kind.eq_ignore_ascii_case("SoundBank")
        || row.entry.kind.eq_ignore_ascii_case("DecodedSoundBank")
    {
        return EntryAction::Archive;
    }
    if uses_texture_metadata(row) {
        return EntryAction::Image;
    }
    if row.entry.kind.eq_ignore_ascii_case("PopAnim") {
        return EntryAction::Tool(ToolKind::Pam);
    }
    if physical == EntryAction::Unknown {
        logical
    } else {
        physical
    }
}

/// RSB texture dimensions, channel order and atlas coordinates do not exist
/// in a standalone raster payload. These rows need the catalog-aware reader.
pub fn uses_texture_metadata(row: &MappedResource) -> bool {
    row.state == MappingState::AtlasChild
        || row.entry.atlas
        || row
            .locations
            .first()
            .and_then(|file| file.path.rsplit_once('.'))
            .is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("ptx"))
}

pub fn output_path(row: &MappedResource) -> String {
    let physical = row
        .locations
        .first()
        .map(|location| location.path.as_str())
        .unwrap_or("");
    let path = if row.entry.path.is_empty() {
        physical
    } else {
        &row.entry.path
    };
    let mut path = safe_path(path, &row.entry.id);
    if row.state == MappingState::AtlasChild {
        if !path.to_ascii_lowercase().ends_with(".png") {
            path.push_str(".png");
        }
    } else if let Some(extension) = physical
        .rsplit('/')
        .next()
        .unwrap_or(physical)
        .rsplit_once('.')
        .map(|(_, ext)| ext)
        && !path
            .to_ascii_lowercase()
            .ends_with(&format!(".{}", extension.to_ascii_lowercase()))
    {
        path.push('.');
        path.push_str(&extension.to_ascii_lowercase());
    }
    path
}

pub fn safe_path(path: &str, fallback: &str) -> String {
    let parts = path
        .split(['/', '\\'])
        .filter(|part| !part.is_empty() && *part != "." && *part != "..")
        .map(|part| {
            part.chars()
                .map(|ch| {
                    if ch.is_control() || ":*?\"<>|".contains(ch) {
                        '_'
                    } else {
                        ch
                    }
                })
                .collect::<String>()
        })
        .collect::<Vec<_>>();
    if parts.is_empty() {
        if fallback.is_empty() {
            "resource.bin".into()
        } else {
            safe_path(fallback, "")
        }
    } else {
        parts.join("/")
    }
}

/// A single packet and atlas are cached, keeping memory bounded for large RSBs.
pub struct ResourceReader {
    archive: Arc<ArchiveDocument>,
    edits: PacketEdits,
    removed: RemovedPackets,
    packet: Option<Arc<PacketDocument>>,
    atlas: Option<ResourceLocation>,
    images: ResourceImages,
}

/// A stored entry can be streamed from the cached packet without cloning its
/// entire payload. An atlas child owns just its encoded PNG.
#[derive(Clone)]
pub struct ResourceExport {
    pub name: String,
    contents: ExportContents,
}

#[derive(Clone)]
enum ExportContents {
    Packet(Arc<PacketDocument>, usize),
    Buffer(Arc<Vec<u8>>),
}

impl From<ResourceFile> for ResourceExport {
    fn from(file: ResourceFile) -> Self {
        Self {
            name: file.name,
            contents: ExportContents::Buffer(file.bytes),
        }
    }
}

impl AsRef<[u8]> for ResourceExport {
    fn as_ref(&self) -> &[u8] {
        self.bytes()
    }
}

impl ResourceExport {
    /// Preserve the physical path and binary payload, including raw PTX data.
    pub fn packet_file(packet: Arc<PacketDocument>, index: usize) -> Result<Self, String> {
        let file = packet.files.get(index).ok_or("包内文件索引已失效")?;
        Ok(Self {
            name: safe_path(&file.path, "entry.bin"),
            contents: ExportContents::Packet(packet, index),
        })
    }

    pub fn raw_packet(name: &str, bytes: Arc<Vec<u8>>) -> Self {
        Self {
            name: format!("{}.rsg", safe_path(name, "packet")),
            contents: ExportContents::Buffer(bytes),
        }
    }

    pub async fn raster_png(self) -> Result<ResourcePng, String> {
        match self.contents {
            ExportContents::Packet(packet, index) => {
                let source = ResourceImageFile::Packet {
                    packet,
                    index,
                    ptx: None,
                };
                ResourceImages::default().png(Some(source), None).await
            }
            ExportContents::Buffer(bytes) => crate::processing::raster_png(bytes).await,
        }
    }

    pub fn bytes(&self) -> &[u8] {
        match &self.contents {
            ExportContents::Packet(packet, index) => &packet.files[*index].data,
            ExportContents::Buffer(bytes) => bytes,
        }
    }

    /// Keep packet storage shared until a destination needs its own editable bytes.
    pub fn into_file(self) -> ResourceFile {
        let bytes = match self.contents {
            ExportContents::Packet(packet, index) => packet.files[index].data.clone(),
            ExportContents::Buffer(bytes) => Arc::unwrap_or_clone(bytes),
        };
        ResourceFile::new(self.name, bytes)
    }
}

impl ResourceReader {
    pub fn new(archive: Arc<ArchiveDocument>, edits: PacketEdits, removed: RemovedPackets) -> Self {
        Self {
            archive,
            edits,
            removed,
            packet: None,
            atlas: None,
            images: ResourceImages::default(),
        }
    }

    pub(crate) async fn resolve(
        &mut self,
        row: &MappedResource,
    ) -> Result<(Arc<PacketDocument>, usize), String> {
        if !can_extract(row) {
            return Err(format!(
                "Resource {} has no unique extractable file ({:?})",
                row.entry.id, row.state
            ));
        }
        let location = &row.locations[0];
        if self.removed.contains(&location.packet_index) {
            return Err("所属 RSG 已移除，请重新扫描".into());
        }
        let packet = if let Some(edit) = self.edits.get(&location.packet_index) {
            edit.document.clone()
        } else if let Some(packet) = self
            .packet
            .as_ref()
            .filter(|packet| packet.record.index == location.packet_index)
        {
            packet.clone()
        } else {
            let packet = Arc::new(
                crate::processing::load_manifest_packet(
                    self.archive.clone(),
                    location.packet_index,
                )
                .await?,
            );
            self.packet = Some(packet.clone());
            packet
        };
        let matches = packet
            .files
            .iter()
            .enumerate()
            .filter(|(_, file)| normalize_path(&file.path) == normalize_path(&location.path))
            .map(|(index, _)| index)
            .collect::<Vec<_>>();
        if matches.len() != 1 {
            return Err("包内路径缺失或有重名，请重新扫描".into());
        }
        Ok((packet, matches[0]))
    }

    pub async fn extract(&mut self, row: &MappedResource) -> Result<ResourceFile, String> {
        Ok(self.export_entry(row).await?.into_file())
    }

    pub async fn export_entry(&mut self, row: &MappedResource) -> Result<ResourceExport, String> {
        let contents = if row.state == MappingState::AtlasChild {
            ExportContents::Buffer(Arc::new(self.png(row).await?))
        } else {
            let (packet, index) = self.resolve(row).await?;
            ExportContents::Packet(packet, index)
        };
        Ok(ResourceExport {
            name: output_path(row),
            contents,
        })
    }

    pub async fn png(&mut self, row: &MappedResource) -> Result<Vec<u8>, String> {
        Ok(self.png_with_size(row).await?.bytes)
    }

    pub async fn png_with_size(&mut self, row: &MappedResource) -> Result<ResourcePng, String> {
        if !can_preview(row) {
            return Err("此资源不是可预览的图片".into());
        }
        let region = if row.state == MappingState::AtlasChild {
            Some(row.entry.region.clone().ok_or("图集子图缺少裁剪区域")?)
        } else {
            None
        };
        let location = &row.locations[0];
        // Invalidate before awaiting: a failed or dropped load cannot leave
        // the cached location pointing at a different atlas.
        let source = if self.atlas.take().is_some_and(|key| key == *location) {
            None
        } else {
            let (packet, index) = self.resolve(row).await?;
            // A manifest can label an arbitrary packet file as a texture.
            if EntryAction::identify(&packet.files[index].data).0 == EntryAction::Archive {
                return Err("归档文件无法作为纹理预览".into());
            }
            Some(ResourceImageFile::new(&self.archive, packet, index)?)
        };
        let result = self.images.png(source, region).await;
        if result.is_ok() {
            self.atlas = Some(location.clone());
        }
        result
    }

    pub async fn pam_files(
        &mut self,
        row: &MappedResource,
        catalog: &ResourceCatalog,
        cancelled: impl FnMut() -> bool,
    ) -> Result<(Vec<ResourceFile>, Vec<String>), String> {
        let file = self.extract(row).await?;
        self.pam_with_images(file, &row.entry, catalog, cancelled)
            .await
    }

    /// Physical and logical entries both resolve atlas sprites through the
    /// manifest, but a physical handoff must keep the exact selected PAM bytes.
    pub async fn pam_with_images(
        &mut self,
        mut file: ResourceFile,
        entry: &ResourceEntry,
        catalog: &ResourceCatalog,
        mut cancelled: impl FnMut() -> bool,
    ) -> Result<(Vec<ResourceFile>, Vec<String>), String> {
        file.ensure_pam_extension();
        let pam = pam_editor_formats::decode_source(&file.name, &file.bytes)
            .map_err(|error| error.to_string())?;
        let mut files = vec![file];
        let mut warnings = Vec::new();
        let mut names = BTreeSet::new();
        let mut total = files[0].bytes.len();
        let mut companions = Vec::new();
        let images = PamImages::new(
            entry,
            catalog,
            pam.image.iter().flat_map(|image| {
                image
                    .name
                    .split('|')
                    .take(2)
                    .map(pam_editor_core::parse_image_file_name)
            }),
        );
        for image in &pam.image {
            let name = pam_editor_core::parse_image_file_name(&image.name);
            if name.is_empty() || !names.insert(normalize_path(&name)) {
                continue;
            }
            let candidate = match images.find(&name, image.size) {
                Ok(index) => Ok(index),
                Err(first) => match image.name.split_once('|') {
                    Some((_, alternate)) => images.find(
                        &pam_editor_core::parse_image_file_name(alternate),
                        image.size,
                    ),
                    None => Err(first),
                },
            };
            match candidate {
                Ok(index) => companions.push((name, index)),
                Err(error) => warnings.push(format!("{name}：{error}")),
            }
        }
        companions.sort_by(|a, b| {
            catalog.rows[a.1]
                .locations
                .cmp(&catalog.rows[b.1].locations)
                .then(a.0.cmp(&b.0))
        });
        for (name, index) in companions {
            if cancelled() {
                return Err("已取消加载 PAM 图片".into());
            }
            match self.png(&catalog.rows[index]).await {
                Ok(bytes) if total + bytes.len() <= MAX_EXPORT_BYTES => {
                    total += bytes.len();
                    files.push(ResourceFile::new(format!("{name}.png"), bytes));
                }
                Ok(_) => warnings.push(format!("{name}：图片总量超过 512 MiB，已跳过")),
                Err(error) => warnings.push(format!("{name}：{error}")),
            }
            #[cfg(target_arch = "wasm32")]
            gloo_timers::future::TimeoutFuture::new(0).await;
        }
        Ok((files, warnings))
    }
}

pub fn crop(atlas: &RgbaImage, region: &AtlasRegion) -> Result<RgbaImage, String> {
    rsb_preview_worker::crop_atlas(atlas, region).map_err(|error| error.to_string())
}

fn image_key(value: &str) -> String {
    normalize_path(value).trim_end_matches(".PNG").to_string()
}

// Index only keys referenced by this animation. A catalog may contain hundreds
// of thousands of rows, and a single animation can reference many sprites.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum ImageMatch {
    Basename,
    Path,
    Sibling,
    Id,
}

struct PamImages<'a> {
    pam: &'a ResourceEntry,
    catalog: &'a ResourceCatalog,
    matches: HashMap<String, Vec<(usize, ImageMatch)>>,
}

impl<'a> PamImages<'a> {
    fn new(
        pam: &'a ResourceEntry,
        catalog: &'a ResourceCatalog,
        names: impl Iterator<Item = String>,
    ) -> Self {
        let mut matches: HashMap<_, Vec<_>> =
            names.map(|name| (image_key(&name), Vec::new())).collect();
        if !matches.is_empty() {
            let path = normalize_path(&pam.path);
            let parent = path.rsplit_once('/').map(|(dir, _)| dir);
            for (index, row) in catalog.rows.iter().enumerate() {
                if row.entry.atlas || !can_preview(row) {
                    continue;
                }
                let id = image_key(&row.entry.id);
                if !id.is_empty()
                    && let Some(items) = matches.get_mut(&id)
                {
                    items.push((index, ImageMatch::Id));
                }
                let path = image_key(&row.entry.path);
                if path != id
                    && let Some(items) = matches.get_mut(&path)
                {
                    items.push((index, ImageMatch::Path));
                }
                // Files without a manifest have no sprite IDs. A nearby PNG is
                // preferred over a basename shared by unrelated directories.
                if row.state == MappingState::Unlisted
                    && let Some((dir, leaf)) = path.rsplit_once('/')
                    && let Some(items) = matches.get_mut(leaf)
                {
                    let kind = if Some(dir) == parent {
                        ImageMatch::Sibling
                    } else {
                        ImageMatch::Basename
                    };
                    items.push((index, kind));
                }
            }
        }
        Self {
            pam,
            catalog,
            matches,
        }
    }

    fn find(&self, name: &str, size: Option<[i32; 2]>) -> Result<usize, String> {
        let pam = self.pam;
        let mut candidates = self
            .matches
            .get(&image_key(name))
            .into_iter()
            .flatten()
            .filter_map(|&(index, match_kind)| {
                let entry = &self.catalog.rows[index].entry;
                // Explicit locale/resolution must never silently cross to a different variant.
                if !pam.language.is_empty()
                    && !entry.language.is_empty()
                    && !pam.language.eq_ignore_ascii_case(&entry.language)
                {
                    return None;
                }
                if !pam.resolution.is_empty()
                    && !entry.resolution.is_empty()
                    && pam.resolution != entry.resolution
                {
                    return None;
                }
                let dimensions = entry.region.as_ref().is_some_and(|region| {
                    size == Some([region.width as i32, region.height as i32])
                });
                let rank = (
                    match_kind,
                    entry.subgroup.eq_ignore_ascii_case(&pam.subgroup),
                    !pam.group.is_empty() && entry.group.eq_ignore_ascii_case(&pam.group),
                    entry.language.eq_ignore_ascii_case(&pam.language),
                    dimensions,
                    entry.resolution.parse::<u32>().unwrap_or_default(),
                );
                Some((rank, index))
            })
            .collect::<Vec<_>>();
        candidates.sort_unstable_by_key(|candidate| std::cmp::Reverse(candidate.0));
        let Some(&(rank, index)) = candidates.first() else {
            return Err("未找到对应图片".into());
        };
        if candidates
            .get(1)
            .is_some_and(|candidate| candidate.0 == rank)
        {
            return Err("存在多个同等优先级的图片，未自动选择".into());
        }
        Ok(index)
    }
}
pub fn find_pam_image(
    pam: &ResourceEntry,
    name: &str,
    size: Option<[i32; 2]>,
    catalog: &ResourceCatalog,
) -> Result<usize, String> {
    PamImages::new(pam, catalog, std::iter::once(name.to_owned())).find(name, size)
}

/// ZIP is built incrementally over any seekable writer. Native exports stream
/// straight to a temporary file instead of retaining the entire archive in RAM.
pub struct ResourceZip<W: Write + Seek> {
    writer: zip::ZipWriter<W>,
    names: BTreeSet<String>,
    pub count: usize,
}

impl<W: Write + Seek> ResourceZip<W> {
    pub fn new(writer: W) -> Self {
        Self {
            writer: zip::ZipWriter::new(writer),
            names: BTreeSet::new(),
            count: 0,
        }
    }
    pub fn add(&mut self, path: &str, bytes: &[u8]) -> Result<(), String> {
        self.start_entry(path, bytes.len() as u64)?;
        self.write_entry(bytes)?;
        self.count += 1;
        Ok(())
    }

    pub(crate) fn start_entry(&mut self, path: &str, size: u64) -> Result<(), String> {
        let path = safe_path(path, "resource.bin");
        let mut unique = path.clone();
        let mut suffix = 2;
        while !self.names.insert(unique.to_ascii_lowercase()) {
            let (stem, ext) = path
                .rsplit_once('.')
                .filter(|(_, ext)| !ext.contains('/'))
                .unwrap_or((&path, ""));
            unique = format!(
                "{stem} ({suffix}){}",
                if ext.is_empty() {
                    String::new()
                } else {
                    format!(".{ext}")
                }
            );
            suffix += 1;
        }
        // Most archive resources and exported PNGs are already compressed.
        self.writer
            .start_file(
                unique,
                zip::write::SimpleFileOptions::default()
                    .compression_method(zip::CompressionMethod::Stored)
                    .large_file(size >= u64::from(u32::MAX)),
            )
            .map_err(|error| error.to_string())
    }

    pub(crate) fn write_entry(&mut self, bytes: &[u8]) -> Result<(), String> {
        self.writer
            .write_all(bytes)
            .map_err(|error| error.to_string())
    }
    pub fn finish(self) -> Result<W, String> {
        self.writer.finish().map_err(|error| error.to_string())
    }
}

#[cfg(test)]
impl ResourceZip<Cursor<Vec<u8>>> {
    pub fn memory() -> Self {
        Self::new(Cursor::new(Vec::new()))
    }

    pub fn into_bytes(self) -> Result<Vec<u8>, String> {
        self.finish().map(|cursor| cursor.into_inner())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn image_row(
        id: &str,
        group: &str,
        resolution: &str,
        language: &str,
        size: u32,
    ) -> MappedResource {
        MappedResource {
            entry: ResourceEntry {
                id: id.into(),
                path: format!("images/{id}"),
                kind: "Image".into(),
                group: group.into(),
                resolution: resolution.into(),
                language: language.into(),
                parent: "ATLAS".into(),
                region: Some(AtlasRegion {
                    x: 0,
                    y: 0,
                    width: size,
                    height: size,
                }),
                ..Default::default()
            },
            state: MappingState::AtlasChild,
            locations: vec![ResourceLocation {
                packet_index: 0,
                packet_name: "packet".into(),
                path: "atlas.ptx".into(),
            }],
            parent_issue: None,
            search: String::new(),
            size: None,
        }
    }
    #[test]
    fn archives_win_over_resource_aliases_and_image_metadata() {
        let mut row = image_row("LEAF", "Plant", "768", "", 20);
        assert_eq!(entry_action(&row), EntryAction::Image);
        row.locations[0].path = "nested.obb".into();
        assert_eq!(entry_action(&row), EntryAction::Archive);
        assert!(!can_preview(&row));
        row.locations[0].path = "clip.wav".into();
        row.entry.path = "nested.bnk".into();
        assert_eq!(entry_action(&row), EntryAction::Archive);
        row.entry.path = "clip".into();
        row.state = MappingState::File;
        row.entry.kind = "SoundBank".into();
        assert_eq!(entry_action(&row), EntryAction::Archive);
        row.entry.kind = "File".into();
        assert_eq!(
            entry_action(&row),
            EntryAction::Audio(lawnforge_handoff::AudioFormat::Wav)
        );
        row.locations[0].path = "source.bin".into();
        row.entry.path = "clip.reanim.yaml".into();
        assert_eq!(entry_action(&row), EntryAction::Tool(ToolKind::Reanim));
    }

    #[test]
    fn unlisted_pngs_use_a_sibling_before_a_unique_basename() {
        let unlisted = |path: &str| {
            let mut row = image_row("", "", "", "", 4);
            row.entry = ResourceEntry {
                path: path.into(),
                ..Default::default()
            };
            row.locations[0].path = path.into();
            row.state = MappingState::Unlisted;
            row
        };
        let catalog = ResourceCatalog {
            rows: vec![
                unlisted("other/leaf.png"),
                unlisted(r"plants\LEAF.PNG"),
                unlisted("one/stem.png"),
            ],
            ..Default::default()
        };
        let mut pam = ResourceEntry {
            path: "PLANTS/sprout.pam".into(),
            ..Default::default()
        };
        assert_eq!(find_pam_image(&pam, "leaf", None, &catalog).unwrap(), 1);
        assert_eq!(find_pam_image(&pam, "stem", None, &catalog).unwrap(), 2);
        pam.path = "elsewhere.pam".into();
        assert!(find_pam_image(&pam, "leaf", None, &catalog).is_err());
    }

    #[test]
    fn pam_matching_prefers_group_size_and_explicit_variants_without_guessing_ties() {
        let mut catalog = ResourceCatalog {
            rows: vec![
                image_row("LEAF", "Other", "768", "", 20),
                image_row("LEAF", "Plant", "768", "", 20),
                image_row("LEAF", "Plant", "1536", "", 40),
            ],
            ..Default::default()
        };
        let mut pam = ResourceEntry {
            group: "Plant".into(),
            ..Default::default()
        };
        assert_eq!(
            find_pam_image(&pam, "leaf", Some([20, 20]), &catalog).unwrap(),
            1
        );
        assert_eq!(find_pam_image(&pam, "leaf", None, &catalog).unwrap(), 2);
        pam.resolution = "768".into();
        assert_eq!(
            find_pam_image(&pam, "images/leaf.png", None, &catalog).unwrap(),
            1
        );
        catalog.rows.push(catalog.rows[1].clone());
        assert!(
            find_pam_image(&pam, "leaf", None, &catalog)
                .unwrap_err()
                .contains("多个")
        );
        assert!(find_pam_image(&pam, "unrelated/leaf", None, &catalog).is_err());
        catalog.rows = vec![image_row("LEAF", "Plant", "768", "frFR", 20)];
        pam.language = "enUS".into();
        assert!(find_pam_image(&pam, "leaf", None, &catalog).is_err());
    }
    #[test]
    fn output_uses_logical_case_and_real_file_extensions() {
        let mut row = image_row("leaf", "Plant", "768", "", 20);
        assert_eq!(output_path(&row), "images/leaf.png");
        row.state = MappingState::File;
        row.entry.path = "anim/plant".into();
        row.locations[0].path = "ANIM/PLANT.PAM".into();
        assert_eq!(output_path(&row), "anim/plant.pam");
        row.entry.path.push_str(".pam");
        assert_eq!(output_path(&row), "anim/plant.pam");
    }
    #[test]
    fn crop_keeps_pixels_and_alpha_and_rejects_invalid_regions() {
        let atlas = RgbaImage::from_fn(4, 3, |x, y| image::Rgba([x as u8, y as u8, 9, 80]));
        let region = AtlasRegion {
            x: 1,
            y: 1,
            width: 2,
            height: 2,
        };
        let child = crop(&atlas, &region).unwrap();
        assert_eq!(child.dimensions(), (2, 2));
        assert_eq!(child.get_pixel(1, 1).0, [2, 2, 9, 80]);
        assert!(
            crop(
                &atlas,
                &AtlasRegion {
                    x: u32::MAX,
                    ..region
                }
            )
            .is_err()
        );
        assert!(crop(&atlas, &AtlasRegion { width: 0, ..region }).is_err());
    }
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn zip_streams_to_a_file_without_a_memory_buffer() {
        use std::io::Write as _;

        let path = std::env::temp_dir().join(format!(
            "rsb-stream-export-{}-{}.zip",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|duration| duration.as_nanos())
                .unwrap_or_default()
        ));
        let file = std::fs::File::create(&path).unwrap();
        let mut zip = ResourceZip::new(std::io::BufWriter::new(file));
        zip.add("folder/a.txt", b"hello").unwrap();
        zip.add("folder/b.txt", b"world").unwrap();
        let count = zip.count;
        let mut writer = zip.finish().unwrap();
        writer.flush().unwrap();
        drop(writer);
        let mut archive = zip::ZipArchive::new(std::fs::File::open(&path).unwrap()).unwrap();
        assert_eq!(count, 2);
        assert_eq!(archive.len(), 2);
        assert_eq!(
            archive.by_index(0).unwrap().name().unwrap().as_ref(),
            "folder/a.txt"
        );
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn zip_paths_are_safe_and_case_insensitive_collisions_survive() {
        let mut zip = ResourceZip::memory();
        zip.add("../images/a.png", b"one").unwrap();
        zip.add("images/A.png", b"two").unwrap();
        let mut read = zip::ZipArchive::new(Cursor::new(zip.into_bytes().unwrap())).unwrap();
        assert_eq!(read.len(), 2);
        assert_eq!(
            read.by_index(0).unwrap().name().unwrap().as_ref(),
            "images/a.png"
        );
        assert_eq!(
            read.by_index(1).unwrap().name().unwrap().as_ref(),
            "images/A (2).png"
        );
        assert_eq!(safe_path("C:\\..\\x\0.png", ""), "C_/x_.png");
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn exports_real_atlas_children_and_loads_pam_companions_when_available() -> Result<(), String> {
        let path = std::env::var_os("RSB_RESOURCE_REAL_SAMPLE")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| {
                std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../../../../pvz2/com.popcap.ios.PvZ2.app/main.rsb")
            });
        if !path.exists() {
            eprintln!("skipping resource action real sample test");
            return Ok(());
        }
        pollster::block_on(async {
            let archive = Arc::new(crate::archive::loader::open_native(path)?);
            let data = crate::resources::load_manifests(
                archive.clone(),
                PacketEdits::new(),
                RemovedPackets::new(),
            )
            .await;
            let physical = crate::resources::physical_files(
                &archive,
                &PacketEdits::new(),
                &RemovedPackets::new(),
            );
            let catalog = crate::resources::build_catalog(&data, &physical);
            let mut reader =
                ResourceReader::new(archive.clone(), PacketEdits::new(), RemovedPackets::new());
            let child = catalog
                .rows
                .iter()
                .find(|row| row.state == MappingState::AtlasChild)
                .ok_or("sample has no child")?;
            let child_file = reader.extract(child).await?;
            let child_png = image::load_from_memory(&child_file.bytes)
                .map_err(|error| error.to_string())?
                .into_rgba8();
            let region = child.entry.region.as_ref().unwrap();
            assert_eq!(child_png.dimensions(), (region.width, region.height));
            let atlas = catalog
                .rows
                .iter()
                .find(|row| row.entry.atlas && row.locations == child.locations)
                .ok_or("sample has no parent atlas")?;
            let atlas_png = image::load_from_memory(&reader.png(atlas).await?)
                .map_err(|error| error.to_string())?
                .into_rgba8();
            assert_eq!(child_png, crop(&atlas_png, region)?);
            eprintln!(
                "real child {}: {} × {}",
                child_file.name, region.width, region.height
            );
            let pams = catalog
                .rows
                .iter()
                .filter(|row| row.entry.kind == "PopAnim")
                .filter(|row| {
                    row.entry.id.to_ascii_uppercase().contains("PEASHOOTER")
                        || row.entry.id.to_ascii_uppercase().contains("SUNFLOWER")
                })
                .take(4)
                .collect::<Vec<_>>();
            assert!(!pams.is_empty(), "sample should include plant PAMs");
            for row in pams {
                let (files, warnings) = reader.pam_files(row, &catalog, || false).await?;
                let pam = pam_editor_core::decode_pam_bytes(&files[0].bytes)
                    .map_err(|error| error.to_string())?;
                eprintln!(
                    "PAM {}: {} companions / {} images; warnings={:?}",
                    row.entry.id,
                    files.len() - 1,
                    pam.image.len(),
                    warnings
                );
                assert!(
                    warnings.is_empty(),
                    "PAM image resolution must be complete: {warnings:?}"
                );
                assert!(files.len() > 1);
                assert!(files.iter().skip(1).all(|file| file.name.ends_with(".png")));
            }
            Ok(())
        })
    }
}
