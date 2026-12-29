use super::{file, rebuild};
use pak_archive::{EncodeOptions, PakArchive, PakEntry};
use std::{fs, path::PathBuf};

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
        let rebuilt = rebuild(
            &fs::read(base).unwrap(),
            "Manifest_Newton_Common",
            vec![file("RSB_RESOURCES.NEWTON", bytes)],
        );
        fs::write(dir.join("newton.rsb"), rebuilt).unwrap();
    }
}
