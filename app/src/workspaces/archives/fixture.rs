use std::{fs, path::PathBuf};

use dzip::{ArchiveBuilder, Compression, EntryOptions, MemoryVolumeSink, PackOptions};
use pak_archive::{
    EncodeOptions, PakArchive, PakCompression, PakEntry, PakFormat, ZipCompression,
    ZipEntryMetadata,
};

use super::model::{Document, Selection, Target};

fn flat() -> PakArchive {
    let config = serde_json::json!({"test": "PAK → RTON", "value": 42});
    PakArchive::new(
        EncodeOptions {
            format: PakFormat::pc(PakCompression::None),
            ..Default::default()
        },
        vec![
            PakEntry::new("assets/config.txt", b"original config".to_vec())
                .with_popcap_time(116_444_736_000_000_000),
            PakEntry::new("assets/sample.rton", serde_rton::to_bytes(&config).unwrap()),
            PakEntry::new("assets_extra/keep.txt", b"separate directory".to_vec()),
        ],
    )
    .unwrap()
}

fn tv() -> PakArchive {
    let mut meta = ZipEntryMetadata::new(ZipCompression::Stored);
    meta.set_comment("keep this entry comment");
    meta.set_unix_mode(Some(0o644));
    let mut archive = PakArchive::new(
        EncodeOptions {
            format: PakFormat::TvZip {
                compression: ZipCompression::Stored,
            },
            ..Default::default()
        },
        vec![
            PakEntry::directory("empty"),
            PakEntry::new("stored.txt", b"TV metadata".to_vec())
                .with_zip_metadata(Some((43_219, 0)), meta),
        ],
    )
    .unwrap();
    archive
        .set_zip_comment(b"keep the archive comment".to_vec())
        .unwrap();
    archive
}

fn dz(volumes: &[&str]) -> Vec<Vec<u8>> {
    let mut builder = ArchiveBuilder::with_options(PackOptions {
        volume_names: volumes.iter().copied().map(String::from).collect(),
        ..Default::default()
    });
    builder
        .add_bytes(
            "scene/local.txt",
            b"base volume".to_vec(),
            EntryOptions::new().compression(Compression::Copy),
        )
        .unwrap();
    builder
        .add_bytes(
            "scene/extra.txt",
            b"auxiliary volume".to_vec(),
            EntryOptions::new()
                .compression(Compression::Zlib)
                .volume((volumes.len() - 1) as u16),
        )
        .unwrap();
    let mut sink = MemoryVolumeSink::default();
    assert_eq!(
        builder.write_to_sink(&mut sink).unwrap().volumes,
        volumes.len()
    );
    (0..volumes.len())
        .map(|id| sink.volume(id as u16).unwrap().to_vec())
        .collect()
}

#[test]
fn write_archive_fixtures_when_requested() {
    let Some(dir) = std::env::var_os("NSH_ARCHIVE_FIXTURE_DIR").map(PathBuf::from) else {
        return;
    };
    fs::create_dir_all(&dir).unwrap();
    let flat = pak_archive::to_bytes(&flat()).unwrap();
    fs::write(dir.join("sample.pak"), &flat).unwrap();
    fs::write(
        dir.join("tvsample.zip"),
        pak_archive::to_bytes(&tv()).unwrap(),
    )
    .unwrap();
    let names = ["split.dz", "split.001"];
    for (name, bytes) in names.into_iter().zip(dz(&names)) {
        fs::write(dir.join(name), bytes).unwrap();
    }
    if let Some(base) = std::env::var_os("NSH_ARCHIVE_RSB_BASE") {
        use crypt_data_tool::model::CryptTab;
        use rsb_archive::{RsbArchiveEdit, RsgPacketAddition, RsgPacketGroup, UnpackedFile};
        use rsb_patch_worker::{CreateRequest, PatchMode};
        use smf_worker::{HeaderVariant, RebuildRequest};

        let base = fs::read(base).unwrap();
        let file = |path: &str, data| UnpackedFile {
            path: path.into(),
            data,
            is_part1: false,
            part1_info: None,
        };
        let rebuild = |name: &str, files| {
            rsb_archive::rebuild_rsb(
                &base,
                &RsbArchiveEdit {
                    added_packets: vec![RsgPacketAddition {
                        name: name.into(),
                        version: 4,
                        compression_flags: 3,
                        files,
                        group: Some(RsgPacketGroup {
                            name: name.into(),
                            is_composite: false,
                            category: ["0".into(), String::new()],
                        }),
                    }],
                    ..Default::default()
                },
            )
            .unwrap()
        };

        let nested = rebuild(
            "Nested_Common",
            vec![
                file("nested/nested-example.pak", flat),
                file(
                    "nested/nested-example.dz",
                    dz(&["nested-example.dz"]).pop().unwrap(),
                ),
            ],
        );
        fs::write(dir.join("nested.rsb"), nested).unwrap();

        let patched = rebuild(
            "Patch_Fixture_Common",
            vec![file(
                "data/new-entry.txt",
                b"nested patch target\n".to_vec(),
            )],
        );
        let patch = rsb_patch_worker::create(CreateRequest {
            before_name: "nested-inner.rsb".into(),
            before: base.clone(),
            after_name: "nested-patch-target.rsb".into(),
            after: patched,
            mode: PatchMode::Stored,
        })
        .unwrap()
        .data;
        let smf = smf_worker::rebuild(RebuildRequest {
            payload: b"nested SMF payload\n".to_vec(),
            variant: HeaderVariant::Extended64,
            compression_level: 6,
        })
        .unwrap()
        .encoded;
        let crypt = CryptTab::new(
            0,
            "nested-secret".into(),
            b"nested Crypt-Data fixture\n".repeat(12),
        );
        let crypt = pollster::block_on(crypt.transform()).unwrap();
        assert!(
            crypt.starts_with(b"CRYPT_RES\n\0"),
            "fixture must be wrapped"
        );

        fs::write(dir.join("nested-inner.rsb"), &base).unwrap();
        fs::write(dir.join("nested-change.rsbp"), &patch).unwrap();
        let handoffs = rebuild(
            "Nested_Handoffs_Common",
            vec![
                file("nested/nested-inner.rsb", base.clone()),
                file("nested/nested-change.rsbp", patch),
                file("nested/nested-payload.txt.smf", smf.clone()),
                file("nested/nested-payload.bin", smf),
                file("nested/nested-secret.txt.cdat", crypt),
            ],
        );
        fs::write(dir.join("nested-handoffs.rsb"), handoffs).unwrap();
    }
}

#[test]
fn write_audio_fixtures_when_requested() {
    use bnk_archive::{
        BankChunk, BankHeader, BankVersion, Event, HierarchyBody, HierarchyKind, HierarchyObject,
        MediaIndexEntry, SoundBank,
    };
    use std::io::Cursor;
    use wem_audio_worker::{ConvertRequest, ExportTarget};

    let Some(dir) = std::env::var_os("NSH_AUDIO_FIXTURE_DIR").map(PathBuf::from) else {
        return;
    };
    fs::create_dir_all(&dir).unwrap();
    let mut wav = Vec::new();
    let mut writer = hound::WavWriter::new(
        Cursor::new(&mut wav),
        hound::WavSpec {
            channels: 1,
            sample_rate: 16_000,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        },
    )
    .unwrap();
    for frame in 0..16_000 {
        writer
            .write_sample(if frame % 40 < 20 {
                1_800_i16
            } else {
                -1_800_i16
            })
            .unwrap();
    }
    writer.finalize().unwrap();
    fs::write(dir.join("fixture.wav"), &wav).unwrap();
    let wire = wem_audio_worker::convert(ConvertRequest {
        name: "fixture.wav".into(),
        data: wav,
        target: ExportTarget::PcmWem,
    })
    .unwrap()
    .data;
    let bank = SoundBank {
        header: BankHeader {
            version: BankVersion::V140,
            id: 7,
            language: 2,
            header_expand: vec![11, 10, 3, 0],
        },
        chunks: vec![
            BankChunk::MediaIndex(vec![MediaIndexEntry {
                id: 99,
                offset: 0,
                size: wire.len() as u32,
            }]),
            BankChunk::MediaData(wire.clone()),
            BankChunk::Hierarchy(vec![HierarchyObject {
                kind: HierarchyKind::Event,
                type_code: 4,
                id: 42,
                body: HierarchyBody::Event(Event { actions: vec![800] }),
            }]),
        ],
    };
    bank.validate_twinning_compatibility().unwrap();
    let bank = bnk_archive::to_bytes(&bank).unwrap();
    fs::write(dir.join("fixture.bnk"), &bank).unwrap();
    let pak = PakArchive::new(
        EncodeOptions::default(),
        vec![PakEntry::new("pak-audio.wem", wire.clone())],
    )
    .unwrap();
    fs::write(dir.join("audio.pak"), pak_archive::to_bytes(&pak).unwrap()).unwrap();
    if let Some(base) = std::env::var_os("NSH_ARCHIVE_RSB_BASE") {
        use rsb_archive::{RsbArchiveEdit, RsgPacketAddition, RsgPacketGroup, UnpackedFile};
        let file = |path: &str, data| UnpackedFile {
            path: path.into(),
            data,
            is_part1: false,
            part1_info: None,
        };
        let nested = rsb_archive::rebuild_rsb(
            &fs::read(base).unwrap(),
            &RsbArchiveEdit {
                added_packets: vec![RsgPacketAddition {
                    name: "Audio_Common".into(),
                    version: 4,
                    compression_flags: 3,
                    files: vec![
                        file("audio/rsb-audio.wem", wire),
                        file("audio/rsb-bank.bnk", bank),
                    ],
                    group: Some(RsgPacketGroup {
                        name: "Audio_Common".into(),
                        is_composite: false,
                        category: ["0".into(), String::new()],
                    }),
                }],
                ..Default::default()
            },
        )
        .unwrap();
        fs::write(dir.join("audio.rsb"), nested).unwrap();
    }
}

#[test]
fn write_newton_fixtures_when_requested() {
    let Some(dir) = std::env::var_os("NSH_NEWTON_FIXTURE_DIR").map(PathBuf::from) else {
        return;
    };
    fs::create_dir_all(&dir).unwrap();
    let manifest: newton_manifest::ResourceManifest = serde_json::from_value(serde_json::json!({
        "slot_count": 1,
        "groups": [{
            "type": "simple",
            "id": "FIXTURE_COMMON",
            "resources": [{"type": "File", "slot": 0, "id": "FIXTURE_FILE", "path": "assets/file.txt"}],
        }],
    }))
    .unwrap();
    let bytes = newton_manifest::to_bytes(&manifest).unwrap();
    fs::write(dir.join("fixture.NEWTON"), &bytes).unwrap();
    let archive = PakArchive::new(
        EncodeOptions::default(),
        vec![PakEntry::new("PAK_RESOURCES.NEWTON", bytes.clone())],
    )
    .unwrap();
    fs::write(
        dir.join("newton.pak"),
        pak_archive::to_bytes(&archive).unwrap(),
    )
    .unwrap();
    if let Some(base) = std::env::var_os("NSH_ARCHIVE_RSB_BASE") {
        use rsb_archive::{RsbArchiveEdit, RsgPacketAddition, RsgPacketGroup, UnpackedFile};
        let rebuilt = rsb_archive::rebuild_rsb(
            &fs::read(base).unwrap(),
            &RsbArchiveEdit {
                added_packets: vec![RsgPacketAddition {
                    name: "Manifest_Newton_Common".into(),
                    version: 4,
                    compression_flags: 3,
                    files: vec![UnpackedFile {
                        path: "RSB_RESOURCES.NEWTON".into(),
                        data: bytes,
                        is_part1: false,
                        part1_info: None,
                    }],
                    group: Some(RsgPacketGroup {
                        name: "Manifest_Newton_Common".into(),
                        is_composite: false,
                        category: ["0".into(), String::new()],
                    }),
                }],
                ..Default::default()
            },
        )
        .unwrap();
        fs::write(dir.join("newton.rsb"), rebuilt).unwrap();
    }
}

#[test]
fn write_animation_fixtures_when_requested() {
    use particle_tool::model::ParticleDocument;
    use reanim_codec::{ReanimTransform, ReanimVersion};

    let Some(dir) = std::env::var_os("NSH_ANIMATION_FIXTURE_DIR").map(PathBuf::from) else {
        return;
    };
    fs::create_dir_all(&dir).unwrap();
    let particle = ParticleDocument::blank_particle()
        .parse_edit("<Emitter><Name>ArchiveSnow</Name><SpawnRate>12</SpawnRate></Emitter>")
        .unwrap();
    let trail = ParticleDocument::blank_trail()
        .parse_edit("<MaxPoints>42</MaxPoints><WidthOverLength>1</WidthOverLength>")
        .unwrap();
    let mut reanim = reanim_tool::model::blank_animation();
    reanim.fps = 24.0;
    reanim.tracks[0].name = "Archive Track".into();
    reanim.tracks[0].transforms[0] = ReanimTransform {
        x: Some(-7.0),
        i: Some("IMAGE_REANIM_LEAF".into()),
        ..Default::default()
    };
    let files = [
        ("Snow.particle.compiled", particle.encode().unwrap()),
        ("Smoke.trail.compiled", trail.encode().unwrap()),
        (
            "Walk.reanim.compiled",
            reanim_codec::encode(&reanim, ReanimVersion::Phone64).unwrap(),
        ),
    ];
    for (name, data) in &files {
        fs::write(dir.join(name), data).unwrap();
    }
    let pak = PakArchive::new(
        EncodeOptions::default(),
        files
            .iter()
            .map(|(name, data)| PakEntry::new(*name, data.clone()))
            .collect(),
    )
    .unwrap();
    fs::write(
        dir.join("animation.pak"),
        pak_archive::to_bytes(&pak).unwrap(),
    )
    .unwrap();
    if let Some(base) = std::env::var_os("NSH_ARCHIVE_RSB_BASE") {
        use rsb_archive::{RsbArchiveEdit, RsgPacketAddition, RsgPacketGroup, UnpackedFile};
        let name = "Animation_Fixtures_Common";
        let rebuilt = rsb_archive::rebuild_rsb(
            &fs::read(base).unwrap(),
            &RsbArchiveEdit {
                added_packets: vec![RsgPacketAddition {
                    name: name.into(),
                    version: 4,
                    compression_flags: 3,
                    files: files
                        .into_iter()
                        .map(|(path, data)| UnpackedFile {
                            path: path.into(),
                            data,
                            is_part1: false,
                            part1_info: None,
                        })
                        .collect(),
                    group: Some(RsgPacketGroup {
                        name: name.into(),
                        is_composite: false,
                        category: ["0".into(), String::new()],
                    }),
                }],
                ..Default::default()
            },
        )
        .unwrap();
        fs::write(dir.join("animation.rsb"), rebuilt).unwrap();
    }
}

#[test]
fn xfl_directory_roundtrip_and_no_overwrite() {
    use reanim_tool::model::{blank_animation, export_xfl_folder};
    let root = tempfile::tempdir().unwrap();
    let mut animation = blank_animation();
    animation.fps = 24.0;
    animation.tracks[0].name = "Walk".into();
    animation.tracks[0].transforms[0].i = Some("IMAGE_REANIM_LEAF".into());
    animation.tracks[0].transforms[0].x = Some(-7.0);
    let existing = root.path().join("walk-xfl");
    fs::create_dir(&existing).unwrap();
    fs::write(existing.join("DOMDocument.xml"), "keep my project").unwrap();

    let output = export_xfl_folder(root.path(), "walk-xfl", &animation).unwrap();
    assert_eq!(output.file_name().unwrap(), "walk-xfl-2");
    assert!(output.join("library/leaf.xml").is_file());
    let reopened = reanim_codec::decode_xfl(&output).unwrap();
    assert_eq!(reopened.fps, 24.0);
    assert_eq!(reopened.tracks[0].name, "Walk");
    assert_eq!(reopened.tracks[0].transforms[0].x, Some(-7.0));
    assert_eq!(
        fs::read_to_string(existing.join("DOMDocument.xml")).unwrap(),
        "keep my project"
    );
    for invalid in ["../escape", "IMAGE_REANIM_AUX", "nested\\image"] {
        animation.tracks[0].transforms[0].i = Some(invalid.into());
        assert!(export_xfl_folder(root.path(), "invalid-xfl", &animation).is_err());
        assert!(!root.path().join("invalid-xfl").exists());
    }
}

#[test]
fn directory_edits_leave_similar_prefixes_alone() {
    let mut model = Document::pak("sample.pak".into(), flat());
    let renamed = model
        .rename(&Target::Directory("assets".into()), "changed")
        .unwrap();
    assert_eq!(renamed, Target::Directory("changed".into()));
    assert!(model.catalog.directories.contains("assets_extra"));
    assert_eq!(model.catalog.entries_in("changed"), 2);
    assert!(model.dirty);
    model.delete(&Selection::one(renamed)).unwrap();
    assert_eq!(model.catalog.entries.len(), 1);
    assert_eq!(model.catalog.entries[0].path, "assets_extra/keep.txt");
}

#[test]
fn lossless_pak_model_protects_zip_specific_metadata() {
    let mut model = Document::pak("tvsample.zip".into(), tv());
    let result = model.pak_options(EncodeOptions {
        format: PakFormat::plain(PakCompression::None),
        ..Default::default()
    });
    assert!(result.is_err());
    assert!(!model.dirty);
    assert_eq!(model.format(), "TV ZIP · Stored");
}

#[test]
fn dzip_session_is_released_after_the_last_document_is_dropped() {
    use dzip_tool::processing;
    use lawnforge_handoff::ToolFile;

    let input = crate::platform::files::Input::Extracted(ToolFile::new(
        "test.dz",
        dz(&["test.dz"]).pop().unwrap(),
    ));
    let doc = pollster::block_on(super::io::open_dzip(vec![input])).unwrap();
    let super::model::Data::Dzip(draft) = &doc.data else {
        panic!("expected DZip");
    };
    let read = draft.materialize(&[0]);
    let snapshot = doc.clone();
    drop(doc);
    assert!(pollster::block_on(processing::materialize_entries(read.clone())).is_ok());
    drop(snapshot);
    assert!(
        pollster::block_on(processing::materialize_entries(read))
            .unwrap_err()
            .contains("已失效")
    );
}

#[test]
fn shift_selection_follows_the_original_entry_after_sorting() {
    use super::model::Scope;
    let doc = Document::pak("sample.pak".into(), flat());
    let mut rows = doc.catalog.rows("", "", Default::default(), Scope::Files);
    let mut selection = Selection::default();
    selection.select(&rows, 0, false, false);
    rows.reverse();
    selection.select(&rows, 1, false, true);
    assert_eq!(selection.targets.len(), 2);
    assert!(selection.targets.contains(&rows[2].target));
    assert!(selection.targets.contains(&rows[1].target));
    selection.select(&rows, 0, true, true);
    assert_eq!(selection.targets.len(), 3);
    assert!(!selection.press(&rows, 0, 1, true, false));
    assert!(!selection.press(&rows, 0, 2, true, false));
    assert!(!selection.press(&rows, 0, 3, false, false));
    assert_eq!(selection.only(), Some(&rows[0].target));
}

#[test]
fn directory_and_file_selection_expands_once_in_storage_order() {
    use super::model::{Data, Scope};
    let mut archive = tv();
    archive
        .push_entry(PakEntry::new("empty/leaf.txt", vec![2]))
        .unwrap();
    archive
        .push_entry(PakEntry::new("empty/dir/tile.png", vec![3]))
        .unwrap();
    archive
        .push_entry(PakEntry::new("empty_extra/keep.txt", vec![4]))
        .unwrap();
    let mut doc = Document::pak("tv.zip".into(), archive);
    let matches = doc
        .catalog
        .rows("", "empty", Default::default(), Scope::Directory);
    assert_eq!(matches[0].target, Target::Directory("empty".into()));
    let mut picked = Selection::one(matches[0].target.clone());
    picked.targets.insert(Target::Entry(2));
    picked.targets.insert(Target::Directory("empty/dir".into()));
    assert_eq!(doc.catalog.selected_indices(&picked), [0, 2, 3]);
    assert!(doc.delete(&Selection::default()).is_err());
    assert!(!doc.dirty);
    doc.delete(&picked).unwrap();
    let Data::Pak(archive) = &doc.data else {
        unreachable!()
    };
    assert_eq!(archive.zip_comment(), b"keep the archive comment");
    assert_eq!(archive.len(), 2);
    assert_eq!(
        archive.entries()[0].zip_metadata().unwrap().comment(),
        "keep this entry comment"
    );
    assert_eq!(archive.entries()[1].data(), &[4]);
}

#[test]
fn dzip_selected_entries_keep_their_ids_after_an_earlier_deletion() {
    use super::model::{Data, Scope};
    use dzip_tool::model::NamedBytes;

    let mut doc = Document::blank_dzip();
    for (folder, name) in [
        ("a", "a.bin"),
        ("b", "b.bin"),
        ("b", "keep"),
        ("c", "c.bin"),
    ] {
        doc.add(
            folder,
            vec![NamedBytes {
                name: name.into(),
                bytes: vec![1, 2, 3],
            }],
        )
        .unwrap();
    }
    doc.delete(&Selection::one(Target::Directory("a".into())))
        .unwrap();
    let matches = doc
        .catalog
        .rows("", ".bin", Default::default(), Scope::Files);
    let selected = Selection::all(&matches);
    let indices = doc.catalog.selected_indices(&selected);
    assert_eq!(indices, [0, 2]);
    let Data::Dzip(draft) = &doc.data else {
        unreachable!()
    };
    let request = draft.materialize(&indices);
    let paths: Vec<_> = request
        .entries
        .iter()
        .map(|entry| entry.path.as_str())
        .collect();
    assert_eq!(paths, ["b/b.bin", "c/c.bin"]);
    doc.delete(&selected).unwrap();
    assert_eq!(doc.catalog.entries.len(), 1);
    assert_eq!(doc.catalog.entries[0].path, "b/keep");
}
