//! Real China v4 packets share flag 2 across raw files and Zstandard PTX.
use super::{
    domain::{ArchiveDocument, compression_options},
    editing::{self, PacketEdits},
    loader::open_memory,
    packets::{PacketChange, PacketEdit},
    save::rebuild_native,
};
use crate::{edit_fixture, preview, processing::PacketReader, resources};
use rsb_archive::{RsgPart, RsgProfile};
use rsb_preview_worker::{PacketRequest, perform_borrowed, unpack_packet};
use std::sync::Arc;

fn china() -> Arc<ArchiveDocument> {
    Arc::new(open_memory("china.rsb".into(), edit_fixture::china_bytes()).unwrap())
}

fn transaction(archive: Arc<ArchiveDocument>) -> PacketEdit {
    PacketEdit {
        ptx: archive.ptx_infos.as_ref().clone(),
        archive,
        edits: Default::default(),
        removed: Default::default(),
    }
}

#[test]
fn direct_reads_full_packets_and_workers_agree_on_manifest_and_equal_size_ptx() {
    let doc = china();
    assert_eq!(doc.rsg_profile, RsgProfile::China);
    assert_eq!(doc.packets[2].compression_label(), "Raw");
    assert_eq!(doc.packets[1].compression_label(), "Part 1 · Zstandard");
    let header = doc.packets[1].header.as_ref().unwrap();
    let tex = header.section(RsgPart::Texture);
    assert_eq!(tex.size, tex.stored_size);
    assert!(!tex.is_flat());

    pollster::block_on(async {
        for record in doc.packets.iter() {
            let packet = doc.load_packet(record.index).unwrap();
            let worker = unpack_packet(PacketRequest {
                raw: packet.raw.as_ref().clone(),
                profile: doc.rsg_profile,
            })
            .unwrap();
            let mut reader = PacketReader::open(&doc, record.index, None).await.unwrap();
            assert_eq!(worker.files.len(), packet.files.len());
            for (file, other) in packet.files.iter().zip(worker.files) {
                assert_eq!(file.data, other.data);
                let selected = reader.read(&doc, &file.path).await.unwrap();
                assert_eq!(file.data, selected.file.bytes());
                if file.path.to_ascii_lowercase().ends_with(".rton") {
                    let manifest =
                        resources::parse_manifest(&file.path, selected.file.bytes()).unwrap();
                    assert_eq!(manifest.resources.len(), 3);
                }
            }
        }
    });

    let packet = Arc::new(doc.load_packet(1).unwrap());
    assert_eq!(packet.files[0].data, [20, 40, 60, 255].repeat(16));
    let export = preview::prepare_png_export(&doc, packet, 0).unwrap();
    let decoded = perform_borrowed(&export.packet.files[0].data, &export.spec, || false).unwrap();
    assert_eq!((decoded.width, decoded.height), (4, 4));
    assert!(decoded.png.starts_with(b"\x89PNG\r\n\x1a\n"));
}

#[test]
fn saves_general_and_texture_edits_without_repacking_the_manifest() {
    let doc = china();
    let mut edits = PacketEdits::new();
    for index in [1, 2] {
        let original = doc.load_packet(index).unwrap();
        let mut files = original.files.as_ref().clone();
        files[0].data[0] = 42;
        let next =
            editing::repack_packet(&original, original.record.info.name.clone(), 2, files).unwrap();
        assert_eq!(next.header().unwrap().profile, RsgProfile::China);
        editing::record_edit(&mut edits, &original, next);
    }
    let edit = editing::archive_edit(&doc, &edits, &Default::default(), &doc.ptx_infos);
    let saved = rebuild_native(&doc, &edit).unwrap();
    let reopened = open_memory("saved.rsb".into(), saved).unwrap();
    assert_eq!(reopened.rsg_profile, RsgProfile::China);
    assert_eq!(
        doc.read_packet_raw(0).unwrap().1,
        reopened.read_packet_raw(0).unwrap().1
    );
    for index in [1, 2] {
        assert_eq!(reopened.load_packet(index).unwrap().files[0].data[0], 42);
    }
}

#[test]
fn compression_options_follow_the_archive_and_import_converts_foreign_packets() {
    let doc = china();
    for adding in [false, true] {
        assert!(
            !compression_options(doc.rsg_profile, adding)
                .iter()
                .any(|(value, _)| *value == 3)
        );
    }
    let invalid = PacketChange::Change {
        index: 1,
        name: "Textures_768".into(),
        flags: Some(3),
    };
    assert!(pollster::block_on(transaction(doc.clone()).apply(invalid)).is_err());

    let addition = PacketChange::Add {
        name: "Extra".into(),
        flags: 2,
    };
    let next = pollster::block_on(transaction(doc.clone()).apply(addition)).unwrap();
    let extra = &next.edit.edits[&next.focus.unwrap()].document;
    assert_eq!(extra.header().unwrap().profile, RsgProfile::China);

    for (source, target) in [
        (doc.clone(), doc.clone()),
        (edit_fixture::archive(), doc.clone()),
        (doc.clone(), edit_fixture::archive()),
    ] {
        let raw = source.read_packet_raw(1).unwrap().1;
        let change = PacketChange::Replace { index: 1, raw };
        let result = pollster::block_on(transaction(target.clone()).apply(change)).unwrap();
        let replacement = &result.edit.edits[&1].document;
        assert_eq!(replacement.header().unwrap().profile, target.rsg_profile);
        assert_eq!(
            replacement.files[0].data,
            source.load_packet(1).unwrap().files[0].data
        );
    }
}

#[test]
fn checks_only_changed_plain_rton_in_china_packets() {
    use serde_rton::{Rtid, Value};
    let packet = china().load_packet(0).unwrap();
    let name = packet.record.info.name.clone();
    let flags = packet.header().unwrap().flags;
    let mut files = packet.files.as_ref().clone();
    let i = files
        .iter()
        .position(|file| file.path.ends_with(".rton"))
        .unwrap();
    let tree = Value::Object(vec![(
        "ref".into(),
        Value::Rtid(Rtid::Uid {
            generation: 1 << 32,
            slot: 1,
            stamp: 0,
            table_name: None,
        }),
    )]);
    for bytes in [
        serde_rton::to_bytes(&tree).unwrap(),
        serde_rton::to_indexed_bytes(&tree).unwrap(),
    ] {
        files[i].data = bytes;
        assert!(editing::changed_rtons(&packet, &files, RsgProfile::Standard).is_empty());
        let error = editing::repack_packet(&packet, name.clone(), flags, files.clone())
            .err()
            .unwrap();
        assert!(
            error.contains(&files[i].path) && error.contains("4294967296") && error.contains("ref"),
            "{error}"
        );
    }
    files[i].data = b"RTON\x01\0\0\0\x90\x01k\x86\xfd\x03\x01\xfe\xffDONE".to_vec();
    assert!(editing::repack_packet(&packet, name.clone(), flags, files.clone()).is_err());
    let mut legacy = packet.clone();
    legacy.files = Arc::new(files.clone());
    assert!(editing::changed_rtons(&legacy, &files, RsgProfile::China).is_empty());
    assert!(editing::repack_packet(&legacy, name.clone(), flags, files.clone()).is_ok());
    files[i].data = b"opaque payload".to_vec();
    assert!(editing::repack_packet(&packet, name, flags, files).is_ok());
}
