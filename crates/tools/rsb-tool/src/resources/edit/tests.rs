use super::*;
use crate::resources::manifest_edit::ManifestDocument;
use rsb_archive::Rsb;

fn catalog(archive: Arc<ArchiveDocument>, edits: &PacketEdits) -> Arc<ResourceCatalog> {
    let manifest = pollster::block_on(resources::load_manifests(
        archive.clone(),
        edits.clone(),
        RemovedPackets::new(),
    ));
    Arc::new(resources::build_catalog(
        &manifest,
        &resources::physical_files(&archive, edits, &RemovedPackets::new()),
    ))
}
fn entry(catalog: &ResourceCatalog, id: &str) -> ResourceEntry {
    catalog
        .rows
        .iter()
        .find(|r| r.entry.id == id)
        .unwrap()
        .entry
        .clone()
}
fn run(
    archive: Arc<ArchiveDocument>,
    edits: PacketEdits,
    change: ResourceChange,
) -> Result<ResourceCommit, String> {
    let catalog = catalog(archive.clone(), &edits);
    let ptx = archive.ptx_infos.as_ref().clone();
    pollster::block_on(apply(
        archive,
        edits,
        RemovedPackets::new(),
        ptx,
        catalog,
        change,
    ))
}
fn save(archive: &ArchiveDocument, commit: &ResourceCommit) -> Arc<ArchiveDocument> {
    let mut archive = archive.clone();
    archive.metadata_override = commit.metadata.clone();
    let edit = editing::archive_edit(
        &commit.edits,
        &RemovedPackets::new(),
        archive.packets.len(),
        &commit.ptx,
        &archive.ptx_infos,
    );
    let bytes = crate::archive::save::rebuild_native(&archive, &edit).unwrap();
    Arc::new(crate::archive::loader::open_memory("edited.rsb".into(), bytes).unwrap())
}
fn png(width: u32, height: u32, color: [u8; 4]) -> Vec<u8> {
    let image = image::RgbaImage::from_pixel(width, height, image::Rgba(color));
    let mut output = Cursor::new(Vec::new());
    image
        .write_to(&mut output, image::ImageFormat::Png)
        .unwrap();
    output.into_inner()
}

#[test]
fn rename_atlas_updates_both_manifests_and_preserves_unknown_fields() {
    let archive = crate::edit_fixture::archive();
    let catalog = catalog(archive.clone(), &PacketEdits::new());
    assert_eq!(catalog.mapped, 3);
    let before = entry(&catalog, "ATLAS");
    let mut after = before.clone();
    after.id = "RENAMED_ATLAS".into();
    let commit = run(
        archive.clone(),
        PacketEdits::new(),
        ResourceChange {
            before: Some(before),
            after: Some(after),
            replacement: None,
        },
    )
    .unwrap();
    assert_eq!(commit.edits.len(), 1);
    for file in commit.edits[&0].document.files.iter() {
        let decoded = ManifestDocument::decode(&file.path, &file.data).unwrap();
        assert_eq!(
            decoded.value["groups"][1]["resources"][0]["id"],
            "RENAMED_ATLAS"
        );
        assert_eq!(
            decoded.value["groups"][1]["resources"][1]["parent"],
            "RENAMED_ATLAS"
        );
        assert_eq!(decoded.value["groups"][1]["resources"][1]["slot"], 1);
        assert_eq!(decoded.value["groups"][1]["resources"][1]["x"], -1);
        if file.path.ends_with("rton") {
            assert_eq!(decoded.value["unknown"]["keep"], true);
            assert_eq!(
                decoded.value["groups"][1]["resources"][1]["custom"]["not_exposed"],
                "preserve"
            );
        }
    }
    let reopened = save(&archive, &commit);
    assert_eq!(
        super::tests::catalog(reopened, &PacketEdits::new()).mapped,
        3
    );
}

#[test]
fn addition_and_delete_sync_slots_but_keep_physical_files() {
    let archive = crate::edit_fixture::archive();
    let mut after = entry(&catalog(archive.clone(), &PacketEdits::new()), "CONFIG");
    after.id = "ADDED".into();
    after.path = "data/added.txt".into();
    let commit = run(
        archive.clone(),
        PacketEdits::new(),
        ResourceChange {
            before: None,
            after: Some(after),
            replacement: Some(AddedFile {
                name: "added.txt".into(),
                data: b"added".to_vec(),
            }),
        },
    )
    .unwrap();
    assert_eq!(commit.edits.len(), 2);
    for file in commit.edits[&0].document.files.iter() {
        let decoded = ManifestDocument::decode(&file.path, &file.data).unwrap();
        assert_eq!(decoded.value["slot_count"], 4);
        assert_eq!(decoded.value["groups"][2]["resources"][1]["slot"], 3);
    }
    let archive = save(&archive, &commit);
    let before = entry(&catalog(archive.clone(), &PacketEdits::new()), "ADDED");
    let commit = run(
        archive.clone(),
        PacketEdits::new(),
        ResourceChange {
            before: Some(before),
            after: None,
            replacement: None,
        },
    )
    .unwrap();
    let archive = save(&archive, &commit);
    let catalog = catalog(archive.clone(), &PacketEdits::new());
    assert!(!catalog.rows.iter().any(|r| r.entry.id == "ADDED"));
    assert!(catalog.rows.iter().any(|r| {
        r.state == MappingState::Unlisted
            && r.locations
                .iter()
                .any(|l| l.path.eq_ignore_ascii_case("data/added.txt"))
    }));
    for file in archive.load_packet(0).unwrap().files.iter() {
        assert_eq!(
            ManifestDocument::decode(&file.path, &file.data)
                .unwrap()
                .value["slot_count"],
            4
        );
    }
}

#[test]
fn transparent_child_replacement_overwrites_pixels_and_preserves_neighbors() {
    let archive = crate::edit_fixture::archive();
    let before = entry(&catalog(archive.clone(), &PacketEdits::new()), "LEAF");
    let commit = run(
        archive.clone(),
        PacketEdits::new(),
        ResourceChange {
            before: Some(before.clone()),
            after: Some(before),
            replacement: Some(AddedFile {
                name: "leaf.png".into(),
                data: png(2, 2, [0, 0, 0, 0]),
            }),
        },
    )
    .unwrap();
    assert_eq!(commit.edits.len(), 1);
    assert!(commit.edits.contains_key(&1));
    let archive = save(&archive, &commit);
    let atlas = entry(&catalog(archive.clone(), &PacketEdits::new()), "ATLAS");
    let catalog = catalog(archive.clone(), &PacketEdits::new());
    let row = catalog.rows.iter().find(|r| r.entry == atlas).unwrap();
    let mut reader = ResourceReader::new(archive, PacketEdits::new(), RemovedPackets::new());
    let png = pollster::block_on(reader.png(row)).unwrap();
    let image = image::load_from_memory(&png).unwrap().into_rgba8();
    for y in 0..4 {
        for x in 0..4 {
            assert_eq!(
                image.get_pixel(x, y).0,
                if (1..3).contains(&x) && (1..3).contains(&y) {
                    [0, 0, 0, 0]
                } else {
                    [20, 40, 60, 255]
                }
            );
        }
    }
}

#[test]
fn invalid_edits_are_rejected_without_touching_the_archive() {
    let archive = crate::edit_fixture::archive();
    let original = archive.source_bytes().unwrap();
    let catalog = catalog(archive.clone(), &PacketEdits::new());
    let before = entry(&catalog, "LEAF");
    let mut after = before.clone();
    after.region.as_mut().unwrap().x = 4;
    assert!(
        run(
            archive.clone(),
            PacketEdits::new(),
            ResourceChange {
                before: Some(before.clone()),
                after: Some(after),
                replacement: None
            }
        )
        .err()
        .unwrap()
        .contains("超出父图集")
    );
    assert!(
        run(
            archive.clone(),
            PacketEdits::new(),
            ResourceChange {
                before: Some(before.clone()),
                after: Some(before),
                replacement: Some(AddedFile {
                    name: "wrong.png".into(),
                    data: png(1, 1, [255; 4])
                })
            }
        )
        .err()
        .unwrap()
        .contains("必须保持")
    );
    assert!(
        run(
            archive.clone(),
            PacketEdits::new(),
            ResourceChange {
                before: Some(entry(&catalog, "ATLAS")),
                after: None,
                replacement: None
            }
        )
        .err()
        .unwrap()
        .contains("仍有子图引用")
    );
    assert_eq!(archive.source_bytes().unwrap(), original);
}

#[test]
fn ordinary_content_replacement_does_not_modify_manifests() {
    let archive = crate::edit_fixture::archive();
    let before = entry(&catalog(archive.clone(), &PacketEdits::new()), "CONFIG");
    let commit = run(
        archive.clone(),
        PacketEdits::new(),
        ResourceChange {
            before: Some(before.clone()),
            after: Some(before),
            replacement: Some(AddedFile {
                name: "replacement.txt".into(),
                data: b"replacement".to_vec(),
            }),
        },
    )
    .unwrap();
    assert_eq!(commit.edits.len(), 1);
    assert!(commit.edits.contains_key(&2));
    let archive = save(&archive, &commit);
    assert_eq!(
        archive.load_packet(2).unwrap().files[0].data,
        b"replacement"
    );
}

#[test]
fn embedded_description_and_both_binary_manifests_save_together() {
    let archive = crate::edit_fixture::with_description();
    let before = entry(&catalog(archive.clone(), &PacketEdits::new()), "ATLAS");
    assert_eq!(before.source.lines().count(), 3);
    let mut after = before.clone();
    after.id = "RENAMED".into();
    let commit = run(
        archive.clone(),
        PacketEdits::new(),
        ResourceChange {
            before: Some(before),
            after: Some(after),
            replacement: None,
        },
    )
    .unwrap();
    assert_eq!(commit.updated_manifests, Some(3));
    let saved = save(&archive, &commit);
    let resources = catalog(saved.clone(), &PacketEdits::new());
    assert_eq!(entry(&resources, "LEAF").parent, "RENAMED");
    assert_eq!(entry(&resources, "RENAMED").source.lines().count(), 3);
    let mut reader = Rsb::open(Cursor::new(saved.metadata_bytes().unwrap())).unwrap();
    let description = reader.read_resources_description("").unwrap();
    let atlas = &description.groups["Textures"].subgroups["Textures_768"].resources["RENAMED"];
    assert_eq!(atlas.properties["keep"], "yes");
    assert_eq!(atlas.ptx_info.as_ref().unwrap().aw, "4");
}

#[test]
fn edits_and_reopens_real_international_manifest_when_requested() {
    let Ok(path) = std::env::var("RSB_RESOURCE_REAL_SAMPLE") else {
        return;
    };
    let archive = Arc::new(crate::archive::loader::open_native(path.into()).unwrap());
    let resources = catalog(archive.clone(), &PacketEdits::new());
    let before = entry(&resources, "IMAGE_MAINMENU_BACKGROUND");
    assert_eq!(before.source.lines().count(), 2);
    let mut after = before.clone();
    after.id = "IMAGE_MAINMENU_BACKGROUND_EDIT_TEST".into();
    let commit = run(
        archive.clone(),
        PacketEdits::new(),
        ResourceChange {
            before: Some(before),
            after: Some(after),
            replacement: None,
        },
    )
    .unwrap();
    assert_eq!(commit.updated_manifests, Some(2));
    let saved = save(&archive, &commit);
    let resources = catalog(saved, &PacketEdits::new());
    assert!(
        resources
            .rows
            .iter()
            .any(|r| r.entry.id == "IMAGE_MAINMENU_BACKGROUND_EDIT_TEST"
                && r.state == MappingState::AtlasChild
                && r.entry.source.lines().count() == 2)
    );
    assert!(
        !resources
            .rows
            .iter()
            .any(|r| r.entry.id == "IMAGE_MAINMENU_BACKGROUND")
    );
}

#[test]
fn unlisted_file_can_be_replaced_without_a_logical_id() {
    let archive = crate::edit_fixture::archive();
    let catalog = catalog(archive.clone(), &PacketEdits::new());
    let before = catalog
        .rows
        .iter()
        .find(|r| r.state == MappingState::Unlisted && r.entry.path.ends_with("newton"))
        .unwrap()
        .entry
        .clone();
    assert!(before.id.is_empty());
    let commit = run(
        archive,
        PacketEdits::new(),
        ResourceChange {
            before: Some(before.clone()),
            after: Some(before),
            replacement: Some(AddedFile {
                name: "replacement.newton".into(),
                data: b"raw user content".to_vec(),
            }),
        },
    )
    .unwrap();
    assert_eq!(commit.edits.len(), 1);
    assert!(
        commit.edits[&0]
            .document
            .files
            .iter()
            .any(|f| f.path.ends_with("newton") && f.data == b"raw user content")
    );
}

#[test]
fn a_corrupt_mirror_blocks_definition_edits_without_partial_changes() {
    let archive = crate::edit_fixture::archive();
    let packet = archive.load_packet(0).unwrap();
    let mut files = packet.files.as_ref().clone();
    files
        .iter_mut()
        .find(|f| f.path.ends_with("newton"))
        .unwrap()
        .data = b"invalid".to_vec();
    let rebuilt =
        editing::repack_packet(&packet, packet.record.info.name.clone(), 3, files).unwrap();
    let mut edits = PacketEdits::new();
    editing::record_edit(&mut edits, &packet, rebuilt);
    let before = entry(&catalog(archive.clone(), &edits), "CONFIG");
    let mut after = before.clone();
    after.id = "CHANGED".into();
    let original_rton = edits[&0]
        .document
        .files
        .iter()
        .find(|f| f.path.ends_with("rton"))
        .unwrap()
        .data
        .clone();
    assert!(
        run(
            archive,
            edits.clone(),
            ResourceChange {
                before: Some(before),
                after: Some(after),
                replacement: None
            }
        )
        .err()
        .unwrap()
        .contains("无法安全同步")
    );
    assert_eq!(
        edits[&0]
            .document
            .files
            .iter()
            .find(|f| f.path.ends_with("rton"))
            .unwrap()
            .data,
        original_rton
    );
}
