use super::manifest::parse_manifest_json;
use super::*;
use rsb_archive::ResourcesDescription;
use serde_json::{Value, json};
use std::io::Cursor;

fn fixture() -> Value {
    json!({ "groups": [
        { "type": "composite", "id": "Plant", "subgroups": [{"id":"Plant_768", "res":"768"}] },
        { "type":"simple", "id":"Plant_768", "resources":[
            {"type":"Image", "id":"ATLAS", "path":["atlases","plant"], "atlas":true},
            {"type":"Image", "id":"LEAF", "path":"images/leaf", "parent":"ATLAS", "ax":2,"ay":3,"aw":8,"ah":9},
            {"type":"PopAnim", "id":"ANIM", "path":"anim/plant"}
        ]}
    ]})
}
fn file(packet: &str, path: &str) -> ResourceLocation {
    ResourceLocation {
        packet_index: if packet == "Plant_768" { 0 } else { 1 },
        packet_name: packet.into(),
        path: path.into(),
    }
}

#[test]
fn maps_manifest_ids_extensions_and_atlas_children() {
    let manifest = parse_manifest_json("resources.json", fixture()).unwrap();
    let catalog = build_catalog(
        &manifest,
        &[
            file("Plant_768", "ATLASES\\PLANT.PTX"),
            file("Plant_768", "ANIM/PLANT.PAM"),
            file("Other", "extra.txt"),
        ],
    );
    assert_eq!(
        (catalog.mapped, catalog.missing, catalog.unlisted),
        (3, 0, 1)
    );
    let leaf = catalog
        .rows
        .iter()
        .find(|row| row.entry.id == "LEAF")
        .unwrap();
    assert_eq!(leaf.state, MappingState::AtlasChild);
    assert_eq!(leaf.entry.group, "Plant");
    assert_eq!(leaf.entry.resolution, "768");
    assert_eq!(leaf.entry.region.as_ref().unwrap().width, 8);
    assert_eq!(leaf.locations[0].path, "ATLASES\\PLANT.PTX");
}

#[test]
fn respects_subgroup_and_does_not_guess_ambiguous_or_basename_matches() {
    let manifest = parse_manifest_json("resources.json", fixture()).unwrap();
    let catalog = build_catalog(
        &manifest,
        &[
            file("Other", "ATLASES/PLANT.PTX"),
            file("Third", "ATLASES/PLANT.PTX"),
            file("Other", "elsewhere/PLANT.PAM"),
        ],
    );
    assert_eq!(catalog.ambiguous, 2);
    assert_eq!(catalog.missing, 1);
    let catalog = build_catalog(
        &manifest,
        &[
            file("Plant_768", "ATLASES/PLANT.PTX"),
            file("Other", "ATLASES/PLANT.PTX"),
        ],
    );
    assert_eq!(catalog.mapped, 2);
    assert_eq!(catalog.unlisted, 1);
}

#[test]
fn parses_binary_rton_and_rejects_non_manifests() {
    let bytes = serde_rton::to_bytes(&fixture()).unwrap();
    assert_eq!(
        parse_manifest("RESOURCES.RTON", &bytes)
            .unwrap()
            .resources
            .len(),
        3
    );
    assert!(parse_manifest("config.json", br#"{"objects":[]}"#).is_err());
    assert!(parse_manifest("bad.newton", &[255]).is_err());
}

#[test]
fn missing_parent_does_not_fall_back_to_a_fake_independent_sprite_file() {
    let mut manifest = parse_manifest_json("resources.json", fixture()).unwrap();
    manifest.resources.retain(|entry| entry.id == "LEAF");
    let catalog = build_catalog(&manifest, &[file("Plant_768", "IMAGES/LEAF.PNG")]);
    let child = catalog
        .rows
        .iter()
        .find(|row| row.entry.id == "LEAF")
        .unwrap();
    assert_eq!(child.parent_issue, Some(ParentIssue::NotInSubgroup));
    assert_eq!(catalog.groups.get(UNLISTED_GROUP), Some(&1));
    assert_eq!(
        (catalog.mapped, catalog.missing, catalog.unlisted),
        (0, 1, 1)
    );
}

#[test]
fn rton_and_newton_are_complementary_in_both_orders() {
    let mut rton_json = fixture();
    rton_json["groups"][1]["resources"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id":"RTON_ONLY","type":"File","path":"config/rton"}));
    let rton =
        parse_manifest("resources.rton", &serde_rton::to_bytes(&rton_json).unwrap()).unwrap();
    let newton: newton_manifest::ResourceManifest = serde_json::from_value(json!({
        "slot_count": 4,
        "groups":[{"type":"simple","id":"Plant_768","parent":"Plant","res":768,"resources":[
            {"type":"Image","slot":0,"id":"ATLAS","path":"atlases/plant","atlas":true},
            {"type":"Image","slot":1,"id":"LEAF","path":"images/leaf","parent":"ATLAS"},
            {"type":"File","slot":2,"id":"NEWTON_ONLY","path":"config/newton"},
            {"type":"Image","slot":3,"id":"NEWTON_CHILD","path":"images/newton","parent":"ATLAS","aw":8,"ah":9}
        ]}]
    })).unwrap();
    let newton = parse_manifest(
        "resources.newton",
        &newton_manifest::to_bytes(&newton).unwrap(),
    )
    .unwrap();
    let mut forward = rton.clone();
    forward.merge(newton.clone());
    let mut reverse = newton.clone();
    reverse.merge(rton);
    forward.resources.sort_by_key(entry_key);
    reverse.resources.sort_by_key(entry_key);
    assert_eq!(forward.resources, reverse.resources);
    assert_eq!(forward.resources.len(), 6);
    assert!(
        forward
            .resources
            .iter()
            .any(|entry| entry.id == "RTON_ONLY")
    );
    assert!(
        forward
            .resources
            .iter()
            .any(|entry| entry.id == "NEWTON_ONLY")
    );
    let leaf = forward
        .resources
        .iter()
        .find(|entry| entry.id == "LEAF")
        .unwrap();
    assert_eq!(
        leaf.region.as_ref().unwrap().x,
        2,
        "sparse NEWTON must not erase RTON crop metadata"
    );
    assert!(leaf.source.contains("resources.rton") && leaf.source.contains("resources.newton"));
    let child = forward
        .resources
        .iter()
        .find(|entry| entry.id == "NEWTON_CHILD")
        .unwrap();
    assert_eq!(
        child.region,
        Some(AtlasRegion {
            x: 0,
            y: 0,
            width: 8,
            height: 9
        })
    );
    forward.merge(newton);
    assert_eq!(
        forward.resources.len(),
        6,
        "repeated scans/imports are idempotent"
    );
    let catalog = build_catalog(&forward, &[file("Plant_768", "ATLASES/PLANT.PTX")]);
    assert_eq!(
        catalog
            .rows
            .iter()
            .find(|row| row.entry.id == "NEWTON_CHILD")
            .unwrap()
            .state,
        MappingState::AtlasChild
    );
}

#[test]
fn conflicting_definitions_are_preserved_and_parent_paths_are_resolved() {
    let mut first = parse_manifest_json("resources.rton", fixture()).unwrap();
    let mut second = parse_manifest_json("resources.newton", fixture()).unwrap();
    second
        .resources
        .iter_mut()
        .find(|entry| entry.id == "ATLAS")
        .unwrap()
        .path = "atlases/other".into();
    first.merge(second.clone());
    assert_eq!(first.resources.len(), 4);
    assert!(!first.warnings.is_empty());
    let catalog = build_catalog(&first, &[file("Plant_768", "ATLASES/PLANT.PTX")]);
    assert_eq!(
        catalog
            .rows
            .iter()
            .find(|row| row.entry.id == "LEAF")
            .unwrap()
            .state,
        MappingState::AtlasChild
    );
    let catalog = build_catalog(
        &first,
        &[
            file("Plant_768", "ATLASES/PLANT.PTX"),
            file("Plant_768", "ATLASES/OTHER.PTX"),
        ],
    );
    assert_eq!(
        catalog
            .rows
            .iter()
            .find(|row| row.entry.id == "LEAF")
            .unwrap()
            .state,
        MappingState::Ambiguous
    );
    first.merge(second);
    assert_eq!(first.resources.len(), 4);
}

#[test]
fn absent_zero_crop_coordinates_are_valid_but_invalid_explicit_values_are_not() {
    let data = parse_manifest_json(
        "resources.json",
        json!({"groups":[{"id":"Images","resources":[
            {"id":"ZERO","type":"Image","parent":"ATLAS","aw":10,"ah":20},
            {"id":"BAD","type":"Image","parent":"ATLAS","ax":-1,"aw":10,"ah":20},
            {"id":"MISSING_SIZE","type":"Image","parent":"ATLAS"}
        ]}]}),
    )
    .unwrap();
    assert_eq!(
        data.resources[0].region,
        Some(AtlasRegion {
            x: 0,
            y: 0,
            width: 10,
            height: 20
        })
    );
    assert!(data.resources[1].region.is_none());
    assert!(data.resources[2].region.is_none());
}

#[test]
fn manifest_merge_preserves_resolution_variants() {
    let mut first = parse_manifest_json("first", fixture()).unwrap();
    let mut second = first.clone();
    for entry in &mut second.resources {
        entry.subgroup = "Plant_1536".into();
        entry.resolution = "1536".into();
    }
    first.merge(second.clone());
    assert_eq!(first.resources.len(), 6);
    first.merge(second);
    assert_eq!(first.resources.len(), 6);
}

#[test]
fn program_resources_are_not_missing_files() {
    let data = parse_manifest_json("resources.json", json!({"groups":[{"id":"Common","resources":[{"id":"DUMMY","type":"Image","path":["!program"]}]}]})).unwrap();
    let catalog = build_catalog(&data, &[]);
    assert_eq!((catalog.program, catalog.missing), (1, 0));
}

#[test]
fn physical_index_uses_pool_ids_and_reflects_pending_edits_and_removals() {
    use crate::archive::domain::{ArchiveChannelOrderMode, PacketDocument, PacketRecord};
    use crate::archive::editing::EditedPacket;
    use crate::archive::loader::ArchiveSource;
    use rsb_archive::{FileListInfo, RsbHeader, RsgInfo, UnpackedFile};
    let record = PacketRecord {
        index: 0,
        header: None,
        error: None,
        info: RsgInfo {
            name: "Group".into(),
            rsg_offset: 0,
            rsg_length: 0,
            pool_index: 42,
            ptx_number: 0,
            ptx_before_number: 0,
            packet_head_info: None,
        },
    };
    let archive = ArchiveDocument {
        display_name: "test".into(),
        rsg_profile: Default::default(),
        profile_ambiguous: false,
        byte_len: 0,
        header: RsbHeader::default(),
        resource_count: 1,
        file_index: Arc::new(vec![FileListInfo {
            name_path: "old.pam".into(),
            pool_index: 42,
        }]),
        packets: Arc::new(vec![record.clone()]),
        ptx_infos: Arc::new(Vec::new()),
        warnings: Arc::new(Vec::new()),
        channel_order_mode: ArchiveChannelOrderMode::Auto,
        ios_source: false,
        source: ArchiveSource::Memory(Arc::new(Vec::new())),
        metadata_override: None,
        original_names: Default::default(),
    };
    assert_eq!(
        physical_files(&archive, &PacketEdits::new(), &RemovedPackets::new())[0].packet_index,
        0
    );
    let document = PacketDocument::new(
        record,
        Vec::new(),
        vec![UnpackedFile {
            path: "new.pam".into(),
            data: vec![1],
            is_part1: false,
            part1_info: None,
        }],
    );
    let edits = BTreeMap::from([(
        0,
        EditedPacket {
            original_paths: Arc::new(vec!["old.pam".into()]),
            document: Arc::new(document),
        },
    )]);
    let files = physical_files(&archive, &edits, &RemovedPackets::new());
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].path, "new.pam");
    assert!(physical_files(&archive, &edits, &BTreeSet::from([0])).is_empty());
}

#[test]
fn reads_v3_embedded_descriptions_with_zero_based_image_type() {
    use rsb_archive::{RSB_MAGIC, RsbHeader, RsbWriter};
    use std::io::{Seek, SeekFrom};
    let description: ResourcesDescription = serde_json::from_value(json!({"groups":{
        "Plant":{"composite":true,"subgroups":{"Plant_768":{"res":"768","language":"enUS","resources":{
            "ATLAS":{"type":0,"path":"atlases/plant","properties":{},"ptx_info":{"imagetype":"0","aflags":"0","x":"0","y":"0","ax":"0","ay":"0","aw":"16","ah":"16","rows":"1","cols":"1","parent":""}},
            "ANIM":{"type":3,"path":"anim/plant","properties":{}},
            "LEAF":{"type":0,"path":"images/leaf","properties":{},"ptx_info":{"imagetype":"0","aflags":"0","x":"0","y":"0","ax":"1","ay":"2","aw":"3","ah":"4","rows":"1","cols":"1","parent":"ATLAS"}}
        }}}}
    }})).unwrap();
    let mut header = RsbHeader {
        magic: RSB_MAGIC,
        version: 3,
        ptx_info_each_length: 16,
        ..Default::default()
    };
    let mut bytes = Cursor::new(vec![0; 0x100]);
    bytes.seek(SeekFrom::Start(0x100)).unwrap();
    RsbWriter::new(&mut bytes)
        .write_resources_description(&description, &mut header)
        .unwrap();
    header.information_section_size = bytes.position() as u32;
    bytes.seek(SeekFrom::Start(0)).unwrap();
    RsbWriter::new(&mut bytes).write_header(&header).unwrap();
    let archive = crate::archive::loader::open_memory("v3.rsb".into(), bytes.into_inner()).unwrap();
    let data = embedded_manifest(&archive).unwrap();
    assert_eq!(data.resources.len(), 3);
    let catalog = build_catalog(
        &data,
        &[
            file("Plant_768", "ATLASES/PLANT.PTX"),
            file("Plant_768", "ANIM/PLANT.PAM"),
        ],
    );
    assert_eq!(catalog.mapped, 3);
    let leaf = catalog
        .rows
        .iter()
        .find(|row| row.entry.id == "LEAF")
        .unwrap();
    assert_eq!(leaf.state, MappingState::AtlasChild);
    assert_eq!(leaf.entry.region.as_ref().unwrap().width, 3);
    assert_eq!(
        catalog
            .rows
            .iter()
            .find(|row| row.entry.id == "ATLAS")
            .unwrap()
            .entry
            .kind,
        "Image"
    );
    assert!(catalog.rows.iter().all(|row| row.entry.language == "enUS"));
}

#[test]
fn reads_newton_binary_manifests() {
    use newton_manifest::{Resource, ResourceGroup, ResourceManifest, ResourceType, SimpleGroup};
    let manifest = ResourceManifest {
        slot_count: 1,
        groups: vec![ResourceGroup::Simple(SimpleGroup {
            id: "Plant_768".into(),
            resolution: Some(768),
            parent: None,
            resources: vec![Resource {
                resource_type: ResourceType::PopAnim,
                slot: 0,
                id: "ANIM".into(),
                path: "anim/plant".into(),
                width: None,
                height: None,
                x: None,
                y: None,
                ax: None,
                ay: None,
                aw: None,
                ah: None,
                cols: None,
                rows: None,
                atlas: false,
                parent: None,
            }],
        })],
    };
    let bytes = newton_manifest::to_bytes(&manifest).unwrap();
    let data = parse_manifest("RESOURCES.NEWTON", &bytes).unwrap();
    let catalog = build_catalog(&data, &[file("Plant_768", "ANIM/PLANT.PAM")]);
    assert_eq!(catalog.mapped, 1);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn maps_resources_from_a_real_rsb_when_available() -> Result<(), String> {
    let path = std::env::var_os("RSB_RESOURCE_REAL_SAMPLE")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../../../pvz2/com.popcap.ios.PvZ2.app/main.rsb")
        });
    if !path.exists() {
        eprintln!("skipping resource explorer real sample test");
        return Ok(());
    }
    let archive = crate::archive::loader::open_native(path)?;
    let files = physical_files(&archive, &PacketEdits::new(), &RemovedPackets::new());
    let mut data = embedded_manifest(&archive)?;
    let packets = files
        .iter()
        .filter(|file| is_manifest_path(&file.path))
        .map(|file| file.packet_index)
        .collect::<BTreeSet<_>>();
    for index in packets {
        let packet = archive.load_packet(index)?;
        for file in packet
            .files
            .iter()
            .filter(|file| is_manifest_path(&file.path))
        {
            let incoming = parse_manifest(&file.path, &file.data)?;
            if std::env::var_os("RSB_TRACE_MANIFESTS").is_some() {
                let previous = data
                    .resources
                    .iter()
                    .map(|entry| (entry_key(entry), entry))
                    .collect::<HashMap<_, _>>();
                let overlap = incoming
                    .resources
                    .iter()
                    .filter(|entry| previous.contains_key(&entry_key(entry)))
                    .count();
                let differences = incoming
                    .resources
                    .iter()
                    .filter_map(|entry| {
                        let old = previous.get(&entry_key(entry))?;
                        (normalize_path(&old.path) != normalize_path(&entry.path)
                            || old.region != entry.region
                            || old.parent != entry.parent
                            || old.kind != entry.kind)
                            .then_some((old, entry))
                    })
                    .collect::<Vec<_>>();
                eprintln!(
                    "manifest {}: {} entries, {} overlapping IDs, {} changed definitions",
                    file.path,
                    incoming.resources.len(),
                    overlap,
                    differences.len()
                );
                for (old, next) in differences.iter().take(8) {
                    eprintln!("manifest conflict: {old:?} -> {next:?}");
                }
            }
            data.merge(incoming);
        }
    }
    let catalog = build_catalog(&data, &files);
    eprintln!(
        "real RSB v{}: files={}, resources={}, mapped={}, missing={}, ambiguous={}, unlisted={}, program={}",
        archive.header.version,
        files.len(),
        data.resources.len(),
        catalog.mapped,
        catalog.missing,
        catalog.ambiguous,
        catalog.unlisted,
        catalog.program
    );
    for row in catalog
        .rows
        .iter()
        .filter(|row| row.state == MappingState::Missing)
        .take(8)
    {
        eprintln!(
            "unmapped: {} {} {} ({})",
            row.entry.id, row.entry.kind, row.entry.path, row.entry.subgroup
        );
    }
    assert!(data.resources.len() > 100);
    assert!(catalog.mapped > 100);
    assert!(
        catalog
            .rows
            .iter()
            .any(|row| row.state == MappingState::AtlasChild)
    );
    let tree = crate::resources::browser::DirectoryIndex::build(&catalog);
    assert_eq!(tree.directories[""].resources, catalog.rows.len());
    let root_items = tree.items(&catalog, "", Default::default());
    assert_eq!(
        root_items.iter().map(|item| item.count).sum::<usize>(),
        catalog.rows.len()
    );
    // Sample real folders, including duplicate-path resolution variants.
    for path in tree.directories.keys().take(16) {
        let leaves = tree
            .items(&catalog, path, Default::default())
            .iter()
            .filter(|item| {
                matches!(
                    item.target,
                    crate::resources::browser::BrowserTarget::Resource(_)
                )
            })
            .count();
        assert_eq!(
            leaves,
            tree.paths
                .iter()
                .filter(|entry| entry.folder == *path)
                .count()
        );
    }
    Ok(())
}
