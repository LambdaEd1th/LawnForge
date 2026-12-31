//! Bound compressed originals independently of the open document count.
//! Eviction only changes save time. All editable data remains in the UI.

use lawnforge_archive as wire;
use pak_archive::PakArchive;
use std::collections::VecDeque;

const MAX_BYTES: usize = 128 * 1024 * 1024;
const MAX_DOCUMENTS: usize = 8;

#[derive(Default)]
pub(super) struct Originals {
    files: VecDeque<(u64, Vec<u8>)>,
}

impl Originals {
    pub(super) fn process(
        &mut self,
        kind: &str,
        id: Option<u64>,
        data: &[u8],
    ) -> Result<Vec<u8>, String> {
        match kind {
            wire::OPEN_PAK => {
                let archive = pak_archive::from_bytes(data).map_err(|e| e.to_string())?;
                let reply = wire::encode_positional(&archive)?;
                let reusable = archive.can_reuse_compression();
                drop(archive);
                if let Some(id) = id {
                    self.remove(id);
                    if reusable {
                        self.insert(id, data);
                    }
                }
                Ok(reply)
            }
            wire::SAVE_PAK => {
                let archive: PakArchive = wire::decode(data)?;
                let original = id.and_then(|id| self.get(id)).unwrap_or_default();
                pak_archive::to_bytes_reusing(&archive, original)
                    .map(|(bytes, _)| bytes)
                    .map_err(|e| e.to_string())
            }
            wire::CLOSE_PAK => {
                let bytes = data
                    .try_into()
                    .map_err(|_| "Invalid PAK session ID".to_string())?;
                self.remove(u64::from_le_bytes(bytes));
                Ok(Vec::new())
            }
            _ => Err(format!("Unknown archive task: {kind}")),
        }
    }

    fn remove(&mut self, id: u64) {
        self.files.retain(|(key, _)| *key != id);
    }

    fn get(&self, id: u64) -> Option<&[u8]> {
        self.files
            .iter()
            .find(|(key, _)| *key == id)
            .map(|(_, bytes)| bytes.as_slice())
    }

    fn insert(&mut self, id: u64, data: &[u8]) {
        if data.len() > MAX_BYTES {
            return;
        }
        let mut size = self
            .files
            .iter()
            .map(|(_, bytes)| bytes.len())
            .sum::<usize>();
        while self.files.len() >= MAX_DOCUMENTS || size + data.len() > MAX_BYTES {
            if let Some((_, bytes)) = self.files.pop_front() {
                size -= bytes.len();
            }
        }
        let mut original = Vec::new();
        if original.try_reserve_exact(data.len()).is_ok() {
            original.extend_from_slice(data);
            self.files.push_back((id, original));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ArchiveWorker, process};
    use pak_archive::{
        CompressionLevel, EncodeOptions, PakEntry, PakFormat, Reuse, from_bytes, to_bytes,
    };

    fn input(value: u8) -> Vec<u8> {
        let archive = PakArchive::new(
            EncodeOptions {
                format: PakFormat::Xbox360Xctd,
                compression_level: CompressionLevel::Fast,
                ..Default::default()
            },
            vec![PakEntry::new("path", vec![value; 4096])],
        )
        .unwrap();
        to_bytes(&archive).unwrap()
    }

    #[test]
    fn sessions_preserve_wire_encoding_and_fall_back_after_close_or_restart() {
        let mut worker = ArchiveWorker::default();
        let mut inputs = Vec::new();
        for id in [1, 2] {
            let bytes = input(id as u8);
            let archive = from_bytes(&bytes).unwrap();
            let kind = wire::pak_session_kind(wire::OPEN_PAK, id);
            let reply = process(&mut worker, &kind, &bytes).unwrap();
            assert_eq!(reply, wire::encode_positional(&archive).unwrap());
            inputs.push((bytes, wire::encode(&archive).unwrap()));
        }
        for (index, (bytes, model)) in inputs.iter().enumerate() {
            let kind = wire::pak_session_kind(wire::SAVE_PAK, index as u64 + 1);
            let saved = process(&mut worker, &kind, model).unwrap();
            assert_eq!(saved, *bytes);
        }
        process(&mut worker, wire::CLOSE_PAK, &1u64.to_le_bytes()).unwrap();
        assert!(worker.pak.get(1).is_none());
        assert_eq!(worker.pak.get(2), Some(inputs[1].0.as_slice()));
        let kind = wire::pak_session_kind(wire::SAVE_PAK, 1);
        for service in [&mut worker, &mut ArchiveWorker::default()] {
            let saved = process(service, &kind, &inputs[0].1).unwrap();
            let expected = from_bytes(&inputs[0].0).unwrap();
            assert_eq!(saved, to_bytes(&expected).unwrap());
            assert_eq!(from_bytes(&saved).unwrap(), expected);
        }
    }

    #[test]
    fn session_edit_checks_content_and_eviction_only_loses_compression_reuse() {
        let mut service = Originals::default();
        let bytes = input(3);
        let model = service.process(wire::OPEN_PAK, Some(1), &bytes).unwrap();
        let mut edited: PakArchive = wire::decode(&model).unwrap();
        edited.set_entry_data(0, vec![4; 4096]).unwrap();
        let request = wire::encode(&edited).unwrap();
        let output = service.process(wire::SAVE_PAK, Some(1), &request).unwrap();
        let (expected, report) = pak_archive::to_bytes_reusing(&edited, &bytes).unwrap();
        assert!(matches!(
            report.reuse,
            Reuse::Xctd {
                rewritten_groups: 1,
                ..
            }
        ));
        assert_eq!(output, expected);
        for id in 2..=(MAX_DOCUMENTS as u64 + 1) {
            service.process(wire::OPEN_PAK, Some(id), &bytes).unwrap();
        }
        assert!(service.get(1).is_none());
        assert_eq!(service.files.len(), MAX_DOCUMENTS);
        let output = service.process(wire::SAVE_PAK, Some(1), &request).unwrap();
        assert_eq!(from_bytes(&output).unwrap(), edited);
    }
}
