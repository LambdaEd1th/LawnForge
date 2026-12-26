use pam_tool::model::Preferences;
use serde::{Deserialize, Serialize};

/// Only settings owned by playback. Appearance and language are handled by
/// the shell; old per-tool copies of those fields must not override them.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub(super) struct PlaybackPreferences {
    pub loop_playback: bool,
    pub reverse: bool,
    pub autoplay: bool,
    pub keep_speed: bool,
    pub boundary: bool,
    pub speed_fps: Option<u32>,
}

impl Default for PlaybackPreferences {
    fn default() -> Self {
        let model = Preferences::default();
        Self {
            loop_playback: model.loop_playback,
            reverse: model.reverse,
            autoplay: model.autoplay,
            keep_speed: model.keep_speed,
            boundary: model.boundary,
            speed_fps: model.speed_fps,
        }
    }
}

impl From<PlaybackPreferences> for Preferences {
    fn from(settings: PlaybackPreferences) -> Self {
        Self {
            loop_playback: settings.loop_playback,
            reverse: settings.reverse,
            autoplay: settings.autoplay,
            keep_speed: settings.keep_speed,
            boundary: settings.boundary,
            speed_fps: settings.speed_fps,
            ..Self::default()
        }
    }
}

impl PlaybackPreferences {
    fn decode(text: &str) -> Option<Self> {
        // Serde's struct reader also accepts arrays. Only a JSON settings
        // object should take precedence over a usable legacy record.
        if !text.trim_start().starts_with('{') {
            return None;
        }
        let mut settings: Self = serde_json::from_str(text).ok()?;
        settings.speed_fps = if settings.keep_speed {
            settings.speed_fps.map(|fps| fps.clamp(1, 120))
        } else {
            None
        };
        Some(settings)
    }

    pub(super) fn load() -> Self {
        store::load().unwrap_or_default()
    }

    pub(super) fn save(self) {
        if let Ok(text) = serde_json::to_string(&self) {
            store::save(&text);
        }
    }
}

#[cfg(target_arch = "wasm32")]
mod store {
    use super::PlaybackPreferences;

    const CURRENT: &str = "lawnforge.pam-playback.v1";
    const PREVIOUS: &str = "ed1ths-pvz-toolkit.pam-playback.v1";
    const LEGACY: &str = "pam-editor-settings-v2";

    fn storage() -> Option<web_sys::Storage> {
        web_sys::window()?.local_storage().ok().flatten()
    }

    pub(super) fn load() -> Option<PlaybackPreferences> {
        let storage = storage()?;
        [CURRENT, PREVIOUS, LEGACY]
            .into_iter()
            .find_map(|key| PlaybackPreferences::decode(&storage.get_item(key).ok().flatten()?))
    }

    pub(super) fn save(text: &str) {
        if let Some(storage) = storage() {
            let _ = storage.set_item(CURRENT, text);
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod store {
    use super::PlaybackPreferences;
    use crate::preferences::paths::{ConfigPaths, project_dir};

    fn paths(roots: ConfigPaths) -> ConfigPaths {
        roots.at("pam-editor/playback.json", "settings.json")
    }

    fn for_host() -> ConfigPaths {
        paths(ConfigPaths::for_host(|| project_dir("pam-editor")))
    }

    pub(super) fn load() -> Option<PlaybackPreferences> {
        for_host().read(PlaybackPreferences::decode)
    }

    pub(super) fn save(text: &str) {
        let _ = for_host().save(text);
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use std::{fs, path::PathBuf};

        #[test]
        fn migration_reads_legacy_without_modifying_it_and_prefers_new_settings() {
            let fixture = tempfile::tempdir().unwrap();
            let app = fixture.path().join("lawnforge");
            let previous = fixture.path().join("previous");
            let pam = fixture.path().join("legacy");
            fs::create_dir(&pam).unwrap();
            let legacy =
                r#"{"locale":"En","theme":"dark","reverse":true,"keep_speed":true,"speed_fps":24}"#;
            let legacy_path = pam.join("settings.json");
            fs::write(&legacy_path, legacy).unwrap();
            let paths = paths(ConfigPaths::resolve(
                None,
                || Some(app),
                || Some(previous),
                || Some(pam),
            ));
            let current_path = paths.current.as_ref().unwrap();

            assert_eq!(
                paths.read(PlaybackPreferences::decode).unwrap().speed_fps,
                Some(24)
            );
            assert!(paths.read(PlaybackPreferences::decode).unwrap().reverse);
            assert!(!current_path.exists());

            let previous_path = paths.previous.as_ref().unwrap();
            fs::create_dir_all(previous_path.parent().unwrap()).unwrap();
            let previous = r#"{"reverse":true,"keep_speed":true,"speed_fps":48}"#;
            fs::write(previous_path, previous).unwrap();
            assert_eq!(
                paths.read(PlaybackPreferences::decode).unwrap().speed_fps,
                Some(48)
            );

            let saved = PlaybackPreferences {
                reverse: false,
                loop_playback: false,
                ..PlaybackPreferences::default()
            };
            paths.save(&serde_json::to_string(&saved).unwrap()).unwrap();
            assert_eq!(paths.read(PlaybackPreferences::decode), Some(saved));
            assert_eq!(fs::read_to_string(previous_path).unwrap(), previous);
            assert_eq!(fs::read_to_string(&legacy_path).unwrap(), legacy);

            fs::write(current_path, "[]").unwrap();
            assert!(paths.read(PlaybackPreferences::decode).unwrap().reverse);
            assert_eq!(fs::read_to_string(current_path).unwrap(), "[]");
        }

        #[test]
        fn isolation_uses_only_the_override_and_rejects_relative_paths() {
            let fixture = tempfile::tempdir().unwrap();
            let paths = self::paths(ConfigPaths::resolve(
                Some(fixture.path().to_owned()),
                || panic!("LawnForge profile queried"),
                || panic!("previous profile queried"),
                || panic!("legacy profile queried"),
            ));
            assert_eq!(
                paths.current,
                Some(fixture.path().join("pam-editor/playback.json"))
            );
            assert!(paths.read(PlaybackPreferences::decode).is_none());
            assert!(paths.legacy.is_none());

            let paths = self::paths(ConfigPaths::resolve(
                Some(PathBuf::from("relative")),
                || panic!("LawnForge profile queried"),
                || panic!("previous profile queried"),
                || panic!("legacy profile queried"),
            ));
            assert!(paths.current.is_none());
            assert!(paths.legacy.is_none());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decoding_ignores_shell_fields_and_bounds_remembered_speed() {
        let decode = PlaybackPreferences::decode;
        let settings = decode(
            r#"{"locale":false,"theme":"different","autoplay":true,"boundary":false,"keep_speed":true,"speed_fps":900}"#,
        )
        .unwrap();
        assert_eq!(settings.speed_fps, Some(120));
        assert!(settings.autoplay);
        assert!(!settings.boundary);
        assert!(settings.loop_playback);
        let json = serde_json::to_string(&settings).unwrap();
        assert!(!json.contains("locale"));
        assert!(!json.contains("theme"));
        assert_eq!(decode(&json), Some(settings));
        assert_eq!(decode(r#"{"speed_fps":30}"#).unwrap().speed_fps, None);
        assert_eq!(decode("null"), None);
        assert_eq!(decode("[]"), None);
    }

    #[test]
    fn imported_reverse_and_speed_seed_new_documents() {
        use pam_editor_core::{FrameInfo, PamDocument};
        use pam_tool::model::EditorTab;

        let settings: Preferences =
            PlaybackPreferences::decode(r#"{"reverse":true,"keep_speed":true,"speed_fps":24}"#)
                .unwrap()
                .into();
        let blank = EditorTab::new_document(1, &settings).unwrap();
        assert_eq!(blank.speed_fps, 24);

        let mut pam = blank.document.pam.clone();
        let main = pam.main_sprite.as_mut().unwrap();
        main.frame.push(FrameInfo::default());
        main.work_area = Some([0, 2]);
        main.frame_rate = Some(18.0);
        let document = PamDocument::new("fixture.pam", pam, vec![]).unwrap();
        let loaded = EditorTab::from_document(2, document, 0, None, &settings, vec![]);
        assert_eq!(loaded.current_frame, 1);
        assert_eq!(loaded.speed_fps, 24);
    }
}
