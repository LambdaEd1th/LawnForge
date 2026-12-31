//! The editable archive projection shared by PAK and DZIP. Wire metadata stays
//! in the format-specific archives; the browser index owns no file payloads.
use std::sync::Arc;

use dzip::Compression;
pub(super) use dzip_tool::draft::{DzipDraft, DzipOptions};
use dzip_tool::{draft::DraftError, model::ArchiveSummary};
pub(super) use lawnforge_archive::editing::{join, leaf, normalized, parent};
use lawnforge_archive::{NamedBytes, editing::Rename};
use lawnforge_browser::SelectableRow;
use pak_archive::{EncodeOptions, PakArchive, PakCompression, PakTimestamp};
use pak_tool::{
    editing::{self as pak_edit, EditError},
    model as pak,
};

use crate::i18n::{Message, message};

mod catalog;
pub(super) use catalog::Catalog;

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
            Self::Pak => ".pak,application/octet-stream",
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

pub(super) type Selection = lawnforge_browser::Selection<Target>;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Target {
    Entry(u64),
    Directory(String),
}

// Rows are immutable for the lifetime of a catalog. Directory listings and
// search results share the same strings and metadata, including during select-all.
pub(super) type Row = Arc<EntryRow>;

#[derive(Debug, PartialEq, Eq)]
pub(super) struct EntryRow {
    pub target: Target,
    pub path: String,
    pub size: u64,
    pub packed: Option<u64>,
    pub compression: Option<Compression>,
    pub volume: Option<u16>,
    pub detail: RowDetail,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum RowDetail {
    Folder(usize),
    Pak(PakTimestamp),
    Dzip,
}

impl SelectableRow for EntryRow {
    type Key = Target;

    fn target(&self) -> &Self::Key {
        &self.target
    }
}

impl EntryRow {
    pub fn name(&self) -> &str {
        leaf(&self.path)
    }

    pub fn is_folder(&self) -> bool {
        matches!(self.target, Target::Directory(_))
    }

    fn type_name(&self) -> &'static str {
        if self.is_folder() {
            "Folder"
        } else {
            self.compression.map_or("File", compression_label)
        }
    }
}

impl From<EditError> for Message {
    fn from(error: EditError) -> Self {
        match error {
            EditError::InvalidName => message!("archive.invalid-name"),
            EditError::MissingEntry => message!("archive.missing-entry"),
            EditError::Archive(err) => Self::Detail(err.to_string()),
        }
    }
}

impl From<DraftError> for Message {
    fn from(error: DraftError) -> Self {
        match error {
            DraftError::InvalidName => message!("archive.invalid-name"),
            DraftError::MissingEntry => message!("archive.missing-entry"),
            DraftError::DuplicatePath(path) => message!("archive.duplicate-path", path = path),
            DraftError::VolumeInUse {
                path,
                volume,
                volumes,
            } => message!(
                "archive.volume-in-use",
                path = path,
                volume = volume,
                volumes = volumes
            ),
            DraftError::VolumeRange => message!("archive.volume-range"),
            DraftError::InvalidVolume => message!("archive.invalid-volume"),
        }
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
    pub pak_source: Option<Arc<pak_tool::processing::Source>>,
}

impl Document {
    fn new(name: String, data: Data) -> Self {
        let catalog = Arc::new(Catalog::new(&data));
        Self {
            name,
            dirty: false,
            data,
            catalog,
            pak_source: None,
        }
    }

    pub fn pak(name: String, archive: PakArchive) -> Self {
        Self::new(name, Data::Pak(Arc::new(archive)))
    }

    pub fn opened_pak(name: String, opened: pak_tool::processing::Opened) -> Self {
        let mut document = Self::pak(name, opened.archive);
        document.pak_source = opened.source;
        document
    }

    pub fn blank_dzip() -> Self {
        Self::new("archive.dz".into(), Data::Dzip(DzipDraft::default()))
    }

    pub fn dzip(summary: ArchiveSummary, settings: Option<DzipOptions>) -> Self {
        let (name, draft) = DzipDraft::from_summary(summary, settings);
        Self::new(name, Data::Dzip(draft))
    }

    pub fn format(&self) -> String {
        match &self.data {
            Data::Pak(archive) => pak::document_format_label(archive).into(),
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

    pub fn validate(&self) -> Result<&'static str, Message> {
        match &self.data {
            Data::Pak(archive) => {
                pak_edit::validate(archive)?;
                Ok("archive.valid-pak")
            }
            Data::Dzip(draft) => {
                draft.validate()?;
                Ok("archive.valid-dzip")
            }
        }
    }

    pub fn add(&mut self, directory: &str, files: Vec<NamedBytes>) -> Result<(), Message> {
        match &mut self.data {
            Data::Pak(archive) => pak_edit::add(Arc::make_mut(archive), directory, files)?,
            Data::Dzip(draft) => draft.add(directory, files)?,
        }
        self.update_index();
        Ok(())
    }

    pub fn replace(&mut self, id: u64, bytes: Vec<u8>) -> Result<(), Message> {
        match &mut self.data {
            Data::Pak(archive) => pak_edit::replace(Arc::make_mut(archive), id as usize, bytes)?,
            Data::Dzip(draft) => draft.replace(id, bytes)?,
        }
        self.update_index();
        Ok(())
    }

    pub fn rename(&mut self, target: &Target, new_name: &str) -> Result<Target, Message> {
        let directory = match target {
            Target::Entry(_) => None,
            Target::Directory(path) => Some(path.as_str()),
        };
        let rename =
            Rename::new(directory, new_name).map_err(|_| message!("archive.invalid-name"))?;
        let indices = self
            .catalog
            .selected_indices(&Selection::one(target.clone()));
        if indices.is_empty() {
            return Err(message!("archive.missing-entry"));
        }
        match &mut self.data {
            Data::Pak(archive) => pak_edit::rename(Arc::make_mut(archive), &indices, rename)?,
            Data::Dzip(draft) => draft.rename(&indices, rename)?,
        }
        self.update_index();
        Ok(match target {
            Target::Entry(id) => Target::Entry(*id),
            Target::Directory(path) => Target::Directory(rename.apply(path)),
        })
    }

    pub fn delete(&mut self, selection: &Selection) -> Result<(), Message> {
        let indices = self.catalog.selected_indices(selection);
        if indices.is_empty() {
            return Err(message!("archive.missing-entry"));
        }
        match &mut self.data {
            Data::Pak(archive) => pak_edit::delete(Arc::make_mut(archive), indices)?,
            Data::Dzip(draft) => draft.delete(&indices)?,
        }
        self.update_index();
        Ok(())
    }

    pub fn pak_options(&mut self, options: EncodeOptions) -> Result<(), Message> {
        if let Data::Pak(archive) = &mut self.data
            && archive.options() != options
        {
            pak_edit::set_options(Arc::make_mut(archive), options)?;
            self.update_index();
        }
        Ok(())
    }

    pub fn pak_storage(&mut self, id: usize, method: PakCompression) -> Result<(), Message> {
        let Data::Pak(archive) = &mut self.data else {
            return Err(message!("archive.missing-entry"));
        };
        if archive.entry_flat_compression(id) != Some(method) {
            pak_edit::set_storage(Arc::make_mut(archive), id, method)?;
            // Storage is an output setting. The catalog holds logical sizes only.
            self.dirty = true;
        }
        Ok(())
    }

    pub fn dzip_options(&mut self, name: &str, options: DzipOptions) -> Result<(), Message> {
        if let Data::Dzip(draft) = &mut self.data {
            let previous = draft.options;
            let name = draft.set_options(name, options)?;
            self.dirty |= self.name != name || previous != options;
            self.name = name;
        }
        Ok(())
    }

    pub fn dzip_entry(
        &mut self,
        id: u64,
        compression: Option<Compression>,
        volume: Option<u16>,
    ) -> Result<(), Message> {
        if let Data::Dzip(draft) = &mut self.data {
            draft.update_entry(id, compression, volume)?;
            self.update_index();
        }
        Ok(())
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

pub(super) fn contains_path(directory: &str, path: &str) -> bool {
    directory.is_empty()
        || path == directory
        || path
            .strip_prefix(directory)
            .is_some_and(|rest| rest.starts_with('/'))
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
