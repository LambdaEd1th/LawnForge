//! Unpacked file sizes read from RSG file-list metadata.
//!
//! The file list stores an offset and size for every entry inside the (possibly
//! compressed) part data. Reading just that metadata avoids unpacking packet
//! payloads, which keeps large archives practical in the browser.

use crate::archive::domain::ArchiveDocument;
use crate::archive::editing::{PacketEdits, RemovedPackets};
use crate::resources::{FileSizeMap, ResourceLocation, normalize_path, physical_files};
use rsb_archive::RsgDirectory;
use std::collections::BTreeSet;
use std::sync::Arc;

const MAX_FILE_LIST_BYTES: usize = 16 * 1024 * 1024;

pub async fn load_file_sizes(
    archive: Arc<ArchiveDocument>,
    edits: PacketEdits,
    removed: RemovedPackets,
) -> FileSizeMap {
    let files = physical_files(&archive, &edits, &removed);
    load_sizes_for(&archive, &edits, &files).await
}

pub(crate) async fn load_sizes_for(
    archive: &ArchiveDocument,
    edits: &PacketEdits,
    files: &[ResourceLocation],
) -> FileSizeMap {
    let packets = files
        .iter()
        .map(|file| file.packet_index)
        .collect::<BTreeSet<_>>();
    let mut sizes = FileSizeMap::new();
    for packet_index in packets {
        if let Some(edit) = edits.get(&packet_index) {
            for file in edit.document.files.iter() {
                sizes.insert(
                    (packet_index, normalize_path(&file.path)),
                    file.data.len() as u64,
                );
            }
            continue;
        }
        let Some(files) = packet_list(archive, packet_index).await else {
            continue;
        };
        for item in files.entries() {
            sizes.insert(
                (packet_index, normalize_path(&item.path)),
                u64::from(item.size),
            );
        }
    }
    sizes
}

async fn packet_list(archive: &ArchiveDocument, packet_index: usize) -> Option<RsgDirectory> {
    let length = archive
        .packets
        .get(packet_index)?
        .header
        .as_ref()?
        .file_list_length as usize;
    if length == 0 || length > MAX_FILE_LIST_BYTES {
        return None;
    }
    crate::processing::read_directory(archive, packet_index)
        .await
        .ok()
}

/// Use the bundle index when available. Older/stripped bundles may have
/// only packet file lists. Read those lists without decompressing audio.
pub async fn linked_files(
    archive: &ArchiveDocument,
    edits: &PacketEdits,
    removed: &RemovedPackets,
) -> Vec<ResourceLocation> {
    let mut files = physical_files(archive, edits, removed);
    let indexed = files
        .iter()
        .map(|loc| loc.packet_index)
        .collect::<BTreeSet<_>>();
    let before = files.len();
    for record in archive.packets.iter() {
        let index = record.index;
        if indexed.contains(&index) || edits.contains_key(&index) || removed.contains(&index) {
            continue;
        }
        let Some(list) = packet_list(archive, index).await else {
            continue;
        };
        files.extend(
            list.into_entries()
                .into_iter()
                .map(|entry| ResourceLocation {
                    packet_index: index,
                    packet_name: record.info.name.clone(),
                    path: entry.path,
                }),
        );
    }
    if files.len() != before {
        files.sort();
        files.dedup();
    }
    files
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linked_files_recover_an_unindexed_packet_without_reviving_removals() {
        let mut archive = (*crate::edit_fixture::archive()).clone();
        let packet = archive
            .packets
            .iter()
            .find(|p| p.info.name == "Data_Common")
            .unwrap();
        let index = packet.index;
        let pool = packet.info.pool_index;
        Arc::make_mut(&mut archive.file_index).retain(|entry| entry.pool_index != pool);
        let files = pollster::block_on(linked_files(
            &archive,
            &PacketEdits::new(),
            &RemovedPackets::new(),
        ));
        assert_eq!(
            files
                .iter()
                .filter(|loc| loc.packet_index == index
                    && normalize_path(&loc.path) == "DATA/CONFIG.TXT")
                .count(),
            1
        );
        archive.file_index = Arc::default();
        let files = pollster::block_on(linked_files(
            &archive,
            &PacketEdits::new(),
            &RemovedPackets::from([index]),
        ));
        assert!(!files.is_empty());
        assert!(files.iter().all(|loc| loc.packet_index != index));
    }

    #[test]
    fn reads_unpacked_sizes_from_rsg_file_lists() {
        let archive = crate::edit_fixture::archive();
        let sizes = pollster::block_on(load_file_sizes(
            archive.clone(),
            PacketEdits::default(),
            RemovedPackets::default(),
        ));
        let size_for = |packet_name: &str, path: &str| {
            let packet = archive
                .packets
                .iter()
                .find(|packet| packet.info.name == packet_name)
                .expect("fixture packet");
            sizes.get(&(packet.index, normalize_path(path))).copied()
        };
        assert_eq!(size_for("Data_Common", "data/config.txt"), Some(15));
        assert_eq!(size_for("Textures_768", "atlases/test.ptx"), Some(64));
    }
}
