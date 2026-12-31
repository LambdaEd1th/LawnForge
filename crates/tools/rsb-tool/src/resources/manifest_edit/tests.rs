use super::*;
fn entry(value: &Value, id: &str) -> ResourceEntry {
    crate::resources::manifest::parse_manifest_json("resources.rton", value.clone())
        .unwrap()
        .resources
        .into_iter()
        .find(|r| r.id == id)
        .unwrap()
}

#[test]
fn inherited_group_context_and_array_paths_are_preserved() {
    let mut value = crate::edit_fixture::manifest();
    value["groups"][1].as_object_mut().unwrap().remove("res");
    value["groups"][1].as_object_mut().unwrap().remove("parent");
    value["groups"][1]["resources"][1]["path"] = json!(["images", "leaf"]);
    let before = entry(&value, "LEAF");
    let mut after = before.clone();
    after.path = "images/new_leaf".into();
    let mut document =
        ManifestDocument::decode("resources.json", &serde_json::to_vec(&value).unwrap()).unwrap();
    assert_eq!(document.apply(Some(&before), Some(&after), 3).unwrap(), 1);
    assert_eq!(
        document.value["groups"][1]["resources"][1]["path"],
        json!(["images", "new_leaf"])
    );
    assert!(document.value["groups"][1]["res"].is_null());
}

#[test]
fn new_manifest_values_use_client_numbers_and_literal_resource_names() {
    use serde_rton::Value as R;
    let numbers = json!([-1, 1, 2_147_483_648u64, 4_294_967_296u64, 1.5, 0.1]);
    assert_eq!(
        new_rton(&numbers),
        serde_json::from_value::<R>(numbers).unwrap()
    );
    for name in ["RTID(0)", r#"$BINARY("FF", 1)"#] {
        assert_eq!(new_rton(&json!(name)), R::String(name.into()));
    }
}

#[test]
fn moving_a_resource_retains_opaque_rton_types_and_slot() {
    use serde_rton::Value as R;
    let value = crate::edit_fixture::manifest();
    let before = entry(&value, "CONFIG");
    let mut after = before.clone();
    after.group = "New".into();
    after.subgroup = "New".into();
    let mut original = new_rton(&value);
    if let R::Object(fields) = &mut original {
        let R::Array(groups) = &mut fields.iter_mut().find(|(k, _)| k == "groups").unwrap().1
        else {
            panic!()
        };
        let R::Object(fields) = &mut groups[2] else {
            panic!()
        };
        let R::Array(items) = &mut fields.iter_mut().find(|(k, _)| k == "resources").unwrap().1
        else {
            panic!()
        };
        let R::Object(fields) = &mut items[0] else {
            panic!()
        };
        fields.push(("opaque".into(), R::Int8(-8)));
    }
    let bytes = serde_rton::to_bytes(&original).unwrap();
    let mut document = ManifestDocument::decode("resources.rton", &bytes).unwrap();
    document.apply(Some(&before), Some(&after), 3).unwrap();
    let encoded: R = serde_rton::from_bytes(&document.encode().unwrap()).unwrap();
    let R::Array(groups) = rton_field(&encoded, "groups").unwrap() else {
        panic!()
    };
    let R::Array(items) = rton_field(groups.last().unwrap(), "resources").unwrap() else {
        panic!()
    };
    assert_eq!(rton_field(&items[0], "opaque"), Some(&R::Int8(-8)));
    assert_eq!(serde_json::to_value(&items[0]).unwrap()["slot"], 2);
}

#[test]
fn manifest_rejects_a_mixed_header_and_preserves_valid_standard_fields() {
    use serde_rton::{FileVersion, Rtid, Value as R};
    let value = crate::edit_fixture::manifest();
    let mut original = new_rton(&value);
    let id = R::Rtid(Rtid::Uid {
        generation: 12,
        slot: 34,
        stamp: 0xabcd,
        table_name: None,
    });
    let R::Object(fields) = &mut original else {
        unreachable!()
    };
    let alias = R::Rtid(Rtid::Alias {
        alias: "1.2.3".into(),
        table: "Book".into(),
    });
    fields.push(("alias".into(), alias.clone()));
    fields.push(("uid".into(), id.clone()));
    fields.push(("wide".into(), R::Int64(1)));
    let mut bytes = serde_rton::to_indexed_bytes(&original).unwrap();
    bytes[6] = 0;
    assert!(ManifestDocument::decode("resources.rton", &bytes).is_err());
    let mut bytes = serde_rton::to_bytes(&original).unwrap();
    bytes.insert(8, 0x85);
    assert!(ManifestDocument::decode("resources.rton", &bytes).is_err());
    bytes.remove(8);
    let mut document = ManifestDocument::decode("resources.rton", &bytes).unwrap();
    assert_eq!(document.value["alias"], "RTID(1.2.3@Book)");
    assert_eq!(document.value["uid"], "RTID(12.34.0000abcd@.)");
    let before = entry(&value, "CONFIG");
    let mut after = before.clone();
    after.id = "RENAMED".into();
    document.apply(Some(&before), Some(&after), 3).unwrap();
    let saved = document.encode().unwrap();
    assert_eq!(
        FileVersion::from_header(&saved).unwrap(),
        FileVersion::Standard
    );
    let tree: R = serde_rton::from_bytes(&saved).unwrap();
    assert_eq!(rton_field(&tree, "alias"), Some(&alias));
    assert_eq!(rton_field(&tree, "uid"), Some(&id));
    assert_eq!(rton_field(&tree, "wide"), Some(&R::Int64(1)));
}

#[test]
fn indexed_rton_edits_keep_the_indexed_encoding() {
    let value = crate::edit_fixture::manifest();
    let before = entry(&value, "CONFIG");
    let mut after = before.clone();
    after.id = "NEW_CONFIG".into();
    let bytes = serde_rton::to_indexed_bytes(&new_rton(&value)).unwrap();
    let mut document = ManifestDocument::decode("resources.rton", &bytes).unwrap();
    document.apply(Some(&before), Some(&after), 3).unwrap();
    let bytes = document.encode().unwrap();
    assert_eq!(
        &bytes[4..8],
        &serde_rton::tags::INDEXED_FILE_VERSION.to_le_bytes()
    );
    assert_eq!(
        entry(
            &ManifestDocument::decode("resources.rton", &bytes)
                .unwrap()
                .value,
            "NEW_CONFIG"
        )
        .path,
        before.path
    );
}

#[test]
fn catalog_and_editor_agree_on_typed_rton_identifiers() {
    use serde_rton::{Rtid, Value as R};
    let uid = R::Rtid(Rtid::Uid {
        generation: 12,
        slot: 34,
        stamp: 0xabcd,
        table_name: None,
    });
    let resource = R::Object(vec![
        ("id".into(), uid),
        ("type".into(), R::String("File".into())),
        ("path".into(), R::String("a.bin".into())),
    ]);
    let group = R::Object(vec![
        ("id".into(), R::String("Group".into())),
        ("resources".into(), R::Array(vec![resource])),
    ]);
    let doc = R::Object(vec![("groups".into(), R::Array(vec![group]))]);
    for bytes in [
        serde_rton::to_bytes(&doc).unwrap(),
        serde_rton::to_indexed_bytes(&doc).unwrap(),
    ] {
        let catalog = crate::resources::parse_manifest("test.rton", &bytes).unwrap();
        let edit = ManifestDocument::decode("test.rton", &bytes).unwrap();
        assert_eq!(
            catalog.resources[0].id,
            edit.value["groups"][0]["resources"][0]["id"]
        );
        assert_eq!(catalog.resources[0].id, "RTID(12.34.0000abcd@.)");
    }
}

#[test]
fn manifest_edits_retain_binary_payloads_and_wide_table_origins() {
    use serde_rton::Value as R;
    let value = crate::edit_fixture::manifest();
    let before = entry(&value, "CONFIG");
    let mut after = before.clone();
    after.id = "CHANGED".into();
    // Add opaque fields to the end of the source so their string indexes
    // cannot affect the original manifest's references.
    let mut bytes = serde_rton::to_bytes(&new_rton(&value)).unwrap();
    bytes.truncate(bytes.len() - 5);
    let extra = b"\x90\x07RTID(0)\x87\x01\x03img\x02\x01\x02\x90\x04wide\x92\x01\x01A\xffDONE";
    bytes.extend_from_slice(extra);
    let mut document = ManifestDocument::decode("resources.rton", &bytes).unwrap();
    document.apply(Some(&before), Some(&after), 3).unwrap();
    let output = document.encode().unwrap();
    assert!(output.ends_with(extra));
    let tree = serde_rton::from_bytes::<R>(&output).unwrap();
    assert!(matches!(
        rton_field(&tree, "RTID(0)"),
        Some(R::BinaryField(_))
    ));
    assert_eq!(rton_field(&tree, "wide"), Some(&R::String("A".into())));
}
