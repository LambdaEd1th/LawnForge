use super::*;
use crate::{ByteDocument, RtonValue as Value};
use serde_rton::{BinaryBlob, to_indexed_bytes};

#[test]
fn inspector_and_codec_recognize_the_same_tags() {
    for byte in u8::MIN..=u8::MAX {
        assert_eq!(
            rton_tag_info(byte).is_some(),
            serde_rton::RtonTag::try_from(byte).is_ok(),
            "tag {byte:#04x}"
        );
    }
    for tag in [0x29, 0x49] {
        let mut frame = *b"RTON\x01\0\0\0\x90\x01k\x00\x02\x90\x01z\x01\xffDONE";
        frame[11] = tag;
        assert!(inspect_rton_payload(&frame, 11, tag, rton_tag_info(tag)).is_none());
        assert!(framed_rton_end(&frame).is_none());
        assert!(locate_rton_value_offset(&frame, "$.z#1").is_none());
        assert!(serde_rton::from_bytes::<Value>(&frame).is_err());
    }
}

#[test]
fn invalid_roots_and_keys_cannot_be_indexed_as_valid_objects() {
    for bytes in [
        &b"RTON\x01\0\0\0\x85\x90\x01k\x01\xffDONE"[..],
        b"RTON\x01\0\0\0\xb8\xb0\x02\0\0\0k\0\xbc\x01\xffDONE",
        b"RTON\x01\0\x01\0\x90\x01k\x01\xffDONE",
        b"RTON\x01\0\0\0\x84\x01\xffDONE",
        b"RTON\x01\0\0\0\x01\x01\xffDONE",
        b"RTON\x01\0\x01\0\xb8\x02\xbc\x01\xffDONE",
        b"RTON\x01\0\x01\0\xb8\xba\0\xbc\x01\xffDONE",
    ] {
        let data = bytes.to_vec();
        assert!(serde_rton::from_bytes::<Value>(&data).is_err());
        assert!(framed_rton_end(&data).is_none());
        assert!(locate_rton_value_offset(&data, "$.k#0").is_none());
        let wire = crate::WorkerDocumentSource::RtonBytes(data);
        assert!(crate::perform_worker_parse(crate::WorkerParseRequest { source: wire }).is_err());
    }
    let nested = *b"RTON\x01\0\0\0\x90\x01k\x85\x84\x01\xff\x90\x01z\x01\xffDONE";
    assert!(framed_rton_end(&nested).is_none());
    assert!(locate_rton_value_offset(&nested, "$.k#0.x#0").is_none());
    assert!(locate_rton_value_offset(&nested, "$.z#1").is_none());
    assert!(
        RtonStringTableIndex::build(&nested)
            .inspect_at(&nested, 15)
            .error
            .unwrap()
            .contains("byte 12")
    );
    let raw = *b"\x85\x90\x01k\x01\xff";
    assert!(locate_rton_value_offset(&raw, "$.k#0").is_none());
    let preview = RtonStringTableIndex::build(&raw).inspect_at(&raw, 1);
    assert_eq!(preview.info.unwrap().text.as_deref(), Some("k"));
}

#[test]
fn handles_client_array_ends_and_spare_capacity_before_a_sibling() {
    // Synthetic PvZ2 iOS 13.6.3 outputs. The value of k starts at byte 20.
    for (payload, count) in [
        ("b9fd000000001f000000fe", 0),
        ("b9fd0200000026000000280000002b000000bc01bc00fe", 2),
        ("b9fd01000000220000002e000000b9fd000000002d000000fefe", 1),
        ("b9fd030000002a0000002d0000000000000000000000bc01fe", 1),
        ("b9fd02000000260000002900000000000000bc00fe", 1),
        ("b9fd02000000270000000000000000000000fe", 0),
    ] {
        let mut frame = b"RTON\x01\0\x01\0\xb8\xb4\x02\0\0\0k\0".to_vec();
        let data = hex::decode(payload).unwrap();
        frame.extend_from_slice(&(20 + data.len() as u32).to_le_bytes());
        frame.extend(data);
        frame.extend_from_slice(b"\xb4\x02\0\0\0z\0");
        let expected = frame.len() + 4;
        frame.extend_from_slice(&(expected as u32 + 2).to_le_bytes());
        frame.extend_from_slice(b"\xbc\x01\xffDONE");
        assert!(serde_rton::from_bytes::<Value>(&frame).is_ok());
        assert_eq!(framed_rton_end(&frame), Some(frame.len()));
        assert_eq!(locate_rton_value_offset(&frame, "$.z#1"), Some(expected));
        assert_eq!(
            locate_rton_value_offset(&frame, &format!("$.k#0[{count}]")),
            None
        );
        let index = RtonStringTableIndex::build(&frame);
        let tail = index.inspect_at(&frame, expected - 11);
        assert_eq!(tail.error, None);
        assert_eq!(tail.info.unwrap().text.as_deref(), Some("z"));
    }
}

#[test]
fn missing_indexed_array_terminators_stop_the_structural_walk() {
    for body in [
        "b9fd000000001e000000",
        "b9fd010000002200000024000000bc01",
        "b9fd01000000220000002d000000b9fd000000002c000000fe",
    ] {
        let mut frame = b"RTON\x01\0\x01\0\xb8\xb4\x02\0\0\0k\0".to_vec();
        let data = hex::decode(body).unwrap();
        frame.extend_from_slice(&(20 + data.len() as u32).to_le_bytes());
        frame.extend(data);
        let next = frame.len();
        frame.extend_from_slice(b"\xb0\x02\0\0\0z\0\xbc\x01\xffDONE");
        assert!(serde_rton::from_bytes::<Value>(&frame).is_err());
        assert!(framed_rton_end(&frame).is_none());
        assert!(locate_rton_value_offset(&frame, "$.z#1").is_none());
        assert!(
            RtonStringTableIndex::build(&frame)
                .inspect_at(&frame, next)
                .error
                .is_some()
        );
    }
}

#[test]
fn asterisk_keys_support_worker_parsing_and_hex_navigation_without_a_table_slot() {
    let source = b"RTON\x01\0\0\0\x02\x01\x90\x01k\x85\x02\x91\0\xff\xffDONE".to_vec();
    assert_eq!(framed_rton_end(&source), Some(source.len()));
    assert_eq!(locate_rton_value_offset(&source, "$.*#0"), Some(9));
    assert_eq!(locate_rton_value_offset(&source, "$.k#1.*#0"), Some(15));
    let table = RtonStringTableIndex::build(&source);
    let reference = table.inspect_at(&source, 15);
    assert_eq!(reference.counts, Some((1, 0)));
    assert_eq!(reference.info.unwrap().resolved_text.as_deref(), Some("k"));

    let indexed = serde_rton::transcode_to_indexed(&source).unwrap();
    let position = locate_rton_value_offset(&indexed, "$.k#1.*#0").unwrap();
    assert_eq!(indexed[position], 0xb1);
    for bytes in [source, indexed] {
        let parsed = crate::perform_worker_parse(crate::WorkerParseRequest {
            source: crate::WorkerDocumentSource::RtonBytes(bytes),
        })
        .unwrap();
        let key = parsed
            .tree_rows
            .rows
            .iter()
            .find(|row| row.path == "$.*#0")
            .unwrap();
        assert_eq!(key.label, "*");
        assert_eq!(key.preview, "true");
    }
}

#[test]
fn string_locations_distinguish_table_indices_from_frame_data_offsets() {
    for (data, value_at, path) in [
        (&b"RTON\x01\0\0\0\x90\x01a\x91\0\xffDONE"[..], 11, "$.a#0"),
        (
            b"RTON\x01\0\0\0\x92\x01\x02\xc3\xa9\x93\0\xffDONE",
            13,
            "$.é#0",
        ),
    ] {
        let standard = data.to_vec();
        let indexed = serde_rton::transcode_to_indexed(data).unwrap();
        let indexed_value_at = locate_rton_value_offset(&indexed, path).unwrap();
        for (bytes, key, value, location) in [
            (&standard, 8, value_at, RtonStringLocation::TableIndex(0)),
            (
                &indexed,
                9,
                indexed_value_at,
                RtonStringLocation::DataOffset(14),
            ),
        ] {
            let tables = RtonStringTableIndex::build(bytes);
            let definition = tables.inspect_at(bytes, key).info.unwrap();
            let reference = tables.inspect_at(bytes, value).info.unwrap();
            assert_eq!(definition.location, Some(location));
            assert_eq!(reference.location, Some(location));
            assert_eq!(reference.resolved_text, definition.text);
        }
    }
}

#[test]
fn resolves_indexed_definition_and_reference_offsets_through_blobs_and_arrays() {
    let array = Value::Array(vec![
        Value::String("é".into()),
        Value::String("🌱雪".into()),
        Value::Binary(BinaryBlob(vec![0xfe, 0xff])),
        Value::Binary(BinaryBlob(vec![0xfe, 0xff])),
        Value::String("é".into()),
        Value::String("🌱雪".into()),
    ]);
    let tree = Value::Object(vec![
        ("植物".into(), array),
        ("植物".into(), Value::Bool(true)),
    ]);
    let frame = to_indexed_bytes(&tree).unwrap();
    let data = ByteDocument::from_arc(frame.into());
    let index = RtonStringTableIndex::build(&data);
    for (i, text, encoding) in [(4, "é", "Latin-1"), (5, "🌱雪", "UTF-32LE")] {
        let pos = locate_rton_value_offset(&data, &format!("$.植物#0[{i}]")).unwrap();
        let info = index.inspect_at(&data, pos);
        assert_eq!(info.error, None);
        let field = info.info.unwrap();
        assert_eq!(field.encoding, encoding);
        assert_eq!(field.resolved_text.as_deref(), Some(text));
    }
    let next = locate_rton_value_offset(&data, "$.植物#1").unwrap();
    assert_eq!(
        index
            .inspect_at(&data, next - 9)
            .info
            .unwrap()
            .resolved_text
            .as_deref(),
        Some("植物")
    );
    for i in [2, 3] {
        let pos = locate_rton_value_offset(&data, &format!("$.植物#0[{i}]")).unwrap();
        let meta = inspect_rton_payload(&data, pos, 0xbb, rton_tag_info(0xbb)).unwrap();
        assert_eq!(meta.value, "2");
    }
}

#[test]
fn capacity_is_a_fixed_word_and_standard_wide_strings_count_wire_units() {
    let bytes = [0xb9, 0xfd, 0x80, 0x01, 0, 0];
    for at in 0..=1 {
        let meta = inspect_rton_payload(&bytes, at, bytes[at], rton_tag_info(bytes[at])).unwrap();
        assert_eq!(meta.value, "384");
        assert_eq!(meta.bytes.as_deref(), Some("FD 80 01 00 00"));
    }
    let data = *b"RTON\x01\0\0\0\x90\x01x\x92\x01\0\xe9\x9b\xaa\x90\x01z\x93\0\xffDONE";
    assert_eq!(locate_rton_value_offset(&data, "$.z#1"), Some(20));
    let local = inspect_rton_payload(&data, 11, 0x92, rton_tag_info(0x92)).unwrap();
    assert_eq!(local.value, "雪");
    assert_eq!(
        RtonStringTableIndex::build(&data)
            .inspect_at(&data, 20)
            .info
            .unwrap()
            .resolved_text
            .as_deref(),
        Some("雪")
    );
}

#[test]
fn indexed_definitions_do_not_advance_standard_string_indexes() {
    let data = *b"RTON\x01\0\0\0\x90\x01x\xb0\x02\0\0\0Q\0\x81\x01z\x91\0\xffDONE";
    let Value::Object(entries) = serde_rton::from_bytes(&data).unwrap() else {
        panic!()
    };
    assert_eq!(entries[1].1, Value::String("x".into()));
    let pos = locate_rton_value_offset(&data, "$.z#1").unwrap();
    let inspection = RtonStringTableIndex::build(&data).inspect_at(&data, pos);
    assert_eq!(inspection.counts, Some((1, 0)));
    assert_eq!(inspection.info.unwrap().resolved_text.as_deref(), Some("x"));
}

#[test]
fn paired_surrogates_use_two_wire_units_and_one_preview_character() {
    let bytes =
        b"RTON\x01\0\0\0\x90\x01k\x92\x02\x06\xed\xa0\xbd\xed\xb8\x80\x90\x01z\x93\0\xffDONE"
            .to_vec();
    let index = RtonStringTableIndex::build(&bytes);
    assert_eq!(
        index.inspect_at(&bytes, 11).info.unwrap().text.as_deref(),
        Some("😀")
    );
    assert_eq!(locate_rton_value_offset(&bytes, "$.z#1"), Some(23));
    assert_eq!(
        index
            .inspect_at(&bytes, 23)
            .info
            .unwrap()
            .resolved_text
            .as_deref(),
        Some("😀")
    );
    assert_eq!(framed_rton_end(&bytes), Some(bytes.len()));
}

#[test]
fn indexed_previews_preserve_embedded_zeroes_and_trim_only_the_terminator() {
    let tree = Value::Object(vec![("k".into(), Value::String("中\0Z\0".into()))]);
    let bytes = to_indexed_bytes(&tree).unwrap();
    let index = RtonStringTableIndex::build(&bytes);
    let at = locate_rton_value_offset(&bytes, "$.k#0").unwrap();
    assert_eq!(
        index.inspect_at(&bytes, at).info.unwrap().text.as_deref(),
        Some("中\0Z\0")
    );
}

#[test]
fn inspector_distinguishes_file_references_and_integer_encodings() {
    for tag in [0x83, 0xba] {
        for (subtag, expected) in [
            (0, "Null"),
            (1, "UidWithoutTableName"),
            (2, "UidWithTableName"),
            (3, "Alias"),
            (4, "Unknown"),
        ] {
            let meta = inspect_rton_payload(&[tag, subtag], 0, tag, rton_tag_info(tag)).unwrap();
            assert_eq!(meta.value, format!("{expected} (0x{subtag:02X})"));
        }
    }

    for (tag, name, bytes, expected) in [
        (
            0x24,
            "I32RawVarInt",
            b"\xff\xff\xff\xff\x0f".as_slice(),
            "-1",
        ),
        (0x25, "I32ZigZagVarInt", b"\x01", "-1"),
        (0x28, "U32VarInt", b"\xff\xff\xff\xff\x0f", "4294967295"),
        (
            0x44,
            "I64RawVarInt",
            b"\xff\xff\xff\xff\xff\xff\xff\xff\xff\x01",
            "-1",
        ),
        (0x45, "I64ZigZagVarInt", b"\x01", "-1"),
        (
            0x48,
            "U64VarInt",
            b"\xff\xff\xff\xff\xff\xff\xff\xff\xff\x01",
            "18446744073709551615",
        ),
    ] {
        let field = [&[tag], bytes].concat();
        let info = rton_tag_info(tag).unwrap();
        assert_eq!(info.name, name);
        assert_eq!(
            inspect_rton_payload(&field, 0, tag, Some(info))
                .unwrap()
                .value,
            expected
        );
    }
    assert_eq!(rton_tag_info(0x02).unwrap().name, "StringAsterisk");
    assert_eq!(rton_tag_info(0x0b).unwrap().name, "UInt8Zero");
    assert_eq!(rton_tag_info(0x84).unwrap().name, "RtidNull");
    for byte in 0xb4..=0xb7 {
        assert!(
            rton_tag_info(byte)
                .unwrap()
                .name
                .ends_with("WithValueEndOffset")
        );
    }
}

#[test]
fn standard_narrow_strings_are_latin1_in_all_three_modes() {
    let bytes = *b"RTON\x01\0\0\0\x90\x01\xe9\x91\0\x81\x01\xf1\x01\xffDONE";
    let tables = RtonStringTableIndex::build(&bytes);
    for (at, mode, name, text) in [
        (8, RtonStringMode::Definition, "StringLatin1Definition", "é"),
        (11, RtonStringMode::Reference, "StringLatin1Reference", "é"),
        (13, RtonStringMode::Direct, "StringLatin1Direct", "ñ"),
    ] {
        assert_eq!(rton_tag_info(bytes[at]).unwrap().name, name);
        let info = tables.inspect_at(&bytes, at).info.unwrap();
        assert_eq!(info.mode, mode);
        assert_eq!(info.encoding, "Latin-1");
        let stored = mode != RtonStringMode::Direct;
        assert_eq!(info.table, stored.then_some("Latin-1"));
        assert_eq!(
            info.location,
            stored.then_some(RtonStringLocation::TableIndex(0))
        );
        assert_eq!(info.text.or(info.resolved_text).as_deref(), Some(text));
    }
}
