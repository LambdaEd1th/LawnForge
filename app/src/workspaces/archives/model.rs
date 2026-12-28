//! The editable archive projection shared by PAK and DZIP. Wire metadata stays
//! in the format-specific archives; the browser index owns no file payloads.
use std::{
    cmp::Ordering,
    collections::{BTreeMap, BTreeSet, HashSet},
    sync::Arc,
};

use dzip::{ArchivePathKey, Compression, RangeSettings};
use dzip_tool::model::{ArchiveSummary, BuildRequest, DraftEntry, MaterializeRequest, NamedBytes};
use pak_archive::{
    EncodeOptions, MetadataConversion, PakArchive, PakEntry, PakEntryKind, PakFormat,
};
use pak_tool::model as pak;
use rsb_tool::view_model::{BrowserSort, BrowserSortKey, SelectableRow};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Pak,
    Dzip,
}

impl Kind {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Pak => "PAK",
            Self::Dzip => "DZip",
        }
    }

    pub const fn accept(self) -> &'static str {
        match self {
            Self::Pak => ".pak,.zip,application/zip,application/octet-stream",
            Self::Dzip => ".dz,.dzip,.001,.002,.003,application/octet-stream",
        }
    }

    pub const fn page_size(self) -> usize {
        match self {
            Self::Pak => 240,
            Self::Dzip => 300,
        }
    }

    pub const fn test_id(self) -> &'static str {
        match self {
            Self::Pak => "pak-workspace",
            Self::Dzip => "dzip-workspace",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Scope {
    Directory,
    Files,
    Volume(u16),
}

pub(super) type Selection = rsb_tool::view_model::Selection<Target>;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Target {
    Entry(u64),
    Directory(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Row {
    pub target: Target,
    pub path: String,
    pub kind: PakEntryKind,
    pub size: u64,
    pub packed: Option<u64>,
    pub compression: Option<Compression>,
    pub volume: Option<u16>,
    pub detail: RowDetail,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum RowDetail {
    Folder(usize),
    Pak(String),
    Dzip,
}

impl SelectableRow for Row {
    type Key = Target;

    fn target(&self) -> &Self::Key {
        &self.target
    }
}

impl Row {
    pub fn name(&self) -> &str {
        leaf(&self.path)
    }

    fn type_name(&self) -> &'static str {
        self.compression
            .map_or_else(|| pak::kind_label(self.kind), compression_label)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct DzipOptions {
    pub alignment: u32,
    pub volumes: usize,
    pub compression: Compression,
    pub common_buffer: bool,
}

#[derive(Clone)]
pub(super) struct DzipDraft {
    session: Option<Arc<Session>>,
    pub entries: Arc<Vec<DraftEntry>>,
    pub options: DzipOptions,
    pub range_settings: RangeSettings,
    pub source_size: u64,
    pub complete: bool,
    pub chunks: usize,
    pub loaded: usize,
    next_id: u64,
}

struct Session(u64);

impl Drop for Session {
    fn drop(&mut self) {
        dzip_tool::processing::release_archive(self.0);
    }
}

impl Default for DzipDraft {
    fn default() -> Self {
        Self {
            session: None,
            entries: Arc::new(Vec::new()),
            options: DzipOptions {
                alignment: 0,
                volumes: 1,
                compression: Compression::Dz,
                common_buffer: false,
            },
            range_settings: RangeSettings::default(),
            source_size: 0,
            complete: true,
            chunks: 0,
            loaded: 0,
            next_id: 1,
        }
    }
}

impl DzipDraft {
    pub fn opened(&self) -> bool {
        self.session.is_some()
    }

    fn source(&self) -> Option<u64> {
        self.session.as_ref().map(|session| session.0)
    }

    pub fn entry(&self, id: u64) -> Option<&DraftEntry> {
        self.entries.iter().find(|entry| entry.id == id)
    }

    fn entry_mut(&mut self, id: u64) -> Result<&mut DraftEntry, String> {
        Arc::make_mut(&mut self.entries)
            .iter_mut()
            .find(|entry| entry.id == id)
            .ok_or_else(|| "条目不存在".to_string())
    }

    pub fn build_request(&self, archive_name: String) -> BuildRequest {
        BuildRequest {
            source_session: self.source(),
            archive_name,
            volume_count: self.options.volumes,
            alignment: self.options.alignment,
            range_settings: self.range_settings,
            use_common_buffer: self.options.common_buffer,
            entries: self.entries.as_ref().clone(),
        }
    }

    pub fn materialize(&self, indices: &[usize]) -> MaterializeRequest {
        MaterializeRequest {
            source_session: self.source(),
            entries: indices.iter().map(|&i| self.entries[i].clone()).collect(),
        }
    }

    fn validate(&self, volumes: usize) -> Result<(), String> {
        let mut paths = HashSet::with_capacity(self.entries.len());
        for entry in self.entries.iter() {
            if !paths.insert(ArchivePathKey::from_archive_str(&entry.path)) {
                return Err(format!("重复路径：{}", entry.path));
            }
            if usize::from(entry.volume) >= volumes {
                return Err(format!(
                    "{} 位于 Volume {}，不能将分卷数量设为 {volumes}",
                    entry.path, entry.volume
                ));
            }
        }
        Ok(())
    }
}

#[derive(Clone)]
pub(super) enum Data {
    Pak(Arc<PakArchive>),
    Dzip(DzipDraft),
}

#[derive(Clone)]
pub(super) struct Document {
    pub name: String,
    pub dirty: bool,
    pub data: Data,
    pub catalog: Arc<Catalog>,
}

impl Document {
    fn new(name: String, data: Data) -> Self {
        let catalog = Arc::new(Catalog::new(&data));
        Self {
            name,
            dirty: false,
            data,
            catalog,
        }
    }

    pub fn pak(name: String, archive: PakArchive) -> Self {
        Self::new(name, Data::Pak(Arc::new(archive)))
    }

    pub fn blank_dzip() -> Self {
        Self::new("archive.dz".into(), Data::Dzip(DzipDraft::default()))
    }

    pub fn dzip(summary: ArchiveSummary, settings: Option<DzipOptions>) -> Self {
        let mut draft = DzipDraft::default();
        if let Some(settings) = settings {
            draft.options = settings;
        }
        draft.options.volumes = summary.volume_count.max(1);
        draft.options.common_buffer = summary.use_common_buffer;
        draft.session = Some(Arc::new(Session(summary.session_id)));
        draft.next_id = summary.entries.len() as u64 + 1;
        draft.entries = Arc::new(
            summary
                .entries
                .into_iter()
                .map(DraftEntry::from_summary)
                .collect(),
        );
        draft.range_settings = summary.range_settings;
        draft.source_size = summary.source_size;
        draft.complete = summary.source_complete;
        draft.chunks = summary.chunk_count;
        draft.loaded = summary.loaded_volume_count;
        Self::new(summary.name, Data::Dzip(draft))
    }

    pub fn format(&self) -> String {
        match &self.data {
            Data::Pak(archive) => pak::format_label(archive.options().format).into(),
            Data::Dzip(draft) => format!(
                "{} VOL · {}",
                draft.options.volumes,
                compression_label(draft.options.compression)
            ),
        }
    }

    pub fn can_save(&self) -> bool {
        match &self.data {
            Data::Pak(_) => true,
            Data::Dzip(draft) => !draft.entries.is_empty(),
        }
    }

    fn update_index(&mut self) {
        self.catalog = Arc::new(Catalog::new(&self.data));
        self.dirty = true;
    }

    pub fn validate(&self) -> Result<&'static str, String> {
        match &self.data {
            Data::Pak(archive) => {
                archive.validate().map_err(|err| err.to_string())?;
                Ok("已通过结构与元数据校验")
            }
            Data::Dzip(draft) => {
                draft.validate(draft.options.volumes)?;
                Ok("已通过路径、分卷和编辑状态检查")
            }
        }
    }

    pub fn add(&mut self, directory: &str, files: Vec<NamedBytes>) -> Result<(), String> {
        match &mut self.data {
            Data::Pak(archive) => {
                let archive = Arc::make_mut(archive);
                for file in files {
                    let name = component(&file.name)?;
                    let path = join(directory, name);
                    if let Some(index) = archive.find_entry(path.as_bytes()) {
                        archive
                            .replace_entry_data(index, file.bytes)
                            .map_err(|err| err.to_string())?;
                    } else {
                        archive
                            .push_entry(PakEntry::new(path, file.bytes))
                            .map_err(|err| err.to_string())?;
                    }
                }
            }
            Data::Dzip(draft) => {
                let entries = Arc::make_mut(&mut draft.entries);
                for file in files {
                    let name = component(&file.name)?;
                    let path = join(directory, name);
                    let key = ArchivePathKey::from_archive_str(&path);
                    if let Some(entry) = entries
                        .iter_mut()
                        .find(|entry| ArchivePathKey::from_archive_str(&entry.path) == key)
                    {
                        entry.replace_bytes(file.bytes);
                    } else {
                        entries.push(DraftEntry::replacement(
                            draft.next_id,
                            path,
                            file.bytes,
                            draft.options.compression,
                        ));
                        draft.next_id = draft.next_id.wrapping_add(1).max(1);
                    }
                }
            }
        }
        self.update_index();
        Ok(())
    }

    pub fn add_folder(&mut self, directory: &str, name: &str) -> Result<(), String> {
        let Data::Pak(archive) = &mut self.data else {
            return Err("DZip 归档不会保存空目录".into());
        };
        if !matches!(archive.options().format, PakFormat::TvZip { .. }) {
            return Err(
                "Flat PAK 无法保存空目录；请直接添加带目录路径的文件，或转换为 TV ZIP".into(),
            );
        }
        Arc::make_mut(archive)
            .push_entry(PakEntry::directory(join(directory, component(name)?)))
            .map_err(|err| err.to_string())?;
        self.update_index();
        Ok(())
    }

    pub fn replace(&mut self, id: u64, bytes: Vec<u8>) -> Result<(), String> {
        match &mut self.data {
            Data::Pak(archive) => {
                Arc::make_mut(archive)
                    .replace_entry_data(id as usize, bytes)
                    .map_err(|err| err.to_string())?;
            }
            Data::Dzip(draft) => draft.entry_mut(id)?.replace_bytes(bytes),
        }
        self.update_index();
        Ok(())
    }

    pub fn rename(&mut self, target: &Target, new_name: &str) -> Result<Target, String> {
        let name = component(new_name)?;
        let renamed = |path: &str| match target {
            Target::Entry(_) => join(parent(path), name),
            Target::Directory(directory) => {
                let prefix = join(parent(directory), name);
                let suffix = path.strip_prefix(directory).unwrap_or_default();
                format!("{prefix}{suffix}")
            }
        };
        let indices = self
            .catalog
            .selected_indices(&Selection::one(target.clone()));
        if indices.is_empty() {
            return Err("条目不存在".into());
        }
        match &mut self.data {
            Data::Pak(archive) => {
                let archive = Arc::make_mut(archive);
                for index in indices {
                    let entry = archive.entry_at(index).ok_or("条目不存在")?;
                    let mut path = renamed(&normalized(&entry.path().to_string_lossy()));
                    if entry.kind() == PakEntryKind::Directory {
                        path.push('/');
                    }
                    archive
                        .rename_entry(index, path)
                        .map_err(|err| err.to_string())?;
                }
                archive.validate().map_err(|err| err.to_string())?;
            }
            Data::Dzip(draft) => {
                let entries = Arc::make_mut(&mut draft.entries);
                for index in indices {
                    entries[index].path = renamed(&self.catalog.entries[index].path);
                }
                draft.validate(draft.options.volumes)?;
            }
        }
        self.update_index();
        Ok(match target {
            Target::Entry(id) => Target::Entry(*id),
            Target::Directory(path) => Target::Directory(renamed(path)),
        })
    }

    pub fn delete(&mut self, selection: &Selection) -> Result<(), String> {
        let indices = self.catalog.selected_indices(selection);
        if indices.is_empty() {
            return Err("条目不存在".into());
        }
        match &mut self.data {
            Data::Pak(archive) => {
                let archive = Arc::make_mut(archive);
                // PAK entry keys are positions. Remove each position only once, back to front.
                for index in indices.into_iter().rev() {
                    archive.remove_entry(index).map_err(|err| err.to_string())?;
                }
            }
            Data::Dzip(draft) => {
                let ids: HashSet<_> = indices.iter().map(|&i| draft.entries[i].id).collect();
                Arc::make_mut(&mut draft.entries).retain(|entry| !ids.contains(&entry.id));
            }
        }
        self.update_index();
        Ok(())
    }

    pub fn pak_options(&mut self, options: EncodeOptions) -> Result<(), String> {
        if let Data::Pak(archive) = &mut self.data
            && archive.options() != options
        {
            Arc::make_mut(archive)
                .set_options(options, MetadataConversion::RejectLossy)
                .map_err(|err| format!("无法无损转换格式：{err}"))?;
            self.update_index();
        }
        Ok(())
    }

    pub fn dzip_options(&mut self, name: &str, options: DzipOptions) -> Result<(), String> {
        if let Data::Dzip(draft) = &mut self.data {
            if !(1..=u16::MAX as usize).contains(&options.volumes) {
                return Err("分卷数量必须位于 1..=65535".into());
            }
            let name = dzip_tool::normalize_archive_name(name);
            component(&name)?;
            draft.validate(options.volumes)?;
            self.dirty |= self.name != name || draft.options != options;
            self.name = name;
            draft.options = options;
        }
        Ok(())
    }

    pub fn dzip_entry(
        &mut self,
        id: u64,
        compression: Option<Compression>,
        volume: Option<u16>,
    ) -> Result<(), String> {
        let Data::Dzip(draft) = &mut self.data else {
            return Ok(());
        };
        if volume.is_some_and(|volume| usize::from(volume) >= draft.options.volumes) {
            return Err("分卷编号超出范围".into());
        }
        let entry = draft.entry_mut(id)?;
        if let Some(compression) = compression {
            entry.replace_compression(compression);
        }
        if let Some(volume) = volume {
            entry.replace_volume(volume);
        }
        self.update_index();
        Ok(())
    }
}

pub(super) struct Catalog {
    pub entries: Vec<Row>,
    pub directories: BTreeSet<String>,
    pub size: u64,
    pub packed: Option<u64>,
    folders: BTreeMap<String, Vec<Row>>,
}

impl Catalog {
    fn new(data: &Data) -> Self {
        let entries: Vec<Row> = match data {
            Data::Pak(archive) => archive
                .entries()
                .iter()
                .enumerate()
                .map(|(id, entry)| Row {
                    target: Target::Entry(id as u64),
                    path: normalized(&entry.path().to_string_lossy()),
                    kind: entry.kind(),
                    size: entry.data().len() as u64,
                    packed: None,
                    compression: None,
                    volume: None,
                    detail: RowDetail::Pak(entry.zip_metadata().map_or_else(
                        || pak::timestamp_label(entry.timestamp()),
                        |meta| pak::zip_compression_label(meta.compression()).into(),
                    )),
                })
                .collect(),
            Data::Dzip(draft) => draft
                .entries
                .iter()
                .map(|entry| Row {
                    target: Target::Entry(entry.id),
                    path: normalized(&entry.path),
                    kind: PakEntryKind::File,
                    size: entry.size,
                    packed: entry.packed_size,
                    compression: Some(entry.compression),
                    volume: Some(entry.volume),
                    detail: RowDetail::Dzip,
                })
                .collect(),
        };

        #[derive(Default)]
        struct Aggregate {
            count: usize,
            size: u64,
            packed: Option<u64>,
            volume: Option<u16>,
        }
        let mut aggregates = BTreeMap::<String, Aggregate>::new();
        let mut folders = BTreeMap::<String, Vec<Row>>::new();
        let mut size = 0_u64;
        let mut packed = Some(0_u64);
        for row in &entries {
            if row.kind == PakEntryKind::Directory {
                aggregates.entry(row.path.clone()).or_default();
            } else {
                size = size.saturating_add(row.size);
                packed = packed
                    .zip(row.packed)
                    .map(|(total, next)| total.saturating_add(next));
                folders
                    .entry(parent(&row.path).to_owned())
                    .or_default()
                    .push(row.clone());
            }
            let mut folder = parent(&row.path);
            while !folder.is_empty() {
                let info = aggregates
                    .entry(folder.into())
                    .or_insert_with(|| Aggregate {
                        packed: Some(0),
                        volume: row.volume,
                        ..Default::default()
                    });
                info.count += 1;
                info.size = info.size.saturating_add(row.size);
                info.packed = info
                    .packed
                    .zip(row.packed)
                    .map(|(total, next)| total.saturating_add(next));
                if info.volume != row.volume {
                    info.volume = None;
                }
                folder = parent(folder);
            }
        }
        let directories = aggregates.keys().cloned().collect();
        for (path, info) in aggregates {
            folders
                .entry(parent(&path).to_owned())
                .or_default()
                .push(Row {
                    target: Target::Directory(path.clone()),
                    path,
                    kind: PakEntryKind::Directory,
                    size: info.size,
                    packed: info.packed,
                    compression: None,
                    volume: info.volume,
                    detail: RowDetail::Folder(info.count),
                });
        }
        Self {
            entries,
            directories,
            size,
            packed,
            folders,
        }
    }

    pub fn rows(&self, directory: &str, query: &str, sort: BrowserSort, scope: Scope) -> Vec<Row> {
        let query = query.trim().to_ascii_lowercase();
        let mut rows = if query.is_empty() && scope == Scope::Directory {
            self.folders.get(directory).cloned().unwrap_or_default()
        } else {
            self.entries
                .iter()
                .filter(|row| match scope {
                    Scope::Directory => true,
                    Scope::Files => row.kind != PakEntryKind::Directory,
                    Scope::Volume(v) => row.volume == Some(v),
                })
                .filter(|row| query.is_empty() || row.path.to_ascii_lowercase().contains(&query))
                .cloned()
                .map(|mut row| {
                    // Explicit TV ZIP folders are also folders in search results.
                    if row.kind == PakEntryKind::Directory {
                        row.target = Target::Directory(row.path.clone());
                    }
                    row
                })
                .collect()
        };
        rows.sort_by(|left, right| {
            match (
                left.kind == PakEntryKind::Directory,
                right.kind == PakEntryKind::Directory,
            ) {
                (true, false) => return Ordering::Less,
                (false, true) => return Ordering::Greater,
                _ => {}
            }
            let primary = match sort.key {
                BrowserSortKey::Name => compare_text(left.name(), right.name()),
                BrowserSortKey::Type => compare_text(left.type_name(), right.type_name()),
                BrowserSortKey::Size => left.size.cmp(&right.size),
            };
            sort.apply(primary)
                .then_with(|| compare_text(&left.path, &right.path))
        });
        rows
    }

    pub fn path(&self, target: &Target) -> Option<String> {
        match target {
            Target::Entry(_) => self
                .entries
                .iter()
                .find(|row| &row.target == target)
                .map(|row| row.path.clone()),
            Target::Directory(path) => Some(path.clone()),
        }
    }

    pub fn entries_in(&self, directory: &str) -> usize {
        self.entries
            .iter()
            .filter(|row| contains_path(directory, &row.path))
            .count()
    }

    /// Entries mirror the archive's storage order, unlike filtered or sorted rows.
    /// Walking the parents of each path includes descendants exactly once, even
    /// when a search result contains both an explicit directory and its children.
    pub fn selected_indices(&self, selection: &Selection) -> Vec<usize> {
        let folders: HashSet<_> = selection
            .targets
            .iter()
            .filter_map(|target| match target {
                Target::Directory(path) => Some(path.as_str()),
                Target::Entry(_) => None,
            })
            .collect();
        self.entries
            .iter()
            .enumerate()
            .filter_map(|(i, row)| {
                if selection.targets.contains(&row.target) {
                    return Some(i);
                }
                if !folders.is_empty() {
                    let mut path = row.path.as_str();
                    while !path.is_empty() {
                        if folders.contains(path) {
                            return Some(i);
                        }
                        path = parent(path);
                    }
                }
                None
            })
            .collect()
    }
}

pub(super) fn compression_label(value: Compression) -> &'static str {
    match value {
        Compression::Dz => "DZ",
        Compression::Zlib => "Zlib",
        Compression::Bzip => "BZip",
        Compression::Lzma => "LZMA",
        Compression::Copy => "Copy",
        Compression::Zero => "Zero",
    }
}

pub(super) fn parse_compression(value: &str) -> Option<Compression> {
    Compression::ALL
        .into_iter()
        .find(|compression| compression.name() == value)
}

pub(super) fn normalized(path: &str) -> String {
    path.split(['/', '\\'])
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("/")
}

pub(super) fn parent(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(root, _)| root)
}

pub(super) fn leaf(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

pub(super) fn join(directory: &str, name: &str) -> String {
    if directory.is_empty() {
        name.into()
    } else {
        format!("{directory}/{name}")
    }
}

pub(super) fn contains_path(directory: &str, path: &str) -> bool {
    directory.is_empty()
        || path == directory
        || path
            .strip_prefix(directory)
            .is_some_and(|rest| rest.starts_with('/'))
}

fn component(name: &str) -> Result<&str, String> {
    let name = name.trim();
    if name.is_empty() || matches!(name, "." | "..") || name.contains(['/', '\\', '\0']) {
        return Err("名称不能为空，也不能包含路径分隔符".into());
    }
    Ok(name)
}

fn compare_text(left: &str, right: &str) -> Ordering {
    left.to_ascii_lowercase()
        .cmp(&right.to_ascii_lowercase())
        .then_with(|| left.cmp(right))
}

pub(super) fn dzip_main(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, extension)| {
        extension.eq_ignore_ascii_case("dz") || extension.eq_ignore_ascii_case("dzip")
    })
}

pub(super) fn dzip_volume(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, extension)| {
        extension.len() >= 3 && extension.bytes().all(|byte| byte.is_ascii_digit())
    })
}
