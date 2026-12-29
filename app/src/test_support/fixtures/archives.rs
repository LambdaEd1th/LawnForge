use super::{file, rebuild};
use std::{fs, path::PathBuf};

use dzip::{ArchiveBuilder, Compression, EntryOptions, MemoryVolumeSink, PackOptions};
use pak_archive::{
    EncodeOptions, PakArchive, PakCompression, PakEntry, PakFormat, ZipCompression,
    ZipEntryMetadata,
};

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

pub(crate) fn tv() -> PakArchive {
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
        let handoffs = rebuild(
            &base,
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
