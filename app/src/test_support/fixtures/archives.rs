use super::{file, rebuild};
use std::{fs, path::PathBuf};

use dzip::{ArchiveBuilder, Compression, EntryOptions, MemoryVolumeSink, PackOptions};
use pak_archive::{EncodeOptions, PakArchive, PakCompression, PakEntry, PakFormat};

pub(crate) fn flat() -> PakArchive {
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

pub(crate) fn ps3() -> PakArchive {
    // A 3x2 red image occupying one complete DXT5 block.
    let mut dds = vec![0; 144];
    dds[..4].copy_from_slice(b"DDS ");
    for (offset, value) in [
        (4, 124u32),
        (8, 0x81007),
        (12, 2),
        (16, 3),
        (20, 16),
        (76, 32),
        (80, 4),
        (108, 0x1000),
    ] {
        dds[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }
    dds[84..88].copy_from_slice(b"DXT5");
    dds[128] = 255;
    dds[136..138].copy_from_slice(&0xf800u16.to_le_bytes());
    PakArchive::new(
        EncodeOptions {
            format: PakFormat::ps3(PakCompression::Zlib),
            ..Default::default()
        },
        vec![
            PakEntry::new("raw.txt", b"raw contents")
                .with_ps3_compression(PakCompression::None)
                .with_popcap_time(116_444_736_000_000_001),
            PakEntry::new("packed.txt", b"packed contents"),
            PakEntry::new("empty", []),
            PakEntry::new(r"images\edge.ptx", dds),
        ],
    )
    .unwrap()
}

pub(crate) fn xbox360() -> PakArchive {
    // Two block rows with padding and a partial edge in both directions.
    let mut ptx = vec![0xcd; 10 * 128];
    for (offset, color) in [(0, 0xf800u16), (16, 0x07e0), (512, 0x001f), (528, 0xffe0)] {
        ptx[offset..offset + 16].fill(0);
        ptx[offset + 1] = 255;
        ptx[offset + 8..offset + 10].copy_from_slice(&color.to_be_bytes());
    }
    for field in [5u32, 6, 512, 0x5400_201a] {
        ptx.extend_from_slice(&field.to_be_bytes());
    }
    PakArchive::new(
        EncodeOptions {
            format: PakFormat::xbox360_xctd(),
            ..Default::default()
        },
        vec![
            PakEntry::new("notes.txt", b"sample").with_popcap_time(42),
            PakEntry::new(r"images\grid.ptx", ptx),
        ],
    )
    .unwrap()
}

pub(crate) fn dz(volumes: &[&str]) -> Vec<Vec<u8>> {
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
    fs::write(dir.join("ps3.pak"), pak_archive::to_bytes(&ps3()).unwrap()).unwrap();
    fs::write(
        dir.join("xbox360.pak"),
        pak_archive::to_bytes(&xbox360()).unwrap(),
    )
    .unwrap();
    if std::env::var_os("NSH_ARCHIVE_BENCH").is_some() {
        // A fixed permutation prevents the input from being pre-sorted.
        let entries = (0..50_000)
            .map(|i| {
                let id = i * 7_927 % 50_000;
                let path = format!("Textures{:02}/Atlas_{id:06}_Garden.png", id % 16);
                PakEntry::new(path, vec![0]).with_popcap_time(116_444_736_000_000_000)
            })
            .collect();
        let options = EncodeOptions {
            format: PakFormat::pc(PakCompression::None),
            ..Default::default()
        };
        let archive = PakArchive::new(options, entries).unwrap();
        fs::write(
            dir.join("search-50000.pak"),
            pak_archive::to_bytes(&archive).unwrap(),
        )
        .unwrap();
    }
    let names = ["split.dz", "split.001"];
    for (name, bytes) in names.into_iter().zip(dz(&names)) {
        fs::write(dir.join(name), bytes).unwrap();
    }
    if let Some(base) = std::env::var_os("NSH_ARCHIVE_RSB_BASE") {
        use crypt_data_tool::model::CryptTab;

        use rsb_patch_tool::processing::{CreateRequest, PatchMode};
        use smf_tool::processing::{HeaderVariant, RebuildRequest};

        let base = fs::read(base).unwrap();

        let nested = rebuild(
            &base,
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
            &base,
            "Patch_Fixture_Common",
            vec![file(
                "data/new-entry.txt",
                b"nested patch target\n".to_vec(),
            )],
        );
        let patch = pollster::block_on(rsb_patch_tool::processing::create_patch(CreateRequest {
            before_name: "nested-inner.rsb".into(),
            before: base.clone(),
            after_name: "nested-patch-target.rsb".into(),
            after: patched,
            mode: PatchMode::Stored,
        }))
        .unwrap()
        .data;
        let smf = pollster::block_on(smf_tool::processing::rebuild_document(RebuildRequest {
            payload: b"nested SMF payload\n".to_vec(),
            variant: HeaderVariant::Extended64,
            compression_level: 6,
        }))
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
        write_entry_samples(&dir, &base, &patch, &smf, &crypt);
        let handoffs = rebuild(
            &base,
            "Nested_Handoffs_Common",
            vec![
                file("nested/nested-inner.rsb", base.clone()),
                file("nested/nested-change.rsbp", patch),
                file("nested/nested-payload.txt.smf", smf.clone()),
                file("nested/nested-payload.bin", smf),
                file("nested/nested-unknown.bin", vec![0, 3, 5, 9]),
                file("nested/nested-secret.txt.cdat", crypt),
            ],
        );
        fs::write(dir.join("nested-handoffs.rsb"), handoffs).unwrap();
    }
}

// Identical contents let the Web tests exercise the same interaction in
// both RSB views, PAK and a compressed DZip without game assets.
fn write_entry_samples(dir: &std::path::Path, base: &[u8], patch: &[u8], smf: &[u8], crypt: &[u8]) {
    use pam_editor_core::{FrameInfo, ImageInfo, PamInfo, SpriteInfo};
    let png = pam_editor_formats::encode_png(&[23, 91, 140, 255].repeat(12), 4, 3).unwrap();
    let animation = pam_editor_core::encode_pam_bytes(&PamInfo {
        version: 6,
        frame_rate: 24,
        position: [0.0; 2],
        size: [4.0, 3.0],
        image: vec![ImageInfo {
            name: "companion".into(),
            size: Some([4, 3]),
            transform: vec![1., 0., 0., 1., 0., 0.],
        }],
        sprite: vec![],
        main_sprite: Some(SpriteInfo {
            name: Some("preview".into()),
            frame_rate: Some(24.),
            work_area: Some([0, 1]),
            frame: vec![FrameInfo::default()],
        }),
    })
    .unwrap();
    let manifest = serde_json::json!({
        "slot_count":1, "groups":[{"type":"simple","id":"PREVIEW_COMMON","resources":[
            {"type":"File","slot":0,"id":"FILE","path":"sample.json"}]}]
    });
    let compiled = pollster::block_on(compiled_text_tool::processing::encode_document(
        compiled_text_tool::processing::EncodeRequest {
            data: b"text from archive".to_vec(),
            seed: "preview".into(),
            variant: compiled_text_tool::processing::HeaderVariant::Compact32,
            compression_level: 6,
        },
    ))
    .unwrap()
    .data;
    let wave = crate::test_support::change_pitch_wav(70400);
    let wem = super::audio::pcm_wem(wave.clone());
    let files = [
        ("sample.json", br#"{"value":"archive test"}"#.to_vec()),
        ("sample.yaml", b"value: archive test".to_vec()),
        ("sample.yml", b"value: archive test".to_vec()),
        ("sample.toml", br#"value = "archive test""#.to_vec()),
        (
            "settings.xml",
            b"<Settings>archive test</Settings>".to_vec(),
        ),
        ("raw", "archive text · 資料".as_bytes().to_vec()),
        (
            "utf16.ini",
            "\u{feff}资料预览"
                .encode_utf16()
                .flat_map(u16::to_le_bytes)
                .collect(),
        ),
        (
            "sample.rton",
            serde_rton::to_bytes(&serde_json::json!({"message":"archive test"})).unwrap(),
        ),
        ("message.compiled.txt", compiled),
        ("sample.txt", b"text from archive".to_vec()),
        ("sample.pam", animation),
        ("companion.png", png.clone()),
        ("no-extension", png),
        ("malformed.png", b"bad image".to_vec()),
        ("sample.wav", wave),
        ("sample.bnk", super::audio::bank_with_wem(&wem)),
        ("sample.wem", wem),
        ("broken.ogg", b"OggSbad".to_vec()),
        (
            "sample.xml",
            b"<Emitter><Name>PreviewSnow</Name><SpawnRate>4</SpawnRate></Emitter>".to_vec(),
        ),
        (
            "sample.reanim.json",
            serde_json::to_vec(&reanim_tool::model::blank_animation()).unwrap(),
        ),
        (
            "sample.newton",
            newton_manifest::to_bytes(&serde_json::from_value(manifest).unwrap()).unwrap(),
        ),
        ("sample.smf", smf.to_vec()),
        ("sample.cdat", crypt.to_vec()),
        ("sample.rsbp", patch.to_vec()),
        ("inner.rsb", base.to_vec()),
        ("hidden.json", base.to_vec()),
        ("hidden.bnk", base.to_vec()),
        ("hidden.png", base.to_vec()),
        ("hidden.ptx", base.to_vec()),
        ("unknown.bin", vec![0, 2, 7, 255]),
    ];
    let mut dz = ArchiveBuilder::with_options(PackOptions {
        volume_names: vec!["entries.dz".into()],
        ..Default::default()
    });
    for (name, bytes) in &files {
        dz.add_bytes(
            *name,
            bytes.clone(),
            EntryOptions::new().compression(Compression::Zlib),
        )
        .unwrap();
    }
    let mut sink = MemoryVolumeSink::default();
    dz.write_to_sink(&mut sink).unwrap();
    fs::write(dir.join("entries.dz"), sink.volume(0).unwrap()).unwrap();
    let pak = PakArchive::new(
        EncodeOptions::default(),
        files
            .iter()
            .map(|(name, data)| PakEntry::new(*name, data.clone()))
            .collect(),
    )
    .unwrap();
    fs::write(
        dir.join("entries.pak"),
        pak_archive::to_bytes(&pak).unwrap(),
    )
    .unwrap();
    let rsb = rebuild(
        base,
        "Entry_Previews_Common",
        files
            .into_iter()
            .map(|(name, data)| file(name, data))
            .collect(),
    );
    fs::write(dir.join("entries.rsb"), rsb).unwrap();
}
