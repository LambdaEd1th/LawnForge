use super::*;
use std::future::{Ready, ready};
use std::task::{Context, Poll, Waker};
use wwise_bnk::{BankHeader, BankVersion, HierarchyKind, HierarchyObjectLocation, MediaIndexEntry};

fn pcm() -> Vec<u8> {
    let mut bytes = b"RIFF\x34\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0".to_vec();
    bytes.extend(16_000u32.to_le_bytes());
    bytes.extend(32_000u32.to_le_bytes());
    bytes.extend(b"\x02\0\x10\0data\x10\0\0\0");
    bytes.resize(60, 0);
    bytes
}

fn resolve(sources: &[Option<&[u8]>], prefix: Option<&[u8]>) -> Result<usize, MatchError> {
    let keys = (0..sources.len()).collect::<Vec<_>>();
    let read = |index: usize| -> Ready<_> { ready(sources[index].ok_or_else(String::new)) };
    let mut job = std::pin::pin!(resolve_external(&keys, prefix, read));
    let Poll::Ready(result) = job.as_mut().poll(&mut Context::from_waker(Waker::noop())) else {
        panic!("all fixture reads complete immediately")
    };
    result.map(|(index, _, _)| index)
}

#[test]
fn prefix_requires_a_unique_complete_byte_match() {
    let bytes = pcm();
    let prefix = &bytes[..50];
    let mut mismatch = bytes.clone();
    mismatch[47] = 12;
    assert_eq!(resolve(&[], Some(prefix)), Err(MatchError::Missing));
    assert_eq!(
        resolve(&[Some(&mismatch), Some(prefix)], Some(prefix)),
        Err(MatchError::Mismatch)
    );
    assert_eq!(
        resolve(&[Some(&mismatch), Some(&bytes)], Some(prefix)),
        Ok(1)
    );
    assert_eq!(
        resolve(&[Some(&bytes), Some(&bytes)], Some(prefix)),
        Err(MatchError::Ambiguous)
    );
    assert_eq!(
        resolve(&[None, Some(&bytes)], Some(prefix)),
        Err(MatchError::Unreadable)
    );
    assert_eq!(resolve(&[Some(&bytes)], None), Ok(0));
    assert_eq!(resolve(&[Some(prefix)], None), Err(MatchError::Mismatch));
    assert_eq!(
        resolve(&[Some(&bytes), Some(&mismatch)], None),
        Err(MatchError::Ambiguous)
    );
}

fn reference(media_id: u32, source_type: AudioSourceType) -> SourceReference {
    SourceReference {
        object: HierarchyObjectLocation {
            chunk_index: 2,
            object_index: 0,
        },
        object_id: 31,
        kind: HierarchyKind::Sound,
        source_index: 0,
        media_id,
        plugin: 0x1_0001,
        source_type,
        resource_offset: None,
        resource_size: None,
    }
}

#[test]
fn legacy_offsets_distinguish_equal_sized_copies_without_losing_detached_links() {
    let mut source = reference(20, AudioSourceType::Embedded);
    source.resource_size = Some(60);
    source.resource_offset = Some(64);
    let candidates = [0, 64, 128].map(|offset| {
        (
            offset,
            MediaEntry {
                location: EmbeddedMediaLocation {
                    index_chunk: 0,
                    entry_index: 0,
                    data_chunk: 1,
                },
                entry: MediaIndexEntry {
                    id: 20,
                    size: if offset == 128 { 48 } else { 60 },
                    offset,
                },
            },
        )
    });
    assert_eq!(
        linked_entries(&candidates, source).collect::<Vec<_>>(),
        [candidates[1]]
    );
    source.resource_offset = Some(144);
    assert_eq!(
        linked_entries(&candidates, source).collect::<Vec<_>>(),
        candidates[..2]
    );
    assert_eq!(linked_entries(&candidates[2..], source).count(), 1);
}

#[test]
fn distinct_sources_do_not_conflate_full_media_prefetch_and_streams() {
    let src = reference(10, AudioSourceType::Streamed);
    let mut bank = SoundBank {
        header: BankHeader {
            version: BankVersion::V140,
            id: 1,
            language: 0,
            header_expand: vec![],
        },
        chunks: vec![],
    };
    let wav = pcm();
    let mut data = Vec::new();
    let mut entries = Vec::new();
    for (id, raw) in [
        (10, &wav[..50]),
        (10, &wav[..]),
        (20, b"MIDI"),
        (21, b"ADM3"),
        (22, b""),
    ] {
        entries.push(MediaIndexEntry {
            id,
            offset: data.len() as u32,
            size: raw.len() as u32,
        });
        data.extend(raw);
    }
    bank.chunks = vec![BankChunk::MediaIndex(entries), BankChunk::MediaData(data)];
    let mut links = BankLinks::new(&bank);
    let mut pre = reference(10, AudioSourceType::Prefetched);
    pre.resource_size = Some(50);
    links.sources = vec![pre, src, src];
    let rows = summarize(&bank, &links, |_| "media".into());
    assert_eq!(rows.len(), 6);
    assert!(rows.is_sorted_by_key(|r| r.key));
    assert_eq!(rows[0].embedded(&bank), Some(&wav[..50]));
    assert!(rows[0].prefetch);
    assert!(rows[1].replaceable());
    assert_eq!((rows[2].extension, rows[3].extension), ("wmid", "adm3"));
    assert!(!rows[4].readable());
    assert!(rows[5].streamed());
    assert_eq!(rows.iter().filter(|r| r.replaceable()).count(), 1);
    assert!(stream_codec_matches(&links, 10, WemCodec::Pcm));
    assert!(!stream_codec_matches(&links, 10, WemCodec::Aac));
    let candidates = [(0, links.media[0]), (1, links.media[1])];
    assert_eq!(
        linked_entries(&candidates, pre).collect::<Vec<_>>(),
        [candidates[0]]
    );
    assert_eq!(linked_entries(&candidates, src).count(), 0);
    assert_eq!(linked_entries(&candidates[1..], pre).count(), 1);
}
