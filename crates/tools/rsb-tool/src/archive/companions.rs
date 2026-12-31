//! Read-only, source-scoped access to files linked from a handed-off entry.
//! Consumers never need packet metadata, editing state or an open RSB tab.
use super::snapshot::ArchiveSnapshot;
use crate::resources::{ResourceLocation, actions::ResourceReader, normalize_path, sizes};
use std::sync::Arc;

#[derive(Clone)]
pub struct CompanionSource {
    snapshot: Arc<ArchiveSnapshot>,
    selected: Companion,
}

#[derive(Clone)]
pub struct Companion(ResourceLocation);

impl Companion {
    pub fn name(&self) -> String {
        format!("{}/{}", self.0.packet_name, self.0.path.replace('\\', "/"))
    }

    pub fn same_file(&self, other: &Self) -> bool {
        self.0.packet_index == other.0.packet_index
            && normalize_path(&self.0.path) == normalize_path(&other.0.path)
    }
}

impl CompanionSource {
    pub fn new(snapshot: ArchiveSnapshot, selected: ResourceLocation) -> Self {
        Self {
            snapshot: Arc::new(snapshot),
            selected: Companion(selected),
        }
    }

    pub fn selected(&self) -> &Companion {
        &self.selected
    }

    pub fn same_files(&self, other: &Self) -> bool {
        self.snapshot.same_files(&other.snapshot)
    }

    /// Include the selected file even if a partial index or an unrelated
    /// extension would have excluded it from a name-based scan.
    pub async fn entries(&self, accept: fn(&str) -> bool) -> Vec<Companion> {
        let state = &self.snapshot;
        let mut entries = sizes::linked_files(&state.document, &state.edits, &state.removed)
            .await
            .into_iter()
            .filter(|loc| accept(&loc.path))
            .map(Companion)
            .collect::<Vec<_>>();
        if !entries.iter().any(|entry| entry.same_file(&self.selected)) {
            entries.push(self.selected.clone());
        }
        entries
    }

    /// Each scan retains at most one decompressed packet across reads.
    pub fn reader(&self) -> CompanionReader {
        CompanionReader(self.snapshot.reader())
    }
}

pub struct CompanionReader(ResourceReader);

impl CompanionReader {
    pub async fn read(&mut self, entry: &Companion) -> Result<Vec<u8>, String> {
        Ok(self.0.extract_location(&entry.0).await?.into_bytes().1)
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use crate::{
        archive::editing::record_edit,
        edit_fixture::{archive, file},
        processing::load_manifest_packet,
    };
    use pollster::block_on;

    #[test]
    fn companion_identity_includes_packet_and_normalized_path() {
        let selected = Companion(ResourceLocation {
            packet_index: 0,
            packet_name: "first".into(),
            path: r"AUDIO\42.WEM".into(),
        });
        let mut other = selected.clone();
        other.0.path = "audio/42.wem".into();
        assert!(selected.same_file(&other));
        assert_eq!(selected.name(), "first/AUDIO/42.WEM");
        other.0.packet_index = 1;
        assert!(!selected.same_file(&other));
    }

    #[test]
    fn handoff_keeps_the_selected_edit_after_the_source_changes_and_closes() {
        let mut snapshot = ArchiveSnapshot::new((*archive()).clone());
        assert!(Arc::ptr_eq(
            &snapshot.document,
            &snapshot.presentation_archive()
        ));
        assert!(Arc::ptr_eq(&snapshot.ptx, &snapshot.clone().ptx));
        let index = snapshot
            .document
            .packets
            .iter()
            .find(|p| p.info.name == "Data_Common")
            .unwrap()
            .index;
        let location = ResourceLocation {
            packet_index: index,
            packet_name: "Data_Common".into(),
            path: "media.bnk".into(),
        };
        let before = CompanionSource::new(snapshot.clone(), location.clone());
        let previous = block_on(load_manifest_packet(snapshot.document.clone(), index)).unwrap();
        let mut edited = previous.clone();
        edited.files = Arc::new(vec![
            file("media.bnk", b"bank".to_vec()),
            file("audio/99.wem", b"edited stream".to_vec()),
        ]);
        record_edit(&mut snapshot.edits, &previous, edited);
        let source = CompanionSource::new(snapshot.clone(), location.clone());
        assert!(!source.same_files(&before));
        assert!(source.same_files(&CompanionSource::new(snapshot.clone(), location.clone())));
        snapshot.removed.insert(index);
        let removed = CompanionSource::new(snapshot, location);
        assert!(!source.same_files(&removed));
        let entries = block_on(source.entries(|path| path.ends_with(".wem")));
        assert_eq!(
            entries
                .iter()
                .filter(|e| e.same_file(source.selected()))
                .count(),
            1
        );
        let audio = entries
            .iter()
            .find(|entry| entry.name().ends_with("audio/99.wem"))
            .unwrap();
        assert!(block_on(removed.reader().read(audio)).is_err());
        let mut reader = source.reader();
        let bank = source.selected().clone();
        drop(source);
        assert_eq!(block_on(reader.read(&bank)).unwrap(), b"bank");
        assert_eq!(block_on(reader.read(audio)).unwrap(), b"edited stream");
    }
}
