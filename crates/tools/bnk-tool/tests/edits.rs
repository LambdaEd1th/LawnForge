use std::sync::Arc;

use bnk_tool::{
    edit::EditError,
    media::linked_entries,
    model::{BankDocument, ParseMode},
    processing::{decode_owned, read_links},
};
use wwise_bnk::{
    AudioSourceSetting, AudioSourceType, BankChunk, BankHeader, BankVersion, HierarchyBody,
    HierarchyFields, HierarchyKind, HierarchyObject, OwnedEmbeddedMedia, SoundBank,
    SoundHierarchyObject,
    media::{BankLinks, MediaCatalog},
    to_bytes,
};

fn pcm(size: u32) -> Vec<u8> {
    let mut bytes = b"RIFF".to_vec();
    bytes.extend((size - 8).to_le_bytes());
    bytes.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    bytes.extend(16_000u32.to_le_bytes());
    bytes.extend(32_000u32.to_le_bytes());
    bytes.extend(b"\x02\0\x10\0data");
    bytes.extend((size - 44).to_le_bytes());
    bytes.resize(size as usize, 0);
    bytes
}

fn open(bytes: Vec<u8>) -> BankDocument {
    let decoded = decode_owned(&bytes).unwrap();
    assert!(!decoded.permissive);
    assert_eq!(read_links(&bytes).unwrap(), BankLinks::new(&decoded.bank));
    BankDocument::new(
        "test.bnk".into(),
        bytes.into(),
        decoded.bank,
        ParseMode::Strict,
        None,
    )
}

fn fixture() -> BankDocument {
    let mut bank = SoundBank {
        header: BankHeader {
            version: BankVersion::V140,
            id: 1,
            language: 0,
            header_expand: vec![],
        },
        chunks: vec![],
    };
    bank.set_embedded_media(
        [OwnedEmbeddedMedia {
            id: 99,
            data: pcm(60),
        }],
        16,
    )
    .unwrap();
    bank.chunks.push(BankChunk::Hierarchy(vec![HierarchyObject {
        id: 721,
        kind: HierarchyKind::Sound,
        type_code: 2,
        body: HierarchyBody::Sound(SoundHierarchyObject {
            source: AudioSourceSetting {
                plugin: 0x1_0001,
                source_type: AudioSourceType::Embedded,
                resource: 99,
                source: None,
                resource_offset: None,
                resource_size: Some(60),
                flags: 0,
                plugin_reserved: None,
            },
            settings: HierarchyFields::from_opaque_bytes(vec![0; 32]),
        }),
    }]));
    open(to_bytes(&bank).unwrap())
}

fn group(bank: &BankLinks, others: &[&BankLinks]) -> MediaCatalog<usize> {
    let mut catalog = MediaCatalog::default();
    catalog.add_bank(0, bank);
    for (index, links) in others.iter().enumerate() {
        catalog.add_bank(index + 1, links);
    }
    catalog
}

#[test]
fn exclusive_edits_reuse_data_and_shared_snapshots_remain_readable() {
    let mut doc = fixture();
    let loc = doc.links.media[0].location;
    let ptr = doc.bank.media_at(loc).unwrap().data.as_ptr();
    let old_links = doc.links.clone();
    doc.set_header(22, 4).unwrap();
    assert!(Arc::ptr_eq(&old_links, &doc.links));
    assert_eq!(doc.bank.media_at(loc).unwrap().data.as_ptr(), ptr);
    let mut bytes = pcm(60);
    bytes[48] = 55;
    let catalog = group(&doc.links, &[]);
    let review = doc
        .replace_wem(loc, bytes.clone(), &catalog, 0, |_| true)
        .unwrap();
    assert!(!review.other_banks && !review.uncertain);
    assert_eq!(doc.bank.media_at(loc).unwrap().data.as_ptr(), ptr);
    assert_eq!(doc.bank.media_at(loc).unwrap().data, bytes);
    let reader = doc.clone();
    doc.replace_wem(loc, pcm(80), &catalog, 0, |_| false)
        .unwrap();
    assert_eq!(reader.bank.media_at(loc).unwrap().data, bytes);
    assert_eq!(reader.links.sources[0].resource_size, Some(60));
    assert_eq!(doc.links.sources[0].resource_size, Some(80));
    assert_eq!(doc.bank.header.id, 22);
    assert_eq!(doc.bank.header.language, 4);
    assert!(Arc::ptr_eq(&doc.source_bytes, &reader.source_bytes));
}

#[test]
fn invalid_object_and_unapplied_draft_leave_the_document_and_links_intact() {
    let mut doc = fixture();
    let loc = doc.links.media[0].location;
    let old_links = doc.links.clone();
    let catalog = group(&doc.links, &[]);
    let BankChunk::Hierarchy(objects) = &doc.bank.chunks[2] else {
        panic!()
    };
    let mut object = objects[0].clone();
    object.type_code = 255;
    assert!(matches!(
        doc.set_hierarchy_object(2, 0, object.clone()),
        Err(EditError::Format(_))
    ));
    assert!(matches!(
        doc.replace_wem(loc, pcm(80), &catalog, 0, |obj| {
            obj == old_links.sources[0].object
        }),
        Err(EditError::DraftConflict)
    ));
    assert!(Arc::ptr_eq(&old_links, &doc.links));
    assert_eq!(to_bytes(&doc.bank).unwrap(), &*doc.source_bytes);
    object.type_code = 2;
    object.id = 722;
    doc.set_hierarchy_object(2, 0, object).unwrap();
    assert_eq!(doc.links.sources[0].object_id, 722);
    assert_eq!(doc.links, open(to_bytes(&doc.bank).unwrap()).links);
}

#[test]
fn reopening_prefers_the_edited_bank_over_same_id_copies_in_the_group() {
    let mut doc = fixture();
    let loc = doc.links.media[0].location;
    let companion = fixture();
    let others = [&*companion.links, &*companion.links];
    let catalog = group(&doc.links, &others);
    assert_eq!(
        linked_entries(catalog.media(99), doc.links.sources[0]).count(),
        3
    );
    let review = doc
        .replace_wem(loc, pcm(80), &catalog, 0, |_| false)
        .unwrap();
    assert!(review.uncertain);
    let reopened = open(to_bytes(&doc.bank).unwrap());
    assert_eq!(reopened.links, doc.links);
    let catalog = group(&reopened.links, &others);
    let matches: Vec<_> = linked_entries(catalog.media(99), reopened.links.sources[0]).collect();
    assert_eq!(matches, [(0, reopened.links.media[0])]);
    assert_eq!(companion.links.sources[0].resource_size, Some(60));
}

#[test]
fn unique_external_references_guard_codec_and_prefetch_without_editing_another_bank() {
    let mut doc = fixture();
    let loc = doc.links.media[0].location;
    let mut remote = BankLinks {
        media: vec![],
        sources: doc.links.sources.clone(),
    };
    remote.sources[0].plugin = 0x4_0001;
    let catalog = group(&doc.links, &[&remote]);
    assert!(matches!(
        doc.replace_wem(loc, pcm(80), &catalog, 0, |_| false),
        Err(EditError::CodecMismatch)
    ));
    remote.sources[0].source_type = AudioSourceType::Prefetched;
    let catalog = group(&doc.links, &[&remote]);
    assert!(matches!(
        doc.replace_wem(loc, pcm(80), &catalog, 0, |_| false),
        Err(EditError::Prefetch)
    ));
    assert_eq!(to_bytes(&doc.bank).unwrap(), &*doc.source_bytes);
    remote.sources[0].source_type = AudioSourceType::Embedded;
    remote.sources[0].plugin = 0x1_0001;
    let catalog = group(&doc.links, &[&remote]);
    let review = doc
        .replace_wem(loc, pcm(80), &catalog, 0, |_| false)
        .unwrap();
    assert!(review.other_banks);
    assert!(!review.uncertain);
    assert_eq!(remote.sources[0].resource_size, Some(60));
    assert_eq!(doc.links.sources[0].resource_size, Some(80));
}
