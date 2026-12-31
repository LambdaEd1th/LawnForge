//! Small, deterministic archive shared by edit/save regression tests.
use rsb_archive::{
    RsbArchiveEdit, RsbHeader, RsbPtxInfo, RsbWriter, RsgPacketAddition, RsgPacketGroup,
    UnpackedFile,
};
use serde_json::{Value, json};
use std::io::Cursor;

pub fn manifest() -> Value {
    json!({"slot_count":3,"groups":[
        {"type":"composite","id":"Textures","subgroups":[{"id":"Textures_768","res":768}]},
        {"type":"simple","id":"Textures_768","parent":"Textures","res":768,"resources":[
            {"type":"Image","slot":0,"id":"ATLAS","path":"atlases/test","atlas":true,"width":4,"height":4},
            {"type":"Image","slot":1,"id":"LEAF","path":"images/leaf","parent":"ATLAS","ax":1,"ay":1,"aw":2,"ah":2,"x":-1,"y":3}
        ]},
        {"type":"simple","id":"Data_Common","resources":[{"type":"File","slot":2,"id":"CONFIG","path":"data/config.txt"}]}
    ]})
}

pub fn file(path: &str, data: Vec<u8>) -> UnpackedFile {
    UnpackedFile {
        path: path.into(),
        data,
        is_part1: false,
        part1_info: None,
    }
}

pub fn bytes() -> Vec<u8> {
    build_fixture(Fixture::Basic)
}

pub fn china_bytes() -> Vec<u8> {
    build_fixture(Fixture::China)
}

enum Fixture {
    Basic,
    China,
    Pam,
    Atlas,
    SplitZip,
}

fn build_fixture(fixture: Fixture) -> Vec<u8> {
    let large_atlas = matches!(fixture, Fixture::Atlas);
    let profile = if matches!(fixture, Fixture::China) {
        rsb_archive::RsgProfile::China
    } else {
        rsb_archive::RsgProfile::Standard
    };
    let header = RsbHeader {
        magic: rsb_archive::RSB_MAGIC,
        version: 4,
        information_section_size: 4096,
        resource_path_section_size: 0,
        resource_path_section_offset: 0,
        rsg_list_length: 0,
        rsg_list_begin_offset: 0,
        rsg_number: 0,
        rsg_info_begin_offset: 0,
        rsg_info_each_length: 204,
        composite_number: 0,
        composite_info_begin_offset: 0,
        composite_info_each_length: 1156,
        composite_list_length: 0,
        composite_list_begin_offset: 0,
        autopool_number: 0,
        autopool_info_begin_offset: 0,
        autopool_info_each_length: 152,
        ptx_number: 0,
        ptx_info_begin_offset: 0,
        ptx_info_each_length: 24,
        part1_begin_offset: 0,
        part2_begin_offset: 0,
        part3_begin_offset: 0,
        information_without_manifest_section_size: 4096,
    };
    let mut source = Cursor::new(vec![0; 4096]);
    RsbWriter::new(&mut source).write_header(&header).unwrap();
    let mut rton = manifest();
    let (width, height, pitch, pixels) = if large_atlas {
        let (width, height) = (3072, 2048);
        let pitch = width * 4 + 16;
        let mut pixels = Vec::with_capacity((pitch * height) as usize);
        for y in 0..height {
            for x in 0..width {
                pixels.extend([
                    (x % 251) as u8,
                    (y % 241) as u8,
                    ((31 * x + 17 * y) % 223) as u8,
                    255,
                ]);
            }
            pixels.extend([0xa5; 16]);
        }
        rton["slot_count"] = json!(4);
        rton["groups"][1]["resources"][0]["width"] = json!(width);
        rton["groups"][1]["resources"][0]["height"] = json!(height);
        rton["groups"][1]["resources"]
            .as_array_mut()
            .unwrap()
            .push(json!({
                "type":"Image", "slot":3, "id":"BUD", "path":"images/bud", "parent":"ATLAS",
                "ax":width - 2, "ay":height - 2, "aw":2, "ah":2,
            }));
        (width, height, pitch, pixels)
    } else {
        (4, 4, 16, [20, 40, 60, 255].repeat(16))
    };
    let mut textures = vec![UnpackedFile {
        path: "atlases/test.ptx".into(),
        data: pixels,
        is_part1: true,
        part1_info: Some(rsb_archive::Part1Extra {
            id: 0,
            width: width as u32,
            height: height as u32,
        }),
    }];
    if matches!(fixture, Fixture::Pam) {
        rton["slot_count"] = json!(4);
        rton["groups"][1]["resources"]
            .as_array_mut()
            .unwrap()
            .push(json!({"type":"PopAnim","slot":3,"id":"SPROUT","path":"animations/sprout"}));
        textures.push(file("animations/sprout.pam", sprout_pam()));
    }
    let mut data_files = vec![file("data/config.txt", b"original config".to_vec())];
    if matches!(fixture, Fixture::SplitZip) {
        // Five definitions of one physical file exercise a real 512 MiB
        // boundary without writing a 640 MiB fixture or changing the cap.
        let path = "split/payload.bin";
        data_files.push(file(path, vec![0x69; 128 * 1024 * 1024]));
        let resources = rton["groups"][2]["resources"].as_array_mut().unwrap();
        resources.extend(
            (0..5).map(|i| json!({"type":"File","slot":3 + i,"id":format!("ZIP_{i}"),"path":path})),
        );
        resources.push(json!({
            "type":"File","slot":8,"id":"ZIP_MISSING","path":"split/missing.bin"
        }));
        rton["slot_count"] = json!(9);
    }
    let newton = serde_json::from_value(rton.clone()).unwrap();
    rton["unknown"] = json!({"keep":true});
    rton["groups"][1]["resources"][1]["custom"] = json!({"not_exposed":"preserve"});
    let packet = |name: &str, files, group: &str, res: &str| RsgPacketAddition {
        name: name.into(),
        version: 4,
        compression_flags: if profile == rsb_archive::RsgProfile::China {
            2
        } else if large_atlas && name == "Textures_768" {
            0
        } else {
            3
        },
        files,
        group: Some(RsgPacketGroup {
            name: group.into(),
            is_composite: name != group,
            category: [res.into(), String::new()],
        }),
    };
    rsb_archive::rebuild_rsb_with_profile(
        source.get_ref(),
        &RsbArchiveEdit {
            added_packets: vec![
                packet(
                    "__MANIFESTGROUP__",
                    vec![
                        file(
                            "properties/resources.rton",
                            serde_rton::to_bytes(&rton).unwrap(),
                        ),
                        file(
                            "properties/resources.newton",
                            newton_manifest::to_bytes(&newton).unwrap(),
                        ),
                    ],
                    "__MANIFESTGROUP__",
                    "0",
                ),
                packet("Textures_768", textures, "Textures", "768"),
                packet("Data_Common", data_files, "Data_Common", "0"),
            ],
            ptx_infos: Some(vec![RsbPtxInfo {
                ptx_index: 0,
                width,
                height,
                pitch,
                format: 0,
                alpha_size: Some(0),
                alpha_format: Some(0),
            }]),
            ..Default::default()
        },
        profile,
    )
    .unwrap()
}

fn sprout_pam() -> Vec<u8> {
    use pam_editor_core::{AddsInfo, FrameInfo, ImageInfo, PamInfo, SpriteInfo, encode_pam_bytes};

    encode_pam_bytes(&PamInfo {
        version: 6,
        frame_rate: 24,
        position: [0.0, 0.0],
        size: [8.0, 8.0],
        image: vec![ImageInfo {
            name: "leaf".into(),
            size: Some([2, 2]),
            transform: vec![1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
        }],
        sprite: Vec::new(),
        main_sprite: Some(SpriteInfo {
            name: Some("sprout".into()),
            frame_rate: Some(24.0),
            work_area: Some([0, 1]),
            frame: vec![FrameInfo {
                append: vec![AddsInfo {
                    index: 0,
                    name: None,
                    resource: 0,
                    sprite: false,
                    additive: false,
                    preload_frame: 0,
                    time_scale: 1.0,
                }],
                ..Default::default()
            }],
        }),
    })
    .unwrap()
}

pub fn archive() -> std::sync::Arc<crate::archive::domain::ArchiveDocument> {
    std::sync::Arc::new(
        crate::archive::loader::open_memory("resource-edit.rsb".into(), bytes()).unwrap(),
    )
}

#[test]
fn write_browser_fixture_when_requested() {
    if let Some(path) = std::env::var_os("RSB_CHINA_FIXTURE_PATH") {
        std::fs::write(path, china_bytes()).unwrap();
    }
    if let Ok(path) = std::env::var("RSB_EDIT_FIXTURE_PATH") {
        std::fs::write(path, bytes()).unwrap();
    }
}

#[test]
fn write_image_worker_fixture_when_requested() {
    if let Some(path) = std::env::var_os("RSB_IMAGE_WORKER_FIXTURE_PATH") {
        std::fs::write(path, build_fixture(Fixture::Atlas)).unwrap();
    }
}

#[test]
fn write_zip_split_fixture_when_requested() {
    if let Some(path) = std::env::var_os("RSB_ZIP_SPLIT_FIXTURE_PATH") {
        std::fs::write(path, build_fixture(Fixture::SplitZip)).unwrap();
    }
}

#[test]
fn write_navigation_fixture_when_requested() {
    let Some(path) = std::env::var_os("RSB_NAVIGATION_FIXTURE_PATH") else {
        return;
    };
    let added_packets = (0..96)
        .map(|i| {
            let name = format!("Nav_Packet_{i:03}");
            let files = if i == 38 {
                (0..128)
                    .map(|index| file(&format!("scroll/item{index:03}.txt"), vec![index]))
                    .chain(std::iter::once(file("scroll/aa_nested/note.txt", vec![1])))
                    .collect()
            } else {
                vec![file(&format!("{name}/note.txt"), vec![i])]
            };
            RsgPacketAddition {
                name: name.clone(),
                version: 4,
                compression_flags: 2,
                group: Some(RsgPacketGroup {
                    name,
                    is_composite: false,
                    category: ["0".into(), String::new()],
                }),
                files,
            }
        })
        .collect();
    let archive = rsb_archive::rebuild_rsb(
        &bytes(),
        &RsbArchiveEdit {
            added_packets,
            ..Default::default()
        },
    )
    .unwrap();
    std::fs::write(path, archive).unwrap();
}

pub fn wide_preview_bytes() -> Vec<u8> {
    let mut infos = archive().ptx_infos.as_ref().clone();
    let (width, height) = (1024, 4);
    infos.push(RsbPtxInfo {
        ptx_index: i32::try_from(infos.len()).unwrap(),
        width,
        height,
        pitch: width * 4,
        format: 0,
        alpha_size: Some(0),
        alpha_format: Some(0),
    });
    rsb_archive::rebuild_rsb(
        &bytes(),
        &RsbArchiveEdit {
            added_packets: vec![RsgPacketAddition {
                name: "Preview_Wide".into(),
                version: 4,
                compression_flags: 3,
                group: Some(RsgPacketGroup {
                    name: "Preview_Wide".into(),
                    is_composite: false,
                    category: ["0".into(), String::new()],
                }),
                files: vec![UnpackedFile {
                    path: "wide.ptx".into(),
                    data: [20, 40, 60, 255].repeat((width * height) as usize),
                    is_part1: true,
                    part1_info: Some(rsb_archive::Part1Extra {
                        id: 0,
                        width: width as u32,
                        height: height as u32,
                    }),
                }],
            }],
            ptx_infos: Some(infos),
            ..Default::default()
        },
    )
    .unwrap()
}

pub fn replacement_packet_bytes() -> Vec<u8> {
    crate::archive::editing::pack_files(
        &[file("packet/new.txt", b"imported packet content".to_vec())],
        4,
        2,
        rsb_archive::RsgProfile::Standard,
    )
    .unwrap()
}

#[test]
fn write_ptx_preview_fixture_when_requested() {
    if let Some(path) = std::env::var_os("RSB_PTX_PREVIEW_FIXTURE_PATH") {
        std::fs::write(path, wide_preview_bytes()).unwrap();
    }
    if let Some(path) = std::env::var_os("RSG_REPLACEMENT_FIXTURE_PATH") {
        std::fs::write(path, replacement_packet_bytes()).unwrap();
    }
}

#[test]
fn write_tool_open_fixture_when_requested() {
    if let Some(path) = std::env::var_os("RSB_TOOL_OPEN_FIXTURE_PATH") {
        std::fs::write(path, build_fixture(Fixture::Pam)).unwrap();
    }
}

#[test]
fn write_patch_fixtures_when_requested() {
    use rsb_archive::{Rsb, RsgPacketEdit};
    use rsb_patch::{ArchiveEncodeOptions, RsbPatch};

    let Some(dir) = std::env::var_os("RSB_PATCH_FIXTURE_DIR") else {
        return;
    };
    let dir = std::path::PathBuf::from(dir);
    let before = bytes();
    let packets = Rsb::open(Cursor::new(&before))
        .unwrap()
        .read_rsg_info()
        .unwrap();
    let index = packets
        .iter()
        .position(|packet| packet.name == "Data_Common")
        .unwrap();
    let after = rsb_archive::rebuild_rsb(
        &before,
        &RsbArchiveEdit {
            packets: vec![RsgPacketEdit {
                packet_index: index,
                original_paths: vec!["data/config.txt".into()],
                name: "Data_Common".into(),
                version: 4,
                compression_flags: 3,
                files: vec![file("data/config.txt", b"changed packet contents".to_vec())],
            }],
            ..Default::default()
        },
    )
    .unwrap();
    let create = |options| {
        RsbPatch::create(&before, &after, options)
            .unwrap()
            .to_bytes()
            .unwrap()
    };
    let stored = create(ArchiveEncodeOptions::stored());
    let raw = create(ArchiveEncodeOptions::raw());
    std::fs::create_dir_all(&dir).unwrap();
    for (name, bytes) in [
        ("before.rsb", before),
        ("after.rsb", after),
        ("after.rsbpatch", stored),
        ("raw.rsbpatch", raw),
    ] {
        std::fs::write(dir.join(name), bytes).unwrap();
    }
}

pub fn with_description() -> std::sync::Arc<crate::archive::domain::ArchiveDocument> {
    use std::io::{Seek, SeekFrom};
    let mut archive = archive().as_ref().clone();
    let mut output = Cursor::new(archive.metadata_bytes().unwrap());
    let mut header = archive.header.clone();
    let ptx = |parent: &str, x: u32, y: u32, size: u32| json!({"imagetype":"0","aflags":"0","x":"0","y":"0","ax":x.to_string(),"ay":y.to_string(),"aw":size.to_string(),"ah":size.to_string(),"rows":"1","cols":"1","parent":parent});
    let description = json!({"groups":{"Textures":{"composite":true,"subgroups":{"Textures_768":{"res":"768","language":"","resources":{
        "ATLAS":{"type":0,"path":"atlases/test","properties":{"keep":"yes"},"ptx_info":ptx("",0,0,4)},
        "LEAF":{"type":0,"path":"images/leaf","properties":{},"ptx_info":ptx("ATLAS",1,1,2)}
    }}}}}});
    let description = serde_json::from_value(description).unwrap();
    output.seek(SeekFrom::End(0)).unwrap();
    RsbWriter::new(&mut output)
        .write_resources_description(&description, &mut header)
        .unwrap();
    header.information_section_size = output.get_ref().len() as u32;
    output.set_position(0);
    RsbWriter::new(&mut output).write_header(&header).unwrap();
    archive.metadata_override = Some(std::sync::Arc::new(output.into_inner()));
    std::sync::Arc::new(archive)
}
