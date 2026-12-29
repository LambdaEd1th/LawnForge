//! Editable DZip entries, volume constraints and shared source session.
use std::{collections::HashSet, sync::Arc};

use dzip::{ArchivePathKey, Compression, RangeSettings};
use lawnforge_archive::editing::{Rename, component, insertion_indices, normalized, prepare_paths};

use crate::model::{ArchiveSummary, BuildRequest, DraftEntry, MaterializeRequest, NamedBytes};

#[derive(Debug, PartialEq, Eq)]
pub enum DraftError {
    InvalidName,
    MissingEntry,
    DuplicatePath(String),
    VolumeInUse {
        path: String,
        volume: u16,
        volumes: usize,
    },
    VolumeRange,
    InvalidVolume,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DzipOptions {
    pub alignment: u32,
    pub volumes: usize,
    pub compression: Compression,
    pub common_buffer: bool,
}

#[derive(Clone)]
pub struct DzipDraft {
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
        crate::processing::release_archive(self.0);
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
    /// Adopt the worker session. Every clone keeps the source alive until the
    /// last snapshot is dropped, including during pending exports.
    pub fn from_summary(summary: ArchiveSummary, settings: Option<DzipOptions>) -> (String, Self) {
        let mut draft = Self::default();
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
        (summary.name, draft)
    }

    pub fn opened(&self) -> bool {
        self.session.is_some()
    }

    fn source(&self) -> Option<u64> {
        self.session.as_ref().map(|session| session.0)
    }

    pub fn entry(&self, id: u64) -> Option<&DraftEntry> {
        self.entries.iter().find(|entry| entry.id == id)
    }

    fn entry_mut(&mut self, id: u64) -> Result<&mut DraftEntry, DraftError> {
        Arc::make_mut(&mut self.entries)
            .iter_mut()
            .find(|entry| entry.id == id)
            .ok_or(DraftError::MissingEntry)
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

    fn validate_volumes(&self, volumes: usize) -> Result<(), DraftError> {
        let mut paths = HashSet::with_capacity(self.entries.len());
        for entry in self.entries.iter() {
            if !paths.insert(ArchivePathKey::from_archive_str(&entry.path)) {
                return Err(DraftError::DuplicatePath(entry.path.clone()));
            }
            if usize::from(entry.volume) >= volumes {
                return Err(DraftError::VolumeInUse {
                    path: entry.path.clone(),
                    volume: entry.volume,
                    volumes,
                });
            }
        }
        Ok(())
    }

    pub fn validate(&self) -> Result<(), DraftError> {
        self.validate_volumes(self.options.volumes)
    }

    pub fn add(&mut self, directory: &str, mut files: Vec<NamedBytes>) -> Result<(), DraftError> {
        prepare_paths(directory, &mut files).map_err(|_| DraftError::InvalidName)?;
        let targets = insertion_indices(
            self.entries
                .iter()
                .map(|entry| ArchivePathKey::from_archive_str(&entry.path)),
            &files,
            ArchivePathKey::from_archive_str,
        );
        let entries = Arc::make_mut(&mut self.entries);
        for (index, file) in targets.into_iter().zip(files) {
            if let Some(entry) = entries.get_mut(index) {
                entry.replace_bytes(file.bytes);
            } else {
                entries.push(DraftEntry::replacement(
                    self.next_id,
                    file.name,
                    file.bytes,
                    self.options.compression,
                ));
                self.next_id = self.next_id.wrapping_add(1).max(1);
            }
        }
        Ok(())
    }

    pub fn replace(&mut self, id: u64, bytes: Vec<u8>) -> Result<(), DraftError> {
        self.entry_mut(id)?.replace_bytes(bytes);
        Ok(())
    }

    pub fn rename(&mut self, indices: &[usize], rename: Rename<'_>) -> Result<(), DraftError> {
        let entries = Arc::make_mut(&mut self.entries);
        for &index in indices {
            let entry = entries.get_mut(index).ok_or(DraftError::MissingEntry)?;
            entry.path = rename.apply(&normalized(&entry.path));
        }
        self.validate()
    }

    pub fn delete(&mut self, indices: &[usize]) -> Result<(), DraftError> {
        let ids = indices
            .iter()
            .map(|&index| {
                self.entries
                    .get(index)
                    .map(|entry| entry.id)
                    .ok_or(DraftError::MissingEntry)
            })
            .collect::<Result<HashSet<_>, _>>()?;
        Arc::make_mut(&mut self.entries).retain(|entry| !ids.contains(&entry.id));
        Ok(())
    }

    pub fn set_options(&mut self, name: &str, options: DzipOptions) -> Result<String, DraftError> {
        if !(1..=u16::MAX as usize).contains(&options.volumes) {
            return Err(DraftError::VolumeRange);
        }
        let name = crate::normalize_archive_name(name);
        component(&name).map_err(|_| DraftError::InvalidName)?;
        self.validate_volumes(options.volumes)?;
        self.options = options;
        Ok(name)
    }

    pub fn update_entry(
        &mut self,
        id: u64,
        compression: Option<Compression>,
        volume: Option<u16>,
    ) -> Result<(), DraftError> {
        if volume.is_some_and(|volume| usize::from(volume) >= self.options.volumes) {
            return Err(DraftError::InvalidVolume);
        }
        let entry = self.entry_mut(id)?;
        if let Some(compression) = compression {
            entry.replace_compression(compression);
        }
        if let Some(volume) = volume {
            entry.replace_volume(volume);
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    fn file(name: &str, byte: u8) -> NamedBytes {
        NamedBytes {
            name: name.into(),
            bytes: vec![byte],
        }
    }

    #[test]
    fn replacement_retains_the_first_spelling_id_and_volume() {
        let mut draft = DzipDraft::default();
        draft.options.volumes = 2;
        draft.add("Assets", vec![file("Audio", 1)]).unwrap();
        draft.update_entry(1, None, Some(1)).unwrap();
        draft
            .add(
                "assets",
                vec![file("AUDIO", 2), file("Audio", 3), file("Other", 4)],
            )
            .unwrap();
        let entry = draft.entry(1).unwrap();
        assert_eq!(entry.path, "Assets/Audio");
        assert_eq!(entry.volume, 1);
        assert_eq!(entry.bytes.as_ref().unwrap()[0], 3);
        draft.delete(&[0]).unwrap();
        assert_eq!(draft.entries[0].id, 2);
        assert_eq!(draft.entry(2).unwrap().path, "assets/Other");
    }

    #[test]
    fn invalid_volume_edits_leave_the_draft_unchanged() {
        let mut draft = DzipDraft::default();
        draft.options.volumes = 2;
        draft.add("", vec![file("entry", 1)]).unwrap();
        draft.update_entry(1, None, Some(1)).unwrap();
        let reduced = DzipOptions {
            volumes: 1,
            ..draft.options
        };
        assert_eq!(
            draft.set_options("new", reduced),
            Err(DraftError::VolumeInUse {
                path: "entry".into(),
                volume: 1,
                volumes: 1,
            })
        );
        assert_eq!(draft.options.volumes, 2);
        assert_eq!(
            draft.update_entry(1, Some(Compression::Copy), Some(2)),
            Err(DraftError::InvalidVolume)
        );
        assert_eq!(draft.entry(1).unwrap().volume, 1);
        assert_eq!(draft.entry(1).unwrap().compression, Compression::Dz);
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn session_lives_until_the_last_draft_snapshot_is_dropped() {
        use crate::processing::{build_archive, materialize_entries};
        use pollster::block_on;

        let mut draft = DzipDraft::default();
        draft.options.compression = Compression::Copy;
        draft.add("", vec![file("source", 42)]).unwrap();
        let built = block_on(build_archive(draft.build_request("test.dz".into()))).unwrap();
        let (_, opened) = DzipDraft::from_summary(built.summary, None);
        let snapshot = opened.clone();
        let read = opened.materialize(&[0]);
        drop(opened);
        assert_eq!(
            block_on(materialize_entries(read.clone())).unwrap()[0].bytes,
            [42]
        );
        drop(snapshot);
        assert!(block_on(materialize_entries(read)).is_err());
    }
}
