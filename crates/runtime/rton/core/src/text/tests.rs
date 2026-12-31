use crate::*;
use serde_rton::{Rtid, Value};

fn with_original(text: &str, original: &Value) -> Value {
    parse_text_with_original(text, TextFormat::Json, Some(original))
        .unwrap()
        .value
}

#[test]
fn all_text_surfaces_and_inspector_use_the_same_client_ids() {
    let uid = Value::Rtid(Rtid::Uid {
        generation: 12,
        slot: 34,
        stamp: 0xabcd,
        table_name: None,
    });
    let expected = "RTID(12.34.0000abcd@.)";
    assert_eq!(value_preview(&uid), expected);
    assert_eq!(scalar_edit_text(&uid).as_deref(), Some(expected));
    assert_eq!(
        parse_scalar_edit(&Value::Rtid(Rtid::Null), expected).unwrap(),
        uid
    );
    assert_eq!(
        parse_scalar_edit(&uid, "RTID(:34.12@4)").unwrap(),
        Value::Rtid(Rtid::Alias {
            alias: ":34.12".into(),
            table: "4".into()
        })
    );
    let tree = Value::Object(vec![
        ("resource".into(), uid),
        (
            "named".into(),
            Value::Rtid(Rtid::Alias {
                alias: "a.b.c".into(),
                table: "Box".into(),
            }),
        ),
        ("num".into(), Value::Int32(1)),
        ("exact".into(), Value::Float(1.5)),
        ("double".into(), Value::Double(0.1)),
        (
            "data".into(),
            Value::Binary(serde_rton::BinaryBlob(vec![0xff])),
        ),
    ]);
    for format in [TextFormat::Json, TextFormat::Yaml, TextFormat::Toml] {
        let text = value_to_text(&tree, format).unwrap();
        assert!(text.contains(expected), "{text}");
        assert_eq!(
            value_to_text_limited(&tree, format, text.len())
                .unwrap()
                .text,
            text
        );
        let direct: Value = match format {
            TextFormat::Json => serde_json::from_str(&text).unwrap(),
            TextFormat::Yaml => yaml_serde::from_str(&text).unwrap(),
            TextFormat::Toml => toml::from_str(&text).unwrap(),
        };
        let edited = parse_text(&text, format).unwrap().value;
        assert_eq!(edited, direct, "{format:?}");
        let Value::Object(parsed) = edited else {
            panic!()
        };
        let Value::Object(fields) = &tree else {
            unreachable!()
        };
        // The TOML parser sorts keys. Check the exact type of each field.
        assert_eq!(parsed.len(), fields.len());
        for pair in fields {
            assert!(parsed.contains(pair), "{format:?}: {pair:?}");
        }
    }
}

#[test]
fn all_text_formats_export_the_same_integer_tags() {
    let tree = Value::Object(vec![(
        "values".into(),
        Value::Array(vec![
            Value::Int64(-2_147_483_649),
            Value::Int32(i32::MAX),
            Value::UInt32(2_147_483_648),
            Value::UInt32(u32::MAX),
            Value::UInt64(4_294_967_296),
            Value::UInt64(i64::MAX as u64),
            Value::UInt64(u64::MAX),
        ]),
    )]);
    for format in [TextFormat::Json, TextFormat::Yaml, TextFormat::Toml] {
        let text = value_to_text(&tree, format).unwrap();
        for encoding in [BinaryEncoding::Standard, BinaryEncoding::Indexed] {
            let options = EncodeOptions {
                encoding,
                encrypted: false,
            };
            let bytes = encode_batch_export_bytes(
                text.as_bytes().to_vec(),
                Some(format),
                BatchExportMode::Rton,
                options,
            )
            .unwrap();
            let expected = encode_rton_bytes(&tree, options).unwrap();
            assert_eq!(bytes, expected, "{format:?} to {encoding:?}");
        }
    }
}

#[test]
fn toml_edits_reselect_only_changed_integer_types() {
    let original = Value::Object(vec![
        ("a".into(), Value::Int64(2_147_483_648)),
        ("b".into(), Value::Int64(1)),
    ]);
    let edited = parse_text_with_original(
        "a = 2147483648\nb = 2147483648\nc = 4294967296",
        TextFormat::Toml,
        Some(&original),
    )
    .unwrap();
    assert_eq!(
        edited.value,
        Value::Object(vec![
            ("a".into(), Value::Int64(2_147_483_648)),
            ("b".into(), Value::UInt32(2_147_483_648)),
            ("c".into(), Value::UInt64(4_294_967_296)),
        ])
    );
}

#[test]
fn edits_retain_unmodified_widths_duplicate_keys_and_identifier_subtypes() {
    let mut original = Value::Object(vec![
        ("k".into(), Value::UInt8(7)),
        ("k".into(), Value::Int64(1)),
        ("half".into(), Value::Double(1.5)),
        ("short".into(), Value::Float(0.1)),
        (
            "alias".into(),
            Value::Rtid(Rtid::Alias {
                alias: "1.2.3".into(),
                table: "Book".into(),
            }),
        ),
        ("literal".into(), Value::String("RTID(Leaf@Book)".into())),
        ("edit".into(), Value::Int16(4)),
    ]);
    let json = value_to_text(&original, TextFormat::Json).unwrap();
    let text = json.replace("\"edit\": 4", "\"edit\": 40000");
    let source = WorkerDocumentSource::EditedText {
        text,
        format: TextFormat::Json,
        original: serde_rton::to_bytes(&original).unwrap(),
    };
    let Value::Object(items) = &mut original else {
        unreachable!()
    };
    items.last_mut().unwrap().1 = Value::Int32(40000);
    for encoding in [BinaryEncoding::Standard, BinaryEncoding::Indexed] {
        let result = perform_worker_mode_switch(WorkerModeSwitchRequest {
            source: source.clone(),
            target_mode: WorkerEditorMode::RtonHex,
            encode_options: EncodeOptions {
                encoding,
                encrypted: false,
            },
        })
        .unwrap();
        let WorkerSurface::RtonBytes(data) = result.surface else {
            panic!()
        };
        assert_eq!(decode_rton_bytes(&data).unwrap().value, original);
    }
}

#[test]
fn a_nearby_decimal_edit_is_not_rounded_back_to_the_original_float() {
    let old = Value::Float(0.1);
    assert_eq!(with_original("0.1", &old), old);
    assert_eq!(
        with_original("0.100000002", &old),
        Value::Double(0.100000002)
    );
    assert!(
        matches!(with_original("0.0", &Value::Float(-0.0)), Value::Float(n) if n.is_sign_positive())
    );
    assert!(matches!(with_original("-0.0", &Value::Double(0.0)),
        Value::Float(n) if n.is_sign_negative()));
}

#[test]
fn reordered_objects_follow_unique_aliases_and_ambiguous_keys_keep_import_types() {
    let row = |alias: &str, number: Value| {
        Value::Object(vec![
            (
                "aliases".into(),
                Value::Array(vec![Value::String(alias.into())]),
            ),
            ("n".into(), number),
        ])
    };
    let old = Value::Array(vec![row("a", Value::Int8(2)), row("b", Value::UInt64(2))]);
    let now = with_original(r#"[{"aliases":["b"],"n":2},{"aliases":["a"],"n":2}]"#, &old);
    assert_eq!(
        now,
        Value::Array(vec![row("b", Value::UInt64(2)), row("a", Value::Int8(2))])
    );
    let old = Value::Object(vec![("x".into(), Value::Int8(2))]);
    let now = with_original(r#"{"x":2,"x":2}"#, &old);
    assert_eq!(now, Value::Object(vec![("x".into(), Value::Int32(2)); 2]));
}

#[test]
fn scalar_runs_survive_insertions_without_assigning_types_to_new_items() {
    let old = Value::Array(vec![Value::UInt16(1), Value::Float(0.1)]);
    assert_eq!(
        with_original("[1,4,0.1]", &old),
        Value::Array(vec![Value::UInt16(1), Value::Int32(4), Value::Float(0.1)])
    );
    let repeated = Value::Array(vec![Value::UInt16(1), Value::Int64(1)]);
    assert_eq!(
        with_original("[1]", &repeated),
        Value::Array(vec![Value::Int32(1)])
    );
}

#[test]
fn non_object_text_remains_editable_without_exporting_an_unreadable_frame() {
    for text in ["[]", "null", "true", "42"] {
        let doc = parse_text(text, TextFormat::Json).unwrap();
        let expected = if text == "null" { r#""RTID(0)""# } else { text };
        assert_eq!(
            value_to_text(&doc.value, TextFormat::Json).unwrap(),
            expected
        );
        for encoding in [BinaryEncoding::Standard, BinaryEncoding::Indexed] {
            assert!(
                encode_rton_bytes(
                    &doc.value,
                    EncodeOptions {
                        encoding,
                        encrypted: false
                    }
                )
                .is_err()
            );
        }
    }
}

#[test]
fn changing_a_flag_preserves_binary_descriptions_and_literal_reference_text() {
    let original = b"RTON\x01\0\0\0\x90\x07RTID(0)\x91\0\x90\x03bin\x87\x07\x04ABCD\x02\x01\x02\x90\x02ok\0\xffDONE".to_vec();
    let tree = decode_rton_bytes(&original).unwrap();
    assert_eq!(tree.stats.binaries, 1);
    assert_eq!(tree.stats.rtids, 0);
    let Value::Object(items) = &tree.value else {
        panic!()
    };
    let block = &items[1].1;
    let label = r#"$BINARY("0102", 2, 7, "41424344")"#;
    assert_eq!(scalar_edit_text(block).unwrap(), label);
    assert_eq!(value_preview(block), label);
    assert_eq!(parse_scalar_edit(block, label).unwrap(), *block);
    assert!(parse_scalar_edit(block, &label.replace("0102", "01")).is_err());
    let next = parse_scalar_edit(block, &label.replace("0102", "CAFE")).unwrap();
    assert_eq!(
        scalar_edit_text(&next).unwrap(),
        label.replace("0102", "CAFE")
    );

    let mut expected = original.clone();
    let index = expected.len() - 6;
    expected[index] = 1;
    let result = perform_worker_mode_switch(WorkerModeSwitchRequest {
        source: WorkerDocumentSource::EditedText {
            text: value_to_text(&tree.value, TextFormat::Json)
                .unwrap()
                .replace("false", "true"),
            format: TextFormat::Json,
            original,
        },
        target_mode: WorkerEditorMode::RtonHex,
        encode_options: EncodeOptions::default(),
    })
    .unwrap();
    assert_eq!(result.surface, WorkerSurface::RtonBytes(expected));
}

#[test]
fn independent_block_data_survives_all_text_formats_and_batch_export() {
    let bytes = b"RTON\x01\0\0\0\x90\x01k\x86\xfd\x02\x87\0\x03img\x02\x01\x02\x87\0\x03img\x02\x03\x04\xfe\xffDONE";
    let doc = decode_rton_bytes(bytes).unwrap();
    assert_eq!(doc.stats.binaries, 2);
    for format in [TextFormat::Json, TextFormat::Yaml, TextFormat::Toml] {
        let text = value_to_text(&doc.value, format).unwrap();
        assert_eq!(parse_text(&text, format).unwrap().value, doc.value);
        let output = encode_batch_export_bytes(
            text.into_bytes(),
            Some(format),
            BatchExportMode::Rton,
            EncodeOptions::default(),
        )
        .unwrap();
        assert_eq!(output, bytes);
    }
    let indexed = encode_batch_export_bytes(
        bytes.to_vec(),
        None,
        BatchExportMode::Rton,
        EncodeOptions {
            encrypted: false,
            encoding: BinaryEncoding::Indexed,
        },
    )
    .unwrap();
    assert_eq!(decode_rton_bytes(&indexed).unwrap().value, doc.value);
}

#[test]
fn worker_reports_china_issues_without_rejecting_generic_documents() {
    use RtonCompatibilityIssue as Issue;
    let parse = |text: &str| {
        perform_worker_parse(WorkerParseRequest {
            source: WorkerDocumentSource::Text {
                text: text.into(),
                format: TextFormat::Json,
            },
        })
        .unwrap()
        .compatibility
    };
    assert_eq!(parse(r#"{"key":"RTID(1.4294967295.00000000@.)"}"#), None);
    assert_eq!(
        parse(r#"{"short":"RTID(:1.2@4)","id":"RTID(4294967296.1.00000000@.)"}"#),
        Some(Issue::UidGenerationOutOfRange {
            path: "$[\"id\"]".into(),
            value: 4294967296,
        })
    );
    assert_eq!(
        parse(r#"{"a":[true, "RTID(1.4294967296.00000000@.)"]}"#),
        Some(Issue::UidSlotOutOfRange {
            path: "$[\"a\"][1]".into(),
            value: 4294967296
        })
    );
    assert!(matches!(
        parse(r#"{"k":"RTID(1Hero@Book)"}"#),
        Some(Issue::AmbiguousRtid { .. })
    ));
    assert!(matches!(
        parse(r#"{"k":"RTID(:1.2)"}"#),
        Some(Issue::RuntimeHandleSyntax)
    ));
    assert!(matches!(
        parse(r#"{"k":"中\u0000Z"}"#),
        Some(Issue::EmbeddedNul { .. })
    ));
    let bytes = b"RTON\x01\0\0\0\x90\x01k\x86\xfd\x03\x01\xfe\xffDONE".to_vec();
    let response = perform_worker_mode_switch(WorkerModeSwitchRequest {
        source: WorkerDocumentSource::RtonBytes(bytes.clone()),
        target_mode: WorkerEditorMode::RtonHex,
        encode_options: EncodeOptions {
            encoding: BinaryEncoding::Indexed,
            encrypted: false,
        },
    })
    .unwrap();
    assert_eq!(
        response.compatibility,
        Some(Issue::ArrayCountMismatch {
            offset: 15,
            declared: 3,
            actual: 1
        })
    );
    assert_eq!(
        response.surface,
        WorkerSurface::RtonBytes(serde_rton::transcode_to_indexed(&bytes).unwrap())
    );
}

#[test]
fn worker_uses_separate_narrow_and_wide_tables_after_edits() {
    let original = b"RTON\x01\0\0\0\x90\x01A\x92\x01\x01A\x93\0\x91\0\x90\x02ok\0\xffDONE";
    let text = value_to_text(
        &decode_rton_bytes(original).unwrap().value,
        TextFormat::Json,
    )
    .unwrap()
    .replace("false", "true");
    let mut expected = original.to_vec();
    expected[original.len() - 6] = 1;
    for encoding in [BinaryEncoding::Standard, BinaryEncoding::Indexed] {
        let source = WorkerDocumentSource::EditedText {
            text: text.clone(),
            format: TextFormat::Json,
            original: original.to_vec(),
        };
        let encode_options = EncodeOptions {
            encoding,
            encrypted: false,
        };
        let result = perform_worker_mode_switch(WorkerModeSwitchRequest {
            source: source.clone(),
            target_mode: WorkerEditorMode::RtonHex,
            encode_options,
        })
        .unwrap();
        let bytes = match encoding {
            BinaryEncoding::Standard => expected.clone(),
            BinaryEncoding::Indexed => serde_rton::transcode_to_indexed(&expected).unwrap(),
        };
        let size = perform_worker_rton_size(WorkerRtonSizeRequest {
            source,
            encode_options,
        })
        .unwrap();
        assert_eq!(size.byte_len, bytes.len());
        assert_eq!(result.surface, WorkerSurface::RtonBytes(bytes));
    }
}

#[test]
fn text_editors_report_short_handles_without_manufacturing_uids() {
    for format in [TextFormat::Json, TextFormat::Yaml, TextFormat::Toml] {
        for (text, id) in [
            ("RTID(:34.12)", Rtid::Null),
            (
                "RTID(:34.12@4)",
                Rtid::Alias {
                    alias: ":34.12".into(),
                    table: "4".into(),
                },
            ),
        ] {
            let input = Value::Object(vec![("ref".into(), Value::String(text.into()))]);
            let source = WorkerDocumentSource::Text {
                text: value_to_text(&input, format).unwrap(),
                format,
            };
            let result = perform_worker_mode_switch(WorkerModeSwitchRequest {
                source,
                target_mode: WorkerEditorMode::RtonHex,
                encode_options: EncodeOptions {
                    encoding: BinaryEncoding::Standard,
                    encrypted: false,
                },
            })
            .unwrap();
            assert_eq!(
                result.compatibility,
                Some(RtonCompatibilityIssue::RuntimeHandleSyntax)
            );
            let wire = serde_json::to_vec(&result).unwrap();
            assert_eq!(
                serde_json::from_slice::<WorkerModeSwitchResponse>(&wire).unwrap(),
                result
            );
            let expected = Value::Object(vec![("ref".into(), Value::Rtid(id))]);
            assert_eq!(
                result.surface,
                WorkerSurface::RtonBytes(serde_rton::to_bytes(&expected).unwrap())
            );
        }
    }
}

#[test]
fn editing_a_sibling_preserves_ambiguous_file_references_in_all_text_formats() {
    // Sorted keys also keep TOML output comparable.
    let original = Value::Object(vec![
        (
            "alias".into(),
            Value::Rtid(Rtid::Alias {
                alias: "1.2.3".into(),
                table: "Book".into(),
            }),
        ),
        (
            "digit".into(),
            Value::Rtid(Rtid::Alias {
                alias: "1Hero".into(),
                table: "Book".into(),
            }),
        ),
        ("edit".into(), Value::Bool(false)),
        ("literal".into(), Value::String("RTID(:34.12@4)".into())),
        (
            "uid".into(),
            Value::Rtid(Rtid::Uid {
                generation: 12,
                slot: 700,
                stamp: 1234,
                table_name: Some(".".into()),
            }),
        ),
    ]);
    let mut expected = original.clone();
    let Value::Object(fields) = &mut expected else {
        unreachable!()
    };
    fields[2].1 = Value::Bool(true);
    for format in [TextFormat::Json, TextFormat::Yaml, TextFormat::Toml] {
        let text = value_to_text(&original, format)
            .unwrap()
            .replace("false", "true");
        for (encoding, bytes) in [
            (
                BinaryEncoding::Standard,
                serde_rton::to_bytes(&original).unwrap(),
            ),
            (
                BinaryEncoding::Indexed,
                serde_rton::to_indexed_bytes(&original).unwrap(),
            ),
        ] {
            let result = perform_worker_mode_switch(WorkerModeSwitchRequest {
                source: WorkerDocumentSource::EditedText {
                    text: text.clone(),
                    format,
                    original: bytes,
                },
                target_mode: WorkerEditorMode::RtonHex,
                encode_options: EncodeOptions {
                    encoding,
                    encrypted: false,
                },
            })
            .unwrap();
            let WorkerSurface::RtonBytes(bytes) = result.surface else {
                panic!()
            };
            assert_eq!(
                decode_rton_bytes(&bytes).unwrap().value,
                expected,
                "{format:?} {encoding:?}"
            );
        }
    }
}
