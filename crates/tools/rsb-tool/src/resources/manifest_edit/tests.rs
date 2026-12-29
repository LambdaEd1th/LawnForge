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
fn compact_rton_edits_keep_the_compact_encoding() {
    let value = crate::edit_fixture::manifest();
    let before = entry(&value, "CONFIG");
    let mut after = before.clone();
    after.id = "NEW_CONFIG".into();
    let bytes = serde_rton::to_compact_bytes(&new_rton(&value)).unwrap();
    let mut document = ManifestDocument::decode("resources.rton", &bytes).unwrap();
    document.apply(Some(&before), Some(&after), 3).unwrap();
    let bytes = document.encode().unwrap();
    assert_eq!(
        &bytes[4..8],
        &serde_rton::tags::COMPACT_FILE_VERSION.to_le_bytes()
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
