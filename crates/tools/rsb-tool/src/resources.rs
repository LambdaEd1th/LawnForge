//! Read-only logical resource mapping. Physical paths remain authoritative;
//! manifest IDs and atlas children are never treated as independent files.

pub mod actions;
pub mod browser;
pub mod catalog;
pub(crate) mod consistency;
pub mod edit;
mod manifest;
pub mod manifest_edit;
pub use manifest::{
    embedded_manifest, parse_external_manifest, parse_manifest, read_embedded_manifest,
};
pub mod sizes;

use crate::archive::domain::ArchiveDocument;
use crate::archive::editing::{PacketEdits, RemovedPackets};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

pub const MAX_MANIFEST_BYTES: usize = 128 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ResourceLocation {
    pub packet_index: usize,
    pub packet_name: String,
    pub path: String,
}

/// Unpacked file sizes keyed by packet index and normalized logical path.
pub type FileSizeMap = HashMap<(usize, String), u64>;

pub use rsb_preview_worker::AtlasRegion;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResourceEntry {
    pub id: String,
    pub path: String,
    pub kind: String,
    pub group: String,
    pub subgroup: String,
    pub resolution: String,
    pub language: String,
    pub parent: String,
    pub atlas: bool,
    pub region: Option<AtlasRegion>,
    pub source: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ManifestData {
    pub resources: Vec<ResourceEntry>,
    pub sources: Vec<String>,
    pub warnings: Vec<String>,
    pub(crate) pairs: consistency::ManifestPairs,
}

impl ManifestData {
    pub fn merge(&mut self, next: Self) {
        for difference in self.pairs.merge(next.pairs) {
            self.warnings.push(difference.description());
        }
        // RTON, NEWTON and embedded descriptions are complementary, not a
        // precedence list. Never replace a complete definition with a sparse one.
        // Conflicting definitions remain separate, with their own provenance.
        let mut indices = self.resources.iter().enumerate().fold(
            HashMap::<_, Vec<usize>>::new(),
            |mut indices, (i, entry)| {
                indices.entry(entry_key(entry)).or_default().push(i);
                indices
            },
        );
        let mut conflicts = 0;
        for entry in next.resources {
            let key = entry_key(&entry);
            let compatible = indices
                .get(&key)
                .into_iter()
                .flatten()
                .copied()
                .filter(|&index| compatible_definition(&self.resources[index], &entry))
                .collect::<Vec<_>>();
            if !compatible.is_empty() {
                // A sparse record can enrich several already distinct variants;
                // it must not collapse those variants into a single definition.
                for index in compatible {
                    complement_definition(&mut self.resources[index], &entry);
                }
            } else {
                if indices.contains_key(&key) {
                    conflicts += 1;
                }
                indices.entry(key).or_default().push(self.resources.len());
                self.resources.push(entry);
            }
        }
        for source in next.sources {
            if !self.sources.contains(&source) {
                self.sources.push(source);
            }
        }
        self.warnings.extend(next.warnings);
        if conflicts > 0 {
            self.warnings.push(format!("清单合并：保留了 {conflicts} 个同 ID 的不同定义，未覆盖其他清单；可在详情中查看各自来源。"));
        }
    }
}

fn compatible_text(left: &str, right: &str) -> bool {
    left.is_empty() || right.is_empty() || left.eq_ignore_ascii_case(right)
}

fn concrete_kind(kind: &str) -> bool {
    !kind.is_empty() && kind != "Unknown" && !kind.starts_with("Type ")
}

fn explicit_group(entry: &ResourceEntry) -> &str {
    if entry.group.eq_ignore_ascii_case(&entry.subgroup) {
        ""
    } else {
        &entry.group
    }
}

fn compatible_definition(left: &ResourceEntry, right: &ResourceEntry) -> bool {
    compatible_text(&normalize_path(&left.path), &normalize_path(&right.path))
        && (!concrete_kind(&left.kind) || !concrete_kind(&right.kind) || left.kind == right.kind)
        && compatible_text(&left.parent, &right.parent)
        && compatible_text(explicit_group(left), explicit_group(right))
        && (left.region.is_none() || right.region.is_none() || left.region == right.region)
        && !(left.atlas && !right.parent.is_empty() || right.atlas && !left.parent.is_empty())
}

fn prefer_spelling(left: &mut String, right: &str) {
    if right.is_empty() {
        return;
    }
    let rank = |value: &str| {
        (
            value == value.to_ascii_lowercase(),
            value != value.to_ascii_uppercase(),
        )
    };
    if left.is_empty()
        || rank(right) > rank(left)
        || (rank(right) == rank(left) && right < left.as_str())
    {
        *left = right.into();
    }
}

fn complement_definition(current: &mut ResourceEntry, incoming: &ResourceEntry) {
    prefer_spelling(&mut current.path, &incoming.path);
    if !concrete_kind(&current.kind) {
        current.kind = incoming.kind.clone();
    }
    if explicit_group(current).is_empty() && !explicit_group(incoming).is_empty() {
        current.group = incoming.group.clone();
    }
    if current.parent.is_empty() {
        current.parent = incoming.parent.clone();
    }
    current.region = current.region.clone().or_else(|| incoming.region.clone());
    current.atlas |= incoming.atlas;
    let sources = current
        .source
        .lines()
        .chain(incoming.source.lines())
        .filter(|source| !source.is_empty())
        .collect::<BTreeSet<_>>();
    current.source = sources.into_iter().collect::<Vec<_>>().join("\n");
}

fn entry_key(entry: &ResourceEntry) -> (String, String, String, String) {
    (
        entry.subgroup.to_ascii_uppercase(),
        entry.id.to_ascii_uppercase(),
        entry.resolution.clone(),
        entry.language.to_ascii_uppercase(),
    )
}

pub fn normalize_path(path: &str) -> String {
    path.split(['/', '\\'])
        .filter(|part| !part.is_empty() && *part != ".")
        .collect::<Vec<_>>()
        .join("/")
        .to_ascii_uppercase()
}

pub fn physical_files(
    archive: &ArchiveDocument,
    edits: &PacketEdits,
    removed: &RemovedPackets,
) -> Vec<ResourceLocation> {
    let pools = archive
        .packets
        .iter()
        .map(|packet| (packet.info.pool_index, packet))
        .collect::<HashMap<_, _>>();
    let mut files = Vec::new();
    for entry in archive.file_index.iter() {
        let Some(packet) = pools.get(&entry.pool_index) else {
            continue;
        };
        if removed.contains(&packet.index) || edits.contains_key(&packet.index) {
            continue;
        }
        files.push(ResourceLocation {
            packet_index: packet.index,
            packet_name: packet.info.name.clone(),
            path: entry.name_path.clone(),
        });
    }
    for (&index, edit) in edits {
        if removed.contains(&index) {
            continue;
        }
        files.extend(edit.document.files.iter().map(|file| ResourceLocation {
            packet_index: index,
            packet_name: edit.document.record.info.name.clone(),
            path: file.path.clone(),
        }));
    }
    files.sort();
    files.dedup();
    files
}

pub fn is_manifest_path(path: &str) -> bool {
    let path = normalize_path(path);
    let name = path.rsplit('/').next().unwrap_or(&path);
    (name.starts_with("RESOURCES") || name.starts_with("RESOURCEGROUP"))
        && [".RTON", ".NEWTON", ".JSON"]
            .iter()
            .any(|extension| name.ends_with(extension))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum MappingState {
    File,
    AtlasChild,
    Missing,
    Ambiguous,
    Unlisted,
    Program,
}

impl MappingState {
    pub fn class(self) -> &'static str {
        match self {
            Self::File | Self::AtlasChild => "mapped",
            Self::Missing | Self::Ambiguous => "warning",
            Self::Unlisted | Self::Program => "unlisted",
        }
    }
}

/// Synthetic group key. Real group names come from the manifest and must
/// never be translated, even if they match the label for unlisted files.
pub const UNLISTED_GROUP: &str = "\0unlisted";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ParentIssue {
    NotInSubgroup,
    NotAnAtlas,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MappedResource {
    pub entry: ResourceEntry,
    pub state: MappingState,
    pub locations: Vec<ResourceLocation>,
    #[serde(default)]
    pub parent_issue: Option<ParentIssue>,
    pub search: String,
    /// Sum of the matched physical files' unpacked sizes, when known.
    pub size: Option<u64>,
}

impl MappedResource {
    fn new(
        entry: ResourceEntry,
        state: MappingState,
        locations: Vec<ResourceLocation>,
        parent_issue: Option<ParentIssue>,
        size: Option<u64>,
    ) -> Self {
        let search = format!(
            "{} {} {} {} {} {} {}",
            entry.id,
            entry.path,
            entry.kind,
            entry.group,
            entry.subgroup,
            entry.parent,
            locations
                .iter()
                .map(|location| format!("{} {}", location.packet_name, location.path))
                .collect::<Vec<_>>()
                .join(" ")
        )
        .to_lowercase();
        Self {
            entry,
            state,
            locations,
            parent_issue,
            search,
            size,
        }
    }
}

fn locations_size(locations: &[ResourceLocation], sizes: &FileSizeMap) -> Option<u64> {
    let mut total = None;
    for location in locations {
        if let Some(size) = sizes
            .get(&(location.packet_index, normalize_path(&location.path)))
            .copied()
        {
            total = Some(total.unwrap_or(0_u64).saturating_add(size));
        }
    }
    total
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResourceCatalog {
    pub rows: Vec<MappedResource>,
    pub groups: BTreeMap<String, usize>,
    pub kinds: BTreeSet<String>,
    pub mapped: usize,
    pub missing: usize,
    pub ambiguous: usize,
    pub unlisted: usize,
    pub program: usize,
}

fn path_candidates(entry: &ResourceEntry) -> Vec<String> {
    let path = normalize_path(&entry.path);
    if path.is_empty() {
        return Vec::new();
    }
    let mut candidates = vec![path.clone()];
    let extensions: &[&str] = match entry.kind.as_str() {
        "Image" => &["PTX", "PNG", "JPG"],
        "PopAnim" => &["PAM"],
        "SoundBank" | "DecodedSoundBank" => &["BNK"],
        "PrimeFont" => &["TXT", "FNT"],
        "RenderEffect" => &["POPFX"],
        _ => &[],
    };
    let base = if entry.kind == "Image" {
        path.strip_suffix(".PNG").unwrap_or(&path)
    } else {
        &path
    };
    for extension in extensions {
        let candidate = format!("{base}.{extension}");
        if !candidates.contains(&candidate) {
            candidates.push(candidate);
        }
    }
    candidates
}

#[cfg(test)]
pub fn build_catalog(manifest: &ManifestData, files: &[ResourceLocation]) -> ResourceCatalog {
    build_catalog_with_sizes(manifest, files, &FileSizeMap::new())
}

pub fn build_catalog_with_sizes(
    manifest: &ManifestData,
    files: &[ResourceLocation],
    sizes: &FileSizeMap,
) -> ResourceCatalog {
    let mut paths = HashMap::<String, Vec<&ResourceLocation>>::new();
    let mut stems = HashMap::<String, Vec<&ResourceLocation>>::new();
    for file in files {
        paths
            .entry(normalize_path(&file.path))
            .or_default()
            .push(file);
        let path = normalize_path(&file.path);
        if let Some((stem, extension)) = path.rsplit_once('.')
            && !extension.contains('/')
        {
            stems.entry(stem.to_string()).or_default().push(file);
        }
    }
    let mut ids = HashMap::<String, Vec<&ResourceEntry>>::new();
    for entry in &manifest.resources {
        ids.entry(entry.id.to_ascii_uppercase())
            .or_default()
            .push(entry);
    }
    let mut covered = BTreeSet::new();
    let mut output = ResourceCatalog::default();
    for entry in &manifest.resources {
        if normalize_path(&entry.path) == "!PROGRAM" {
            output.program += 1;
            output.rows.push(MappedResource::new(
                entry.clone(),
                MappingState::Program,
                Vec::new(),
                None,
                None,
            ));
            continue;
        }
        let mut resolved = vec![entry];
        let mut parent_issue = None;
        if !entry.parent.is_empty() {
            let parents = ids
                .get(&entry.parent.to_ascii_uppercase())
                .cloned()
                .unwrap_or_default();
            let scoped = parents
                .iter()
                .copied()
                .filter(|parent| parent.subgroup.eq_ignore_ascii_case(&entry.subgroup))
                .filter(|parent| {
                    compatible_text(&parent.resolution, &entry.resolution)
                        && compatible_text(&parent.language, &entry.language)
                })
                .collect::<Vec<_>>();
            // Never silently choose another resolution variant from a different subgroup.
            if scoped.is_empty() {
                parent_issue = Some(ParentIssue::NotInSubgroup);
            } else {
                resolved = scoped
                    .into_iter()
                    .filter(|parent| parent.kind == "Image" && parent.parent.is_empty())
                    .collect();
                if resolved.is_empty() {
                    parent_issue = Some(ParentIssue::NotAnAtlas);
                }
            }
        }
        let mut locations = Vec::new();
        if parent_issue.is_none() {
            for definition in resolved {
                let start = locations.len();
                for candidate in path_candidates(definition) {
                    locations.extend(
                        paths
                            .get(&candidate)
                            .into_iter()
                            .flatten()
                            .map(|file| (*file).clone()),
                    );
                }
                // Equivalent parent definitions from several manifests may
                // resolve to the same physical atlas; deduplicate below, not by ID.
                if locations.len() == start && definition.kind.starts_with("Type ") {
                    locations.extend(
                        stems
                            .get(&normalize_path(&definition.path))
                            .into_iter()
                            .flatten()
                            .map(|file| (*file).clone()),
                    );
                }
            }
            let scoped = locations
                .iter()
                .filter(|location| location.packet_name.eq_ignore_ascii_case(&entry.subgroup))
                .cloned()
                .collect::<Vec<_>>();
            if !scoped.is_empty() {
                locations = scoped;
            }
            locations.sort();
            locations.dedup();
        }
        let state = match locations.len() {
            0 => MappingState::Missing,
            1 if entry.parent.is_empty() => MappingState::File,
            1 => MappingState::AtlasChild,
            _ => MappingState::Ambiguous,
        };
        for location in &locations {
            covered.insert(location.clone());
        }
        match state {
            MappingState::File | MappingState::AtlasChild => output.mapped += 1,
            MappingState::Missing => output.missing += 1,
            MappingState::Ambiguous => output.ambiguous += 1,
            MappingState::Unlisted | MappingState::Program => {}
        }
        let size = locations_size(&locations, sizes);
        output.rows.push(MappedResource::new(
            entry.clone(),
            state,
            locations,
            parent_issue,
            size,
        ));
    }
    for file in files {
        if covered.contains(file) {
            continue;
        }
        output.unlisted += 1;
        let entry = ResourceEntry {
            path: file.path.clone(),
            kind: "File".into(),
            group: UNLISTED_GROUP.into(),
            subgroup: file.packet_name.clone(),
            ..Default::default()
        };
        let size = sizes
            .get(&(file.packet_index, normalize_path(&file.path)))
            .copied();
        output.rows.push(MappedResource::new(
            entry,
            MappingState::Unlisted,
            vec![file.clone()],
            None,
            size,
        ));
    }
    output.rows.sort_by(|left, right| {
        (
            &left.entry.group,
            &left.entry.subgroup,
            &left.entry.id,
            &left.entry.path,
        )
            .cmp(&(
                &right.entry.group,
                &right.entry.subgroup,
                &right.entry.id,
                &right.entry.path,
            ))
    });
    for row in &output.rows {
        *output.groups.entry(row.entry.group.clone()).or_default() += 1;
        output.kinds.insert(row.entry.kind.clone());
    }
    output
}

pub(crate) fn manifest_candidates(
    archive: &ArchiveDocument,
    files: &[ResourceLocation],
    removed: &RemovedPackets,
) -> BTreeMap<usize, BTreeSet<String>> {
    let mut candidates = BTreeMap::<usize, BTreeSet<String>>::new();
    for file in files.iter().filter(|file| is_manifest_path(&file.path)) {
        candidates
            .entry(file.packet_index)
            .or_default()
            .insert(normalize_path(&file.path));
    }
    // Some archives omit or damage the top-level file index. Only scan named
    // manifest packets in that case, never decompress the entire RSB eagerly.
    for packet in archive.packets.iter() {
        if packet.info.name.to_ascii_uppercase().contains("MANIFEST")
            && !removed.contains(&packet.index)
        {
            candidates.entry(packet.index).or_default();
        }
    }
    candidates
}

pub(crate) fn matches_manifest(path: &str, selected_paths: &BTreeSet<String>) -> bool {
    is_manifest_path(path) || selected_paths.contains(&normalize_path(path))
}

pub async fn load_manifests(
    archive: Arc<ArchiveDocument>,
    edits: PacketEdits,
    removed: RemovedPackets,
) -> ManifestData {
    let mut output = match crate::processing::load_embedded_manifest(archive.clone()).await {
        Ok(data) => data,
        Err(error) => ManifestData {
            warnings: vec![format!("内嵌资源描述读取失败：{error}")],
            ..Default::default()
        },
    };
    let files = physical_files(&archive, &edits, &removed);
    let candidates = manifest_candidates(&archive, &files, &removed);
    for (packet_index, selected_paths) in candidates {
        let mut reader = match crate::processing::PacketReader::open(
            &archive,
            packet_index,
            edits.get(&packet_index),
        )
        .await
        {
            Ok(reader) => reader,
            Err(error) => {
                output
                    .warnings
                    .push(format!("RSG #{packet_index}：{error}"));
                continue;
            }
        };
        for (index, name) in reader.matching(|path| matches_manifest(path, &selected_paths)) {
            let file = match reader.read_at(&archive, index).await {
                Ok(input) => input.file.into_file(),
                Err(error) => {
                    output.warnings.push(format!("{name}：{error}"));
                    continue;
                }
            };
            match crate::processing::parse_resource_manifest(crate::archive::editing::AddedFile {
                name: name.clone(),
                data: Arc::unwrap_or_clone(file.bytes),
            })
            .await
            {
                Ok(data) => output.merge(data),
                Err(error) => output.warnings.push(format!("{name}：{error}")),
            }
        }
    }
    output
}

#[cfg(test)]
mod tests;
