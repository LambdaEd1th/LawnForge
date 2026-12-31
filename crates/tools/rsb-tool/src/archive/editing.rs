use crate::archive::domain::{ArchiveDocument, PacketDocument, PacketRecord};
use rsb_archive::{
    PackedRsgInfo, RsbPtxInfo, RsgHeader, RsgInfo, RsgPacketGroup, RsgPlanAddition, RsgPlanEdit,
    RsgProfile, UnpackedFile, pack_rsg_with_profile,
};
use std::collections::{BTreeMap, BTreeSet};
use std::io::Cursor;
use std::sync::Arc;

const PACKET_ALIGNMENT: usize = 0x1000;

#[derive(Clone)]
pub struct EditedPacket {
    pub original_paths: Arc<Vec<String>>,
    pub document: Arc<PacketDocument>,
}

impl PartialEq for EditedPacket {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.original_paths, &other.original_paths)
            && Arc::ptr_eq(&self.document, &other.document)
    }
}

pub type PacketEdits = BTreeMap<usize, EditedPacket>;
pub type RemovedPackets = BTreeSet<usize>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AddedFile {
    pub name: String,
    pub data: Vec<u8>,
}

/// Keep display paths in the edit model. Only the packet writer receives
/// encoded keys. A multi-packet resource edit shares one lookup and worker.
pub(crate) struct PacketPacker<'a> {
    keys: rsb_archive::RsbResourceKeys<'a>,
    #[cfg(target_arch = "wasm32")]
    worker: crate::web::resource_edit::EditWorker,
}

impl<'a> PacketPacker<'a> {
    pub(crate) fn new(archive: &'a ArchiveDocument) -> Self {
        Self {
            keys: rsb_archive::RsbResourceKeys::new(&archive.file_index),
            #[cfg(target_arch = "wasm32")]
            worker: Default::default(),
        }
    }

    pub(crate) async fn repack(
        &mut self,
        original: &PacketDocument,
        name: String,
        version: u32,
        flags: u32,
        files: Vec<UnpackedFile>,
    ) -> Result<PacketDocument, String> {
        #[cfg(not(target_arch = "wasm32"))]
        let raw = pack_edits(original, &files, version, flags, Some(&self.keys))?;
        #[cfg(target_arch = "wasm32")]
        let raw = self
            .worker
            .pack(&self.keys, original, version, flags, &files)
            .await?;
        repacked_packet(original, name, raw, files)
    }
}

pub fn repack_packet(
    original: &PacketDocument,
    name: String,
    compression_flags: u32,
    files: Vec<UnpackedFile>,
) -> Result<PacketDocument, String> {
    let header = original.header()?;
    let raw = pack_edits(original, &files, header.version, compression_flags, None)?;
    repacked_packet(original, name, raw, files)
}

/// Leave untouched entries alone, including legacy files in an otherwise
/// editable packet. Only the destination packet determines the profile.
pub(crate) fn changed_rtons(
    original: &PacketDocument,
    files: &[UnpackedFile],
    profile: RsgProfile,
) -> BTreeSet<usize> {
    if profile != RsgProfile::China {
        return BTreeSet::new();
    }
    let is_rton = |file: &UnpackedFile| {
        file.data.starts_with(b"RTON")
            && file
                .path
                .rsplit_once('.')
                .is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("rton"))
    };
    let before: BTreeMap<_, _> = original
        .files
        .iter()
        .filter(|file| is_rton(file))
        .map(|file| (rsb_archive::path_key(&file.path), file.data.as_slice()))
        .collect();
    files
        .iter()
        .enumerate()
        .filter_map(|(i, file)| {
            (is_rton(file)
                && before.get(&rsb_archive::path_key(&file.path)).copied()
                    != Some(file.data.as_slice()))
            .then_some(i)
        })
        .collect()
}

pub(crate) fn check_china_rton(file: &UnpackedFile) -> Result<(), String> {
    use serde_rton::{FileVersion, Frame, china};
    let check = || -> serde_rton::Result<()> {
        let frame = Frame::from_bytes(&file.data)?;
        match frame.version() {
            FileVersion::Standard => frame.validate_china(),
            FileVersion::Indexed => Ok(china::validate_value(frame.value())?),
        }
    };
    check().map_err(|error| format!("{} · 国服 RTON 格式不兼容：{error}", file.path))
}

fn pack_edits(
    original: &PacketDocument,
    files: &[UnpackedFile],
    version: u32,
    flags: u32,
    keys: Option<&rsb_archive::RsbResourceKeys<'_>>,
) -> Result<Vec<u8>, String> {
    let profile = original.header()?.profile;
    for i in changed_rtons(original, files, profile) {
        check_china_rton(&files[i])?;
    }
    pack_with_keys(files, version, flags, profile, keys)
}

pub(crate) fn pack_files(
    files: &[UnpackedFile],
    version: u32,
    compression_flags: u32,
    profile: RsgProfile,
) -> Result<Vec<u8>, String> {
    pack_with_keys(files, version, compression_flags, profile, None)
}

fn pack_with_keys(
    files: &[UnpackedFile],
    version: u32,
    flags: u32,
    profile: RsgProfile,
    keys: Option<&rsb_archive::RsbResourceKeys<'_>>,
) -> Result<Vec<u8>, String> {
    let mut packed = Cursor::new(Vec::new());
    match keys {
        Some(keys) => keys.pack(&mut packed, files, version, flags, profile),
        None => pack_rsg_with_profile(&mut packed, files, version, flags, profile),
    }
    .map_err(|error| error.to_string())?;
    let mut raw = packed.into_inner();
    raw.resize(raw.len().next_multiple_of(PACKET_ALIGNMENT), 0);
    Ok(raw)
}

fn parse_header(raw: &[u8], profile: RsgProfile) -> Result<RsgHeader, String> {
    RsgHeader::read_from(&mut Cursor::new(raw))
        .and_then(|header| header.with_profile(profile))
        .map_err(|error| error.to_string())
}

pub(crate) fn repacked_packet(
    original: &PacketDocument,
    name: String,
    raw: Vec<u8>,
    files: Vec<UnpackedFile>,
) -> Result<PacketDocument, String> {
    let header = parse_header(&raw, original.header()?.profile)?;
    let mut record = original.record.clone();
    record.info.name = name;
    record.info.ptx_number = u32::try_from(files.iter().filter(|file| file.is_part1).count())
        .map_err(|_| "RSG 纹理数量超过 u32".to_string())?;
    record.info.rsg_length =
        u32::try_from(raw.len()).map_err(|_| "RSG 包大小超过 4 GiB".to_string())?;
    record.info.packet_head_info = Some(header.descriptor_fields().to_vec());
    record.header = Some(header);
    record.error = None;
    Ok(PacketDocument::new(record, raw, files))
}

pub fn create_empty_packet(
    packet_index: usize,
    name: String,
    version: u32,
    compression_flags: u32,
) -> Result<PacketDocument, String> {
    create_empty_packet_with_profile(
        packet_index,
        name,
        version,
        compression_flags,
        RsgProfile::Standard,
    )
}

pub(super) fn create_empty_packet_with_profile(
    packet_index: usize,
    name: String,
    version: u32,
    compression_flags: u32,
    profile: RsgProfile,
) -> Result<PacketDocument, String> {
    let raw = pack_files(&[], version, compression_flags, profile)?;
    let header = parse_header(&raw, profile)?;
    let rsg_length = u32::try_from(raw.len()).map_err(|_| "RSG 包大小超过 4 GiB".to_string())?;
    Ok(PacketDocument::new(
        PacketRecord {
            index: packet_index,
            info: RsgInfo {
                name,
                rsg_offset: 0,
                rsg_length,
                pool_index: i32::try_from(packet_index)
                    .map_err(|_| "RSG 包索引超过 i32".to_string())?,
                ptx_number: 0,
                ptx_before_number: 0,
                packet_head_info: Some(header.descriptor_fields().to_vec()),
            },
            header: Some(header),
            error: None,
        },
        raw,
        Vec::new(),
    ))
}

pub fn record_edit(
    edits: &mut PacketEdits,
    previous: &PacketDocument,
    document: PacketDocument,
) -> Arc<PacketDocument> {
    let packet_index = document.record.index;
    let original_paths = edits
        .get(&packet_index)
        .map(|edit| edit.original_paths.clone())
        .unwrap_or_else(|| {
            Arc::new(
                previous
                    .files
                    .iter()
                    .map(|file| file.path.clone())
                    .collect(),
            )
        });
    let document = Arc::new(document);
    edits.insert(
        packet_index,
        EditedPacket {
            original_paths,
            document: document.clone(),
        },
    );
    document
}

pub fn record_addition(edits: &mut PacketEdits, document: PacketDocument) -> Arc<PacketDocument> {
    let packet_index = document.record.index;
    let document = Arc::new(document);
    edits.insert(
        packet_index,
        EditedPacket {
            original_paths: Arc::new(Vec::new()),
            document: document.clone(),
        },
    );
    document
}

/// Shifts the global PTX range of packets after `packet_index`.
///
/// The source bytes and original PTX table remain untouched so dirty-state
/// comparison and the final archive rebuild still have an immutable baseline.
/// Only the in-memory packet ranges and header count are updated for continued
/// browsing before the archive is saved.
pub fn shift_texture_ranges_after(
    archive: &ArchiveDocument,
    edits: &mut PacketEdits,
    packet_index: usize,
    delta: i64,
) -> Result<ArchiveDocument, String> {
    shift_texture_ranges(archive, edits, BTreeMap::from([(packet_index, delta)]))
}

/// Apply all changed PTX counts in one pass over the packet tables, including
/// unsaved additions. The offset of a packet depends only on earlier deltas.
pub(crate) fn shift_texture_ranges(
    archive: &ArchiveDocument,
    edits: &mut PacketEdits,
    mut changes: BTreeMap<usize, i64>,
) -> Result<ArchiveDocument, String> {
    changes.retain(|_, delta| *delta != 0);
    if changes.is_empty() {
        return Ok(archive.clone());
    }
    let mut total = 0_i64;
    for delta in changes.values_mut() {
        total = total.checked_add(*delta).ok_or("全局 PTX 数量溢出")?;
        *delta = total;
    }
    let before = |index| changes.range(..index).next_back().map_or(0, |(_, &n)| n);
    let mut updated = archive.clone();
    updated.header.ptx_number = shift_u32(updated.header.ptx_number, total, "全局 PTX 数量")?;
    for record in Arc::make_mut(&mut updated.packets) {
        if changes.contains_key(&record.index)
            && let Some(edit) = edits.get(&record.index)
        {
            record.info.ptx_number = edit.document.record.info.ptx_number;
        }
        record.info.ptx_before_number = shift_u32(
            record.info.ptx_before_number,
            before(record.index),
            "PTX 起始序号",
        )?;
    }
    for (&index, edit) in edits.iter_mut() {
        let delta = before(index);
        if delta != 0 {
            let mut document = edit.document.as_ref().clone();
            document.record.info.ptx_before_number = shift_u32(
                document.record.info.ptx_before_number,
                delta,
                "已编辑 RSG 的 PTX 起始序号",
            )?;
            edit.document = Arc::new(document);
        }
    }
    Ok(updated)
}

fn shift_u32(value: u32, delta: i64, label: &str) -> Result<u32, String> {
    let shifted = i64::from(value)
        .checked_add(delta)
        .ok_or_else(|| format!("{label}溢出"))?;
    u32::try_from(shifted).map_err(|_| format!("{label}超出 u32 范围"))
}

/// Build lightweight layout inputs; each payload shares the existing encoded bytes.
pub fn archive_edit(
    archive: &ArchiveDocument,
    edits: &PacketEdits,
    removed: &RemovedPackets,
    ptx_infos: &[RsbPtxInfo],
) -> super::save::SaveEdit {
    let mut change = super::save::SaveEdit::default();
    for &index in archive.original_names.keys() {
        if !removed.contains(&index) && !edits.contains_key(&index) {
            change.layout.packets.push(RsgPlanEdit {
                packet_index: index,
                name: archive.packets[index].info.name.clone(),
                original_paths: Vec::new(),
                payload: None,
            });
        }
    }
    for (&index, edit) in edits {
        let document = &edit.document;
        let name = document.record.info.name.clone();
        let payload = PackedRsgInfo {
            slot: change.packed.len(),
            length: document.raw.len(),
            header: document
                .record
                .header
                .clone()
                .expect("edited packets have a validated header"),
            files: document
                .files
                .iter()
                .map(|f| (f.path.clone(), f.part1_info.as_ref().map(|p| p.id)))
                .collect(),
        };
        change.packed.push(document.raw.clone());
        if index < archive.packets.len() {
            change.layout.packets.push(RsgPlanEdit {
                packet_index: index,
                name,
                original_paths: edit.original_paths.as_ref().clone(),
                payload: Some(payload),
            });
        } else {
            change.layout.added_packets.push(RsgPlanAddition {
                group: Some(RsgPacketGroup {
                    name: name.clone(),
                    is_composite: false,
                    category: ["0".into(), String::new()],
                }),
                name,
                payload,
            });
        }
    }
    change.layout.removed_packets = removed.iter().copied().collect();
    change.layout.ptx_infos = (ptx_infos != archive.ptx_infos.as_ref()).then(|| ptx_infos.to_vec());
    change
}

#[cfg(not(target_arch = "wasm32"))]
pub use crate::archive::save::rebuild_native as rebuild_archive;

pub fn edited_packet_record(archive_record: &PacketRecord, edits: &PacketEdits) -> PacketRecord {
    edits
        .get(&archive_record.index)
        .map(|edit| edit.document.record.clone())
        .unwrap_or_else(|| archive_record.clone())
}

pub fn visible_packet_records(
    archive: &ArchiveDocument,
    edits: &PacketEdits,
    removed: &RemovedPackets,
) -> Vec<PacketRecord> {
    let original_count = archive.packets.len();
    let mut records = archive
        .packets
        .iter()
        .filter(|record| !removed.contains(&record.index))
        .map(|record| edited_packet_record(record, edits))
        .collect::<Vec<_>>();
    records.extend(
        edits
            .range(original_count..)
            .map(|(_, edit)| edit.document.record.clone()),
    );
    records
}

pub fn visible_packet_count(
    archive: &ArchiveDocument,
    edits: &PacketEdits,
    removed: &RemovedPackets,
) -> usize {
    let original_count = archive.packets.len();
    let removed_originals = removed.range(..original_count).count();
    let additions = edits.range(original_count..).count();
    original_count
        .saturating_sub(removed_originals)
        .saturating_add(additions)
}

pub fn packet_record(
    archive: &ArchiveDocument,
    edits: &PacketEdits,
    packet_index: usize,
) -> Option<PacketRecord> {
    packet_record_ref(archive, edits, packet_index).cloned()
}

pub fn packet_record_ref<'a>(
    archive: &'a ArchiveDocument,
    edits: &'a PacketEdits,
    packet_index: usize,
) -> Option<&'a PacketRecord> {
    edits
        .get(&packet_index)
        .map(|edit| &edit.document.record)
        .or_else(|| archive.packets.get(packet_index))
}

pub fn next_added_packet_index(original_packet_count: usize, edits: &PacketEdits) -> usize {
    edits
        .range(original_packet_count..)
        .next_back()
        .map_or(original_packet_count, |(index, _)| index.saturating_add(1))
}

pub use rsb_archive::normalize_path as normalize_archive_path;

pub fn join_archive_path(directory: &[String], name: &str) -> String {
    let mut components = directory.to_vec();
    components.extend(
        normalize_archive_path(name)
            .split('/')
            .filter(|component| !component.is_empty())
            .map(str::to_string),
    );
    components.join("/")
}

#[cfg(test)]
mod tests {
    use super::{
        PacketEdits, RemovedPackets, archive_edit, create_empty_packet, join_archive_path,
        normalize_archive_path, record_addition, record_edit, shift_texture_ranges_after,
    };
    use crate::archive::domain::{ArchiveDocument, PacketDocument, PacketRecord};
    use crate::archive::loader::ArchiveSource;
    use rsb_archive::{RsbHeader, RsbPtxInfo, RsgHeader, RsgInfo};
    use std::sync::Arc;

    #[test]
    fn normalizes_added_archive_paths() {
        assert_eq!(
            normalize_archive_path(r"\DATA\\LEVELS/../ONE.RTON"),
            "DATA/LEVELS/ONE.RTON"
        );
        assert_eq!(
            join_archive_path(&["DATA".into(), "LEVELS".into()], "ONE.RTON"),
            "DATA/LEVELS/ONE.RTON"
        );
    }

    #[test]
    fn creates_an_empty_part0_rsg_as_an_archive_addition() {
        let document = create_empty_packet(3, "NewPacket".into(), 4, 2).unwrap();
        assert_eq!(document.record.info.name, "NewPacket");
        assert_eq!(document.record.index, 3);
        assert_eq!(document.record.header.as_ref().unwrap().version, 4);
        assert_eq!(document.record.header.as_ref().unwrap().flags, 2);
        assert!(document.files.is_empty());

        let mut edits = PacketEdits::new();
        record_addition(&mut edits, document);
        let archive = crate::edit_fixture::archive();
        let save = archive_edit(&archive, &edits, &RemovedPackets::new(), &archive.ptx_infos);
        assert!(Arc::ptr_eq(&save.packed[0], &edits[&3].document.raw));
        let edit = save.layout;
        assert!(edit.packets.is_empty());
        assert_eq!(edit.added_packets.len(), 1);
        assert_eq!(edit.added_packets[0].name, "NewPacket");
        assert!(edit.added_packets[0].payload.files.is_empty());
    }

    #[test]
    fn shifts_following_texture_ranges_in_archive_and_pending_edits() {
        let packet_record = |index, ptx_before_number| PacketRecord {
            index,
            info: RsgInfo {
                name: format!("Packet{index}"),
                rsg_offset: 0,
                rsg_length: 0,
                pool_index: index as i32,
                ptx_number: 1,
                ptx_before_number,
                packet_head_info: None,
            },
            header: Some(RsgHeader::default()),
            error: None,
        };
        let records = vec![packet_record(0, 0), packet_record(1, 1)];
        let archive = ArchiveDocument {
            display_name: "memory.rsb".into(),
            rsg_profile: Default::default(),
            profile_ambiguous: false,
            byte_len: 0,
            header: RsbHeader {
                ptx_number: 2,
                ..Default::default()
            },
            resource_count: 0,
            file_index: Arc::new(Vec::new()),
            packets: Arc::new(records.clone()),
            ptx_infos: Arc::new(vec![RsbPtxInfo::default(); 2]),
            warnings: Arc::new(Vec::new()),
            channel_order_mode: crate::archive::domain::ArchiveChannelOrderMode::Auto,
            ios_source: false,
            source: ArchiveSource::Memory(Arc::new(Vec::new())),
            metadata_override: None,
            original_names: Default::default(),
        };
        let later = PacketDocument::new(records[1].clone(), Vec::new(), Vec::new());
        let mut edits = PacketEdits::new();
        record_edit(&mut edits, &later, later.clone());

        let shifted = shift_texture_ranges_after(&archive, &mut edits, 0, 1).unwrap();
        assert_eq!(shifted.header.ptx_number, 3);
        assert_eq!(shifted.packets[0].info.ptx_before_number, 0);
        assert_eq!(shifted.packets[1].info.ptx_before_number, 2);
        assert_eq!(
            edits[&1].document.record.info.ptx_before_number,
            shifted.packets[1].info.ptx_before_number
        );
    }
}
