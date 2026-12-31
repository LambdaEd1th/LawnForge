//! A browser File is immutable. Keep at most one small, dedicated manifest
//! packet in JS memory so browsing, editing and saving can share its bytes.
use super::read_slice;
use crate::{
    archive::{domain::PacketRecord, loader::ArchiveSource},
    resources::is_manifest_path,
};
use js_sys::Uint8Array;
use rsb_archive::{RSG_DATA_ALIGNMENT, RsbPlanEdit, RsgDirectory, RsgPart};
use std::sync::{Arc, OnceLock};

const LIMIT: usize = 16 * 1024 * 1024;

struct Packet {
    start: u64,
    bytes: Uint8Array,
}

#[derive(Clone, Default)]
pub struct ManifestCache(Arc<OnceLock<Packet>>);

impl ManifestCache {
    pub(crate) fn read(&self, offset: u64, len: usize) -> Option<Uint8Array> {
        let packet = self.0.get()?;
        let start = u32::try_from(offset.checked_sub(packet.start)?).ok()?;
        let end = start.checked_add(u32::try_from(len).ok()?)?;
        (end <= packet.bytes.length()).then(|| packet.bytes.subarray(start, end))
    }

    pub(crate) fn store(&self, start: u64, bytes: Uint8Array) {
        if bytes.length() as usize <= LIMIT {
            let _ = self.0.set(Packet { start, bytes });
        }
    }

    /// Reading both raw representations together costs only the RSG header
    /// and alignment. Never turn a selective read of a mixed packet into a
    /// full download or retain an unbounded number of manifests.
    pub(crate) async fn prepare(
        source: &ArchiveSource,
        record: &PacketRecord,
        directory: &RsgDirectory,
    ) {
        let ArchiveSource::WebFile { file, manifest, .. } = source else {
            return;
        };
        let len = record.info.rsg_length as usize;
        if len > LIMIT || manifest.0.get().is_some() {
            return;
        }
        let mut remaining = len;
        for entry in directory.entries() {
            if entry.texture.is_some() || !is_manifest_path(&entry.path) {
                return;
            }
            let Some(left) = remaining.checked_sub(entry.size as usize) else {
                return;
            };
            remaining = left;
        }
        // The directory and each of the two files are aligned independently.
        // A tiny RTON + NEWTON pair can occupy three entire 4 KiB pages.
        if remaining == len || remaining > 3 * RSG_DATA_ALIGNMENT {
            return;
        }
        let offset = u64::from(record.info.rsg_offset);
        if let Ok(bytes) = read_slice(file, offset, len).await {
            manifest.store(offset, bytes);
        }
    }

    /// The exact Uint8Array used to construct the new File may seed its
    /// own cache. Never reuse an offset or cache from the original File.
    pub(crate) fn edited_slot(layout: &RsbPlanEdit) -> Option<usize> {
        layout
            .packets
            .iter()
            .filter_map(|edit| edit.payload.as_ref())
            .chain(layout.added_packets.iter().map(|edit| &edit.payload))
            .find(|p| {
                p.length <= LIMIT
                    && p.header.section(RsgPart::General).is_flat()
                    && !p.files.is_empty()
                    && p.files
                        .iter()
                        .all(|(name, id)| id.is_none() && is_manifest_path(name))
            })
            .map(|p| p.slot)
    }
}
