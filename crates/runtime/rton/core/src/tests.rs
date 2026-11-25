use super::*;
use serde_rton::{Rtid, Value};

const SAMPLE: &str = r#"{
  "name": "Peashooter",
  "enabled": true,
  "cost": 100,
  "resource": "RTID(0)",
  "payload": "$BINARY(\"0A0B0C\", 3)"
}"#;

#[test]
fn parses_editor_json_with_rton_strings() {
    let doc = parse_text(SAMPLE, TextFormat::Json).expect("json parses");
    assert_eq!(doc.stats.objects, 1);
    assert_eq!(doc.stats.binaries, 1);
    assert_eq!(doc.stats.rtids, 1);
}

#[test]
fn empty_documents_round_trip_across_every_worker_mode() {
    let empty = Value::Object(Vec::new());
    let text_surfaces = [
        (TextFormat::Json, "{}"),
        (TextFormat::Yaml, "---\n"),
        (TextFormat::Toml, "\n"),
    ];

    for (format, text) in text_surfaces {
        assert_eq!(
            value_to_text(&empty, format).expect("empty value renders"),
            text
        );
        assert_eq!(
            parse_text(text, format).expect("empty text parses").value,
            empty
        );
    }

    let rton = encode_rton_bytes(&empty, EncodeOptions::default()).expect("empty RTON encodes");
    let sources = [
        WorkerDocumentSource::RtonBytes(rton),
        WorkerDocumentSource::Text {
            text: "{}".to_string(),
            format: TextFormat::Json,
        },
        WorkerDocumentSource::Text {
            text: "---\n".to_string(),
            format: TextFormat::Yaml,
        },
        WorkerDocumentSource::Text {
            text: "\n".to_string(),
            format: TextFormat::Toml,
        },
    ];
    let targets = [
        (WorkerEditorMode::RtonHex, None),
        (WorkerEditorMode::Json, Some((TextFormat::Json, "{}"))),
        (WorkerEditorMode::Yaml, Some((TextFormat::Yaml, "---\n"))),
        (WorkerEditorMode::Toml, Some((TextFormat::Toml, "\n"))),
    ];

    for source in sources {
        for (target_mode, expected_text) in targets {
            let outcome = perform_worker_mode_switch(WorkerModeSwitchRequest {
                previous_document_id: None,
                source: Some(source.clone()),
                target_mode,
                search_query: String::new(),
                encode_options: EncodeOptions::default(),
            })
            .expect("empty document switches mode");
            assert_eq!(outcome.document.value, empty);

            match (outcome.response.surface, expected_text) {
                (WorkerSurface::RtonBytes(bytes), None) => {
                    assert_eq!(
                        decode_rton_bytes(&bytes).expect("empty RTON decodes").value,
                        empty
                    );
                }
                (
                    WorkerSurface::Text { text, format, .. },
                    Some((expected_format, expected_text)),
                ) => {
                    assert_eq!(format, expected_format);
                    assert_eq!(text, expected_text);
                }
                _ => panic!("worker returned the wrong empty surface kind"),
            }
        }
    }
}

#[test]
fn round_trips_standard_rton_bytes() {
    let doc = parse_text(SAMPLE, TextFormat::Json).expect("json parses");
    let bytes = encode_rton_bytes(&doc.value, EncodeOptions::default()).expect("rton encodes");
    let decoded = decode_rton_bytes(&bytes).expect("rton decodes");
    assert_eq!(decoded.value, doc.value);
    assert_eq!(decoded.byte_len, Some(bytes.len()));
    assert_eq!(decoded.encoding_source, BinaryEncoding::Standard);
}

#[test]
fn decodes_standard_rton_from_reader() {
    let doc = parse_text(SAMPLE, TextFormat::Json).expect("json parses");
    let bytes = encode_rton_bytes(&doc.value, EncodeOptions::default()).expect("rton encodes");
    let decoded = decode_rton_reader(std::io::Cursor::new(bytes.clone())).expect("reader decodes");

    assert_eq!(decoded.value, doc.value);
    assert!(!decoded.encrypted_source);
    assert_eq!(decoded.byte_len, Some(bytes.len()));
    assert_eq!(decoded.encoding_source, BinaryEncoding::Standard);
}

#[test]
fn decodes_hex_rton_text() {
    let doc = parse_text(SAMPLE, TextFormat::Json).expect("json parses");
    let bytes = encode_rton_bytes(&doc.value, EncodeOptions::default()).expect("rton encodes");
    let hex = bytes_to_hex(&bytes);
    let decoded = decode_hex_rton(&hex).expect("hex rton decodes");
    assert_eq!(decoded.value, doc.value);
}

#[test]
fn reads_and_edits_values_by_tree_path() {
    let mut value = Value::Object(vec![
        (
            "a.b#c".to_string(),
            Value::Array(vec![Value::String("first".to_string()), Value::Bool(true)]),
        ),
        ("count".to_string(), Value::UInt16(12)),
        ("resource".to_string(), Value::Rtid(Rtid::Null)),
    ]);

    assert_eq!(
        value_at_path(&value, "$.a\\.b\\#c#0[0]").expect("path resolves"),
        &Value::String("first".to_string())
    );

    edit_value_at_path(&mut value, "$.a\\.b\\#c#0[1]", "false").expect("bool edits");
    assert_eq!(
        value_at_path(&value, "$.a\\.b\\#c#0[1]").expect("path resolves"),
        &Value::Bool(false)
    );

    edit_value_at_path(&mut value, "$.count#1", "65535").expect("u16 edits");
    assert_eq!(
        value_at_path(&value, "$.count#1").expect("path resolves"),
        &Value::UInt16(u16::MAX)
    );

    edit_value_at_path(&mut value, "$.resource#2", "RTID(example@parent)").expect("rtid edits");
    assert_eq!(
        scalar_edit_text(value_at_path(&value, "$.resource#2").expect("path resolves")),
        Some("RTID(example@parent)".to_string())
    );
}

#[test]
fn rejects_invalid_scalar_edits_without_changing_value() {
    let mut value = Value::Object(vec![("count".to_string(), Value::UInt8(7))]);

    let error = edit_value_at_path(&mut value, "$.count#0", "300")
        .expect_err("out-of-range u8 is rejected");
    assert!(error.to_string().contains("Invalid u8 value"));
    assert_eq!(
        value_at_path(&value, "$.count#0").expect("path resolves"),
        &Value::UInt8(7)
    );
}

#[test]
fn searches_value_tree_paths_and_previews() {
    let value = Value::Object(vec![
        (
            "space key".to_string(),
            Value::String("needle value".to_string()),
        ),
        (
            "items".to_string(),
            Value::Array(vec![Value::Bool(false), Value::UInt16(42)]),
        ),
    ]);

    let by_preview = search_value_tree(&value, "NEEDLE", 120);
    assert!(by_preview.done);
    assert!(!by_preview.capped);
    assert_eq!(by_preview.scanned, 5);
    assert_eq!(by_preview.matches.len(), 1);
    assert_eq!(by_preview.matches[0].path, "$.space key#0");
    assert_eq!(by_preview.matches[0].display_path, "$[\"space key\"]");
    assert_eq!(
        value_at_path(&value, &by_preview.matches[0].path).expect("path resolves"),
        &Value::String("needle value".to_string())
    );

    let by_path = search_value_tree(&value, "items[1]", 120);
    assert_eq!(by_path.matches.len(), 1);
    assert_eq!(by_path.matches[0].path, "$.items#1[1]");
    assert_eq!(by_path.matches[0].display_path, "$.items[1]");
}

#[test]
fn caps_value_search_results() {
    let value = Value::Array(vec![
        Value::String("same".to_string()),
        Value::String("same".to_string()),
        Value::String("same".to_string()),
    ]);

    let result = search_value_tree(&value, "same", 2);
    assert!(!result.done);
    assert!(result.capped);
    assert_eq!(result.matches.len(), 2);
    assert_eq!(result.scanned, 3);
}

#[test]
fn inspector_search_bounds_matches_queries_and_traversal() {
    let large = format!("[{}]", vec!["\"same\""; 1_000].join(","));
    let search = |query: String| {
        perform_worker_inspect(WorkerInspectRequest::Search {
            source: WorkerDocumentSource::Text {
                text: large.clone(),
                format: TextFormat::Json,
            },
            query,
        })
    };
    let WorkerInspectResponse::Search(result) = search("same".into()).unwrap() else {
        panic!("inspector search returned a jump");
    };
    assert_eq!(result.matches.len(), 256);
    assert!(result.capped);
    assert!(search("😀".repeat(INSPECTOR_QUERY_LIMIT)).is_ok());
    assert!(search("😀".repeat(INSPECTOR_QUERY_LIMIT + 1)).is_err());

    let value = Value::Object(vec![("x".repeat(100), Value::Null)]);
    let skipped = super::value_tree::search_value_tree_bounded(&value, "x", 256, 100, 10);
    assert_eq!(
        (skipped.scanned, skipped.done, skipped.capped),
        (1, false, false)
    );
    let rows = Value::Array(vec![Value::Null; 30]);
    let scanned = super::value_tree::search_value_tree_bounded(&rows, "absent", 256, 5, 4096);
    assert_eq!(
        (scanned.scanned, scanned.done, scanned.capped),
        (5, false, false)
    );
}

#[test]
fn inspector_initial_index_caps_rows_without_capping_document_statistics() {
    let fields = (0..TREE_ROW_LIMIT + 20)
        .map(|index| format!(r#""key{index}":{index}"#))
        .collect::<Vec<_>>()
        .join(",");
    let index = perform_worker_inspect(WorkerInspectRequest::Index {
        source: WorkerDocumentSource::Text {
            text: format!("{{{fields}}}"),
            format: TextFormat::Json,
        },
    })
    .unwrap();
    let WorkerInspectResponse::Index { stats, rows } = index else {
        panic!("expected an inspector index");
    };
    assert_eq!(stats.nodes, TREE_ROW_LIMIT + 21);
    assert_eq!(rows.rows.len(), TREE_ROW_LIMIT);
    assert!(rows.truncated);
    assert_eq!(rows.rows[0].path, "$");
}

#[test]
fn inspector_worker_metadata_caps_rows_without_changing_statistics_or_search() {
    let count = TREE_ROW_LIMIT + 20;
    let fields = (0..count)
        .map(|index| format!(r#""needle{index}":{index}"#))
        .collect::<Vec<_>>()
        .join(",");
    let text = format!("{{{fields}}}");
    let source = WorkerDocumentSource::Text {
        text: text.clone(),
        format: TextFormat::Json,
    };
    let WorkerInspectResponse::Index { stats, rows } =
        perform_worker_inspect(WorkerInspectRequest::Index {
            source: source.clone(),
        })
        .unwrap()
    else {
        panic!("expected inspector index");
    };
    assert_eq!(stats.nodes, count + 1);
    assert_eq!(rows.rows.len(), TREE_ROW_LIMIT);
    assert!(rows.truncated);

    let query = " needle ".to_owned();
    let check = |response_stats: &ValueStats,
                 response_rows: &TreeRows,
                 search: Option<&ValueSearchResult>| {
        assert_eq!(response_stats, &stats);
        assert_eq!(response_rows, &rows);
        let search = search.unwrap();
        assert_eq!(search.query, "needle");
        assert_eq!(search.matches.len(), count);
        assert_eq!(
            search.matches.last().unwrap().path,
            format!("$.needle{}#{}", count - 1, count - 1)
        );
        assert!(search.done);
        assert!(!search.capped);
    };
    let parsed = perform_worker_parse(WorkerParseRequest {
        previous_document_id: None,
        source: Some(source.clone()),
        search_query: query.clone(),
    })
    .unwrap()
    .response;
    check(
        &parsed.stats,
        &parsed.tree_rows,
        parsed.search_result.as_ref(),
    );

    for target_mode in [WorkerEditorMode::Yaml, WorkerEditorMode::RtonHex] {
        let converted = perform_worker_mode_switch(WorkerModeSwitchRequest {
            previous_document_id: None,
            source: Some(source.clone()),
            target_mode,
            search_query: query.clone(),
            encode_options: EncodeOptions::default(),
        })
        .unwrap()
        .response;
        check(
            &converted.stats,
            &converted.tree_rows,
            converted.search_result.as_ref(),
        );
    }

    let opened = perform_worker_open_text(WorkerOpenTextRequest {
        bytes: text.into_bytes(),
        format: TextFormat::Json,
        search_query: query,
    })
    .unwrap()
    .response;
    check(
        opened.stats.as_ref().unwrap(),
        &opened.tree_rows,
        opened.search_result.as_ref(),
    );
}

fn inspector_tree(source: WorkerDocumentSource, expanded_paths: &[&str]) -> TreeRows {
    let response = perform_worker_inspect(WorkerInspectRequest::Tree {
        source,
        expanded_paths: expanded_paths.iter().map(|path| (*path).into()).collect(),
    })
    .unwrap();
    let WorkerInspectResponse::Tree(rows) = response else {
        panic!("expected inspector tree rows");
    };
    rows
}

#[test]
fn inspector_tree_projects_canonical_duplicate_and_escaped_paths_in_order() {
    let text = r#"{"dupe":{"a.#":[{"leaf":4}]},"dupe":{"other":5}}"#;
    let text_source = WorkerDocumentSource::Text {
        text: text.into(),
        format: TextFormat::Json,
    };
    let doc = parse_text(text, TextFormat::Json).unwrap();
    let expanded = ["$", "$.dupe#0", r"$.dupe#0.a\.\##0", r"$.dupe#0.a\.\##0[0]"];
    let expected = [
        ("$", "root", 0, 2),
        ("$.dupe#0", "dupe", 1, 1),
        (r"$.dupe#0.a\.\##0", "a.#", 2, 1),
        (r"$.dupe#0.a\.\##0[0]", "[0]", 3, 1),
        (r"$.dupe#0.a\.\##0[0].leaf#0", "leaf", 4, 0),
        ("$.dupe#1", "dupe", 1, 1),
    ];
    let sources = [
        text_source.clone(),
        WorkerDocumentSource::RtonBytes(
            encode_rton_bytes(&doc.value, EncodeOptions::default()).unwrap(),
        ),
        WorkerDocumentSource::RtonBytes(
            encode_rton_bytes(
                &doc.value,
                EncodeOptions {
                    encoding: BinaryEncoding::Compact,
                    encrypted: false,
                },
            )
            .unwrap(),
        ),
    ];
    for source in sources {
        let tree = inspector_tree(source.clone(), &expanded);
        assert!(!tree.truncated);
        assert_eq!(
            tree.rows
                .iter()
                .map(|row| (
                    row.path.as_str(),
                    row.label.as_str(),
                    row.depth,
                    row.child_count
                ))
                .collect::<Vec<_>>(),
            expected,
        );
        // Repeated, absent or collapsed descendants cannot cause synthetic rows.
        let collapsed = inspector_tree(source.clone(), &["$", "$.wrong#0", "$.dupe#0.a"]);
        assert_eq!(collapsed.rows.len(), 3);
        let root_only = inspector_tree(source, &["$.dupe#0", "$.dupe#0"]);
        assert_eq!(root_only.rows.len(), 1);
        assert_eq!(root_only.rows[0].path, "$");
        assert!(!root_only.truncated);
    }

    let WorkerInspectResponse::Index { rows, .. } =
        perform_worker_inspect(WorkerInspectRequest::Index {
            source: text_source.clone(),
        })
        .unwrap()
    else {
        panic!("expected inspector index");
    };
    assert_eq!(rows, inspector_tree(text_source, &["$"]));
}

#[test]
fn inspector_tree_bounds_requests_and_reports_omitted_rows() {
    let oversized_key = ".".repeat(INSPECTOR_PATH_LIMIT / 2 - 1);
    let boundary_key = ".".repeat(INSPECTOR_PATH_LIMIT / 2 - 2);
    let source = WorkerDocumentSource::Text {
        text: format!(r#"{{"{oversized_key}":0,"{boundary_key}":1,"visible":2}}"#),
        format: TextFormat::Json,
    };
    let tree = inspector_tree(source.clone(), &["$"]);
    assert!(tree.truncated);
    assert_eq!(tree.rows.len(), 3);
    assert_eq!(tree.rows[1].path.len(), INSPECTOR_PATH_LIMIT);
    assert_eq!(tree.rows[2].path, "$.visible#2");

    let valid = WorkerInspectRequest::Tree {
        source: source.clone(),
        expanded_paths: vec!["$".into(); INSPECTOR_EXPANDED_PATH_LIMIT],
    };
    assert!(valid.validate().is_ok());
    for (source, expanded_paths) in [
        (
            source.clone(),
            vec!["$".into(); INSPECTOR_EXPANDED_PATH_LIMIT + 1],
        ),
        (source, vec!["😀".repeat(INSPECTOR_PATH_LIMIT / 4 + 1)]),
        (
            WorkerDocumentSource::RtonBytes(vec![0; INSPECTOR_SOURCE_LIMIT + 1]),
            Vec::new(),
        ),
    ] {
        assert!(matches!(
            WorkerInspectRequest::Tree {
                source,
                expanded_paths
            }
            .validate(),
            Err(CoreError::InvalidWorkerRequest(_)),
        ));
    }

    for count in [TREE_ROW_LIMIT - 1, TREE_ROW_LIMIT] {
        let source = WorkerDocumentSource::Text {
            text: format!("[{}0]", "0,".repeat(count - 1)),
            format: TextFormat::Json,
        };
        let tree = inspector_tree(source, &["$"]);
        assert_eq!(tree.rows.len(), TREE_ROW_LIMIT);
        assert_eq!(tree.truncated, count == TREE_ROW_LIMIT);
    }
}

#[test]
fn inspector_tree_projection_stops_at_depth_without_dropping_other_branches() {
    let value = parse_text("[[[[0]]],1]", TextFormat::Json).unwrap().value;
    let paths = ["$", "$[0]", "$[0][0]", "$[0][0][0]"]
        .into_iter()
        .map(String::from)
        .collect();
    let tree = super::value_tree::flatten_expanded_value_tree_bounded(&value, &paths, 30, 100, 2);
    assert!(tree.truncated);
    assert_eq!(
        tree.rows
            .iter()
            .map(|row| row.path.as_str())
            .collect::<Vec<_>>(),
        ["$", "$[0]", "$[0][0]", "$[1]"],
    );
    assert_eq!(tree.rows[2].child_count, 1);
}

#[test]
fn inspector_jump_preserves_duplicate_keys_and_uses_utf16() {
    let text = r#"{"😀":0,"dupe":1,"dupe":2}"#;
    let jump = |path: String| {
        perform_worker_inspect(WorkerInspectRequest::LocateText {
            text: text.into(),
            format: TextFormat::Json,
            path,
        })
    };
    let prefix = &text[..text.rfind("\"dupe\"").unwrap()];
    assert_eq!(
        jump("$.dupe#2".into()).unwrap(),
        WorkerInspectResponse::LocateText(Some(WorkerInspectorPosition {
            line: 1,
            utf16_column: prefix.encode_utf16().count()
        }))
    );
    assert_eq!(
        jump("$.missing#9".into()).unwrap(),
        WorkerInspectResponse::LocateText(None)
    );
    assert!(jump("x".repeat(4097)).is_err());
}

fn inspector_byte_offset(bytes: &[u8], path: &str) -> Option<usize> {
    let response = perform_worker_inspect(WorkerInspectRequest::LocateBytes {
        bytes: bytes.to_vec(),
        path: path.into(),
    })
    .expect("valid byte inspector request");
    let WorkerInspectResponse::LocateBytes(offset) = response else {
        panic!("inspector returned the wrong response type");
    };
    offset
}

#[test]
fn inspector_locates_nested_hex_values_and_duplicate_keys() {
    // Standard root, two identical keys, and a nested object in the second
    // array. Assert positions in this exact wire representation, not a re-encode.
    let bytes = b"RTON\x01\0\0\0\x81\x04dupe\x86\xfd\x02\x0a\x11\x0a\x22\xfe\x81\x04dupe\x86\xfd\x02\x0a\x33\x85\x81\x03key\x0a\x44\xff\xfe\xffDONE";
    assert!(decode_rton_bytes(bytes).is_ok());
    assert_eq!(inspector_byte_offset(bytes, "$"), Some(8));
    assert_eq!(inspector_byte_offset(bytes, "$.dupe#0[1]"), Some(19));
    assert_eq!(inspector_byte_offset(bytes, "$.dupe#1[0]"), Some(31));
    assert_eq!(inspector_byte_offset(bytes, "$.dupe#1[1].key#0"), Some(39));
    assert_eq!(inspector_byte_offset(bytes, "$.dupe#1[1].key#1"), None);
    assert_eq!(inspector_byte_offset(bytes, "$.dupe#1[bad]"), None);
    assert_eq!(
        inspector_byte_offset(&bytes[..39], "$.dupe#1[1].key#0"),
        None
    );
    assert_eq!(inspector_byte_offset(b"not RTON bytes", "$"), None);
}

#[test]
fn inspector_uses_compact_offsets_without_projecting_them_onto_ciphertext() {
    let value = Value::Object(vec![(
        "items".into(),
        Value::Array(vec![Value::Bool(false), Value::UInt8(0xd5)]),
    )]);
    let options = EncodeOptions {
        encoding: BinaryEncoding::Compact,
        encrypted: false,
    };
    let mut plain = encode_rton_bytes(&value, options).unwrap();
    let expected = plain
        .windows(2)
        .position(|wire| wire == [0x0a, 0xd5])
        .unwrap();
    assert_eq!(
        inspector_byte_offset(&plain, "$.items#0[1]"),
        Some(expected)
    );

    let encrypted = encode_rton_bytes(
        &value,
        EncodeOptions {
            encrypted: true,
            ..options
        },
    )
    .unwrap();
    assert!(encrypted.starts_with(ENCRYPTED_RTON_PREFIX));
    assert_eq!(decode_rton_bytes(&encrypted).unwrap().value, value);
    assert_eq!(inspector_byte_offset(&encrypted, "$"), None);
    assert_eq!(inspector_byte_offset(&encrypted, "$.items#0[1]"), None);
    let decrypted = decrypt_rton_bytes_if_needed(&encrypted).unwrap().unwrap();
    assert_eq!(
        inspector_byte_offset(&decrypted, "$.items#0[1]"),
        Some(expected)
    );

    let array = plain
        .windows(2)
        .position(|wire| wire == [0xb9, 0xfd])
        .unwrap();
    plain[array + 2..array + 6].copy_from_slice(&u32::MAX.to_le_bytes());
    assert_eq!(inspector_byte_offset(&plain, "$.items#0[1]"), None);
}

#[test]
fn inspector_byte_requests_keep_source_and_path_limits() {
    let request = WorkerInspectRequest::LocateBytes {
        bytes: vec![0; INSPECTOR_SOURCE_LIMIT + 1],
        path: "$".into(),
    };
    assert!(matches!(
        request.validate(),
        Err(CoreError::InvalidWorkerRequest(_))
    ));
    let oversized_path = WorkerInspectRequest::LocateBytes {
        bytes: Vec::new(),
        path: "😀".repeat(1025),
    };
    assert!(matches!(
        oversized_path.validate(),
        Err(CoreError::InvalidWorkerRequest(_))
    ));
}

#[test]
fn flattens_large_expanded_root_in_order() {
    let value = Value::Object(
        (0..600)
            .map(|index| (format!("key{index:03}"), Value::UInt16(index)))
            .collect(),
    );
    let expanded_paths = std::collections::HashSet::from(["$".to_string()]);

    let rows = flatten_expanded_value_tree(&value, &expanded_paths, usize::MAX);

    assert!(!rows.truncated);
    assert_eq!(rows.rows.len(), 601);
    assert_eq!(rows.rows[0].path, "$");
    assert_eq!(rows.rows[1].path, "$.key000#0");
    assert_eq!(rows.rows[1].label, "key000");
    assert_eq!(rows.rows[600].path, "$.key599#599");
    assert_eq!(rows.rows[600].label, "key599");
}

#[test]
fn round_trips_encrypted_rton_bytes() {
    let doc = parse_text(SAMPLE, TextFormat::Json).expect("json parses");
    let bytes = encode_rton_bytes(
        &doc.value,
        EncodeOptions {
            encoding: BinaryEncoding::Standard,
            encrypted: true,
        },
    )
    .expect("encrypted rton encodes");
    assert!(bytes.starts_with(ENCRYPTED_RTON_PREFIX));
    let decoded = decode_rton_bytes(&bytes).expect("encrypted rton decodes");
    assert!(decoded.encrypted_source);
    assert_eq!(decoded.encoding_source, BinaryEncoding::Standard);
    assert_eq!(decoded.value, doc.value);

    let decoded =
        decode_rton_reader(std::io::Cursor::new(bytes)).expect("encrypted reader decodes");
    assert!(decoded.encrypted_source);
    assert_eq!(decoded.encoding_source, BinaryEncoding::Standard);
    assert_eq!(decoded.value, doc.value);
}

#[test]
fn decodes_compact_rton_source_encoding() {
    let doc = parse_text(SAMPLE, TextFormat::Json).expect("json parses");
    let bytes = encode_rton_bytes(
        &doc.value,
        EncodeOptions {
            encoding: BinaryEncoding::Compact,
            encrypted: false,
        },
    )
    .expect("compact rton encodes");

    let decoded = decode_rton_bytes(&bytes).expect("compact rton decodes");
    assert!(!decoded.encrypted_source);
    assert_eq!(decoded.encoding_source, BinaryEncoding::Compact);
    assert_eq!(decoded.value, doc.value);
}

#[test]
fn decodes_encrypted_compact_rton_source_encoding() {
    let doc = parse_text(SAMPLE, TextFormat::Json).expect("json parses");
    let bytes = encode_rton_bytes(
        &doc.value,
        EncodeOptions {
            encoding: BinaryEncoding::Compact,
            encrypted: true,
        },
    )
    .expect("encrypted compact rton encodes");

    let decoded = decode_rton_bytes(&bytes).expect("encrypted compact rton decodes");
    assert!(decoded.encrypted_source);
    assert_eq!(decoded.encoding_source, BinaryEncoding::Compact);
    assert_eq!(decoded.value, doc.value);
}

#[test]
fn decrypts_encrypted_rton_bytes_for_display() {
    let doc = parse_text(SAMPLE, TextFormat::Json).expect("json parses");
    let plain = encode_rton_bytes(&doc.value, EncodeOptions::default()).expect("rton encodes");
    let encrypted = encode_rton_bytes(
        &doc.value,
        EncodeOptions {
            encoding: BinaryEncoding::Standard,
            encrypted: true,
        },
    )
    .expect("encrypted rton encodes");

    assert_eq!(
        decrypt_rton_bytes_if_needed(&plain).expect("plain check"),
        None
    );
    assert_eq!(
        decrypt_rton_bytes_if_needed(&encrypted).expect("encrypted decrypt"),
        Some(plain)
    );
}

fn worker_crypto(operation: WorkerRtonCryptoOperation, bytes: Vec<u8>) -> Option<Vec<u8>> {
    match perform_worker_rton_crypto(WorkerRtonCryptoRequest { operation, bytes })
        .unwrap()
        .surface
    {
        Some(WorkerSurface::RtonBytes(bytes)) => Some(bytes),
        None => None,
        Some(_) => panic!("expected a byte surface"),
    }
}

#[test]
fn encrypted_hex_returns_the_exact_standard_and_compact_frames() {
    let doc = parse_text(SAMPLE, TextFormat::Json).unwrap();
    let value = Value::Object(vec![(
        "nested".into(),
        Value::Array(vec![doc.value, Value::String("DONE".into())]),
    )]);
    for encoding in [BinaryEncoding::Standard, BinaryEncoding::Compact] {
        let plain = encode_rton_bytes(
            &value,
            EncodeOptions {
                encoding,
                encrypted: false,
            },
        )
        .unwrap();
        let mut source = plain.clone();
        source.extend_from_slice(b"other bytes ending in DONE");
        let wrapped = serde_rton::encrypt_data(&source).unwrap();

        assert_eq!(
            worker_crypto(WorkerRtonCryptoOperation::OpenEncrypted, wrapped),
            Some(plain.clone())
        );
        assert_eq!(detect_rton_binary_encoding(&plain), encoding);
        assert_eq!(open_encrypted_rton_hex(&plain), None);
    }
}

#[test]
fn encrypted_hex_does_not_expose_guessed_plaintext_for_opaque_sources() {
    for input in [
        b"\x10\x00\xA5".as_slice(),
        &serde_rton::encrypt_data(b"not an RTON frame\xffDONE").unwrap(),
        &serde_rton::encrypt_data(b"RTON\x01\0\0\0\x81\x01x\x7f\xffDONEsuffix").unwrap(),
        &serde_rton::encrypt_data(b"RTON\x01\0\0\0\x81\x04DONE").unwrap(),
        &serde_rton::encrypt_data(b"RTON\x01\0\0\0\0").unwrap(),
    ] {
        assert_eq!(
            worker_crypto(WorkerRtonCryptoOperation::OpenEncrypted, input.to_vec()),
            None
        );
    }
}

#[test]
fn encrypted_hex_reopens_framed_but_invalid_bytes_for_repair() {
    for edited in [
        b"RTON\x01\0\0\0\x81\x01x\xfe\xffDONE".as_slice(),
        b"RTON\x01\0\x01\0\xb8\x81\x01x\xfe\xffDONE".as_slice(),
    ] {
        assert!(decode_rton_bytes(edited).is_err());
        let encrypted = worker_crypto(WorkerRtonCryptoOperation::WrapHex, edited.to_vec()).unwrap();
        assert_eq!(
            worker_crypto(WorkerRtonCryptoOperation::OpenEncrypted, encrypted),
            Some(edited.to_vec())
        );
    }
}

#[test]
fn encrypted_hex_save_wraps_arbitrary_edited_bytes_without_reencoding() {
    let edited = b"RTON\x01\0\0\0\x81\x01x\x7f\xffDONE\x90\0";
    assert!(decode_rton_bytes(edited).is_err());
    let wrapped = worker_crypto(WorkerRtonCryptoOperation::WrapHex, edited.to_vec()).unwrap();
    assert!(wrapped.starts_with(ENCRYPTED_RTON_PREFIX));
    let payload = serde_rton::decrypt_data(&wrapped).unwrap();
    assert_eq!(&payload[..edited.len()], edited);
    assert!(payload[edited.len()..].iter().all(|&byte| byte == 0));
    assert_eq!(open_encrypted_rton_hex(&wrapped), None);
    let wrap = WorkerRtonCryptoOperation::WrapHex;
    assert!(check_web_rton_crypto_size(wrap, WEB_RTON_CRYPTO_LIMIT).is_ok());
    assert!(check_web_rton_crypto_size(wrap, WEB_RTON_CRYPTO_LIMIT + 1).is_err());
    let open = WorkerRtonCryptoOperation::OpenEncrypted;
    assert!(open.web_input_limit() > wrap.web_input_limit());
    assert!(check_web_rton_crypto_size(open, open.web_input_limit()).is_ok());
    assert!(check_web_rton_crypto_size(open, open.web_input_limit() + 1).is_err());
}

#[test]
fn worker_mode_switch_decodes_rton_and_returns_text_surface() {
    let doc = parse_text(SAMPLE, TextFormat::Json).expect("json parses");
    let bytes = encode_rton_bytes(&doc.value, EncodeOptions::default()).expect("rton encodes");

    let response = perform_worker_mode_switch(WorkerModeSwitchRequest {
        previous_document_id: None,
        source: Some(WorkerDocumentSource::RtonBytes(bytes)),
        target_mode: WorkerEditorMode::Json,
        search_query: "Peashooter".to_string(),
        encode_options: EncodeOptions::default(),
    })
    .expect("worker mode switch succeeds");

    assert_eq!(response.document.value, doc.value);
    assert!(!response.response.tree_rows.rows.is_empty());
    assert_eq!(
        response
            .response
            .search_result
            .as_ref()
            .expect("search result")
            .matches
            .len(),
        1
    );

    let WorkerSurface::Text {
        text,
        byte_count,
        line_count,
        format,
    } = response.response.surface
    else {
        panic!("expected text surface");
    };
    assert_eq!(format, TextFormat::Json);
    assert!(text.contains("Peashooter"));
    assert_eq!(byte_count, text.len());
    assert_eq!(line_count, text.lines().count());
}

#[test]
fn worker_parse_decodes_source_and_returns_index_payload() {
    let doc = parse_text(SAMPLE, TextFormat::Json).expect("json parses");
    let bytes = encode_rton_bytes(&doc.value, EncodeOptions::default()).expect("rton encodes");

    let response = perform_worker_parse(WorkerParseRequest {
        previous_document_id: None,
        source: Some(WorkerDocumentSource::RtonBytes(bytes)),
        search_query: "cost".to_string(),
    })
    .expect("worker parse succeeds");

    assert_eq!(response.document.value, doc.value);
    assert!(!response.response.tree_rows.rows.is_empty());
    assert_eq!(
        response
            .response
            .search_result
            .as_ref()
            .expect("search result")
            .matches
            .len(),
        1
    );
    assert_eq!(response.response.search_query, "cost");
}

#[test]
fn worker_open_text_returns_surface_and_index_for_valid_text() {
    let doc = parse_text(SAMPLE, TextFormat::Json).expect("json parses");

    let response = perform_worker_open_text(WorkerOpenTextRequest {
        bytes: SAMPLE.as_bytes().to_vec(),
        format: TextFormat::Json,
        search_query: "cost".to_string(),
    })
    .expect("worker open text succeeds");

    assert_eq!(response.document.as_ref().expect("doc").value, doc.value);
    assert!(!response.response.tree_rows.rows.is_empty());
    assert_eq!(
        response
            .response
            .search_result
            .as_ref()
            .expect("search result")
            .matches
            .len(),
        1
    );

    let WorkerSurface::Text {
        text,
        byte_count,
        line_count,
        format,
    } = response.response.surface
    else {
        panic!("expected text surface");
    };
    assert_eq!(format, TextFormat::Json);
    assert_eq!(text, SAMPLE);
    assert_eq!(byte_count, text.len());
    assert_eq!(line_count, text.lines().count());
}

#[test]
fn worker_open_text_keeps_surface_for_invalid_text() {
    let response = perform_worker_open_text(WorkerOpenTextRequest {
        bytes: b"{ invalid".to_vec(),
        format: TextFormat::Json,
        search_query: "invalid".to_string(),
    })
    .expect("worker open text keeps editable surface");

    assert!(response.document.is_none());
    assert!(response.response.tree_rows.rows.is_empty());
    assert!(response.response.search_result.is_none());
    let WorkerSurface::Text { text, .. } = response.response.surface else {
        panic!("expected text surface");
    };
    assert_eq!(text, "{ invalid");
}

#[test]
fn worker_rton_size_returns_target_encoded_length() {
    let doc = parse_text(SAMPLE, TextFormat::Json).expect("json parses");
    let bytes = encode_rton_bytes(&doc.value, EncodeOptions::default()).expect("rton encodes");
    let encode_options = EncodeOptions {
        encoding: BinaryEncoding::Compact,
        encrypted: true,
    };

    let response = perform_worker_rton_size(WorkerRtonSizeRequest {
        document_id: None,
        source: Some(WorkerDocumentSource::RtonBytes(bytes)),
        encode_options,
    })
    .expect("worker rton size succeeds");
    let expected = encode_rton_bytes(&doc.value, encode_options).expect("target rton encodes");

    assert_eq!(response.byte_len, expected.len());
}

#[test]
fn worker_document_operations_support_borrowed_cache_entries() {
    let doc = parse_text(SAMPLE, TextFormat::Json).expect("json parses");
    let response = perform_worker_mode_switch_for_document(
        &doc,
        WorkerEditorMode::Yaml,
        EncodeOptions::default(),
        "Peashooter".to_string(),
    )
    .expect("borrowed mode switch succeeds");
    assert_eq!(response.stats, doc.stats);
    assert_eq!(
        response.search_result.expect("search result").matches.len(),
        1
    );
    assert!(matches!(
        response.surface,
        WorkerSurface::Text {
            format: TextFormat::Yaml,
            ..
        }
    ));

    let parsed = perform_worker_parse_for_document(&doc, "cost".to_string());
    assert_eq!(parsed.stats, doc.stats);
    assert_eq!(
        parsed.search_result.expect("search result").matches.len(),
        1
    );

    let size = perform_worker_rton_size_for_document(&doc, EncodeOptions::default())
        .expect("borrowed size calculation succeeds");
    assert!(size.byte_len > 0);
}

#[test]
fn worker_owned_operations_reject_missing_fallback_sources() {
    let error = perform_worker_parse(WorkerParseRequest {
        previous_document_id: Some(7),
        source: None,
        search_query: String::new(),
    })
    .expect_err("core cannot resolve a worker-local cache id");
    assert!(matches!(error, CoreError::InvalidWorkerRequest(_)));
}

#[test]
fn worker_mode_switch_parses_text_and_returns_rton_surface() {
    let doc = parse_text(SAMPLE, TextFormat::Json).expect("json parses");

    let response = perform_worker_mode_switch(WorkerModeSwitchRequest {
        previous_document_id: None,
        source: Some(WorkerDocumentSource::Text {
            text: SAMPLE.to_string(),
            format: TextFormat::Json,
        }),
        target_mode: WorkerEditorMode::RtonHex,
        search_query: String::new(),
        encode_options: EncodeOptions::default(),
    })
    .expect("worker mode switch succeeds");

    assert_eq!(response.document.value, doc.value);
    assert!(response.response.search_result.is_none());

    let WorkerSurface::RtonBytes(bytes) = response.response.surface else {
        panic!("expected rton byte surface");
    };
    let decoded = decode_rton_bytes(&bytes).expect("worker rton decodes");
    assert_eq!(decoded.value, doc.value);
}

#[test]
fn worker_mode_switch_uses_rton_encode_options() {
    let doc = parse_text(SAMPLE, TextFormat::Json).expect("json parses");

    let response = perform_worker_mode_switch(WorkerModeSwitchRequest {
        previous_document_id: None,
        source: Some(WorkerDocumentSource::Text {
            text: SAMPLE.to_string(),
            format: TextFormat::Json,
        }),
        target_mode: WorkerEditorMode::RtonHex,
        search_query: String::new(),
        encode_options: EncodeOptions {
            encoding: BinaryEncoding::Compact,
            encrypted: false,
        },
    })
    .expect("worker mode switch succeeds");

    let WorkerSurface::RtonBytes(bytes) = response.response.surface else {
        panic!("expected rton byte surface");
    };
    let compact = encode_rton_bytes(
        &doc.value,
        EncodeOptions {
            encoding: BinaryEncoding::Compact,
            encrypted: false,
        },
    )
    .expect("compact rton encodes");
    assert_eq!(bytes, compact);
}

#[test]
fn surface_text_search_preserves_utf8_boundaries_and_caps_results() {
    let text = format!("{}世界{}", "Alpha ".repeat(3_000), " alpha".repeat(3_000));
    let result = find_text_search_result(&text, "alpha", false);

    assert_eq!(result.matches.len(), SURFACE_SEARCH_MATCH_LIMIT);
    assert!(result.capped);
    assert!(result.matches.iter().all(|match_| {
        text.is_char_boundary(match_.start)
            && text.is_char_boundary(match_.end)
            && text[match_.start..match_.end].eq_ignore_ascii_case("alpha")
    }));
}

#[test]
fn surface_hex_search_returns_non_overlapping_matches() {
    let bytes = b"aaaaAAaa".to_vec();
    let result = find_hex_search_result(&bytes, b"aa", true);

    assert_eq!(
        result.matches,
        vec![
            HexSearchMatch {
                offset: 0,
                length: 2,
            },
            HexSearchMatch {
                offset: 2,
                length: 2,
            },
            HexSearchMatch {
                offset: 4,
                length: 2,
            },
            HexSearchMatch {
                offset: 6,
                length: 2,
            },
        ]
    );
    assert!(!result.capped);
}
