#![cfg(not(target_arch = "wasm32"))]
use std::fs;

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
