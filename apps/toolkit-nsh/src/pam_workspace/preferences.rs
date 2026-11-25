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

    const CURRENT: &str = "ed1ths-pvz-toolkit.pam-playback.v1";
    const LEGACY: &str = "pam-editor-settings-v2";

    fn storage() -> Option<web_sys::Storage> {
        web_sys::window()?.local_storage().ok().flatten()
    }

    pub(super) fn load() -> Option<PlaybackPreferences> {
        let storage = storage()?;
        [CURRENT, LEGACY]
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
    use std::{
        fs,
        io::{self, Write},
        path::PathBuf,
    };

    use super::PlaybackPreferences;

    struct ConfigPaths {
        current: Option<PathBuf>,
        legacy: Option<PathBuf>,
    }

    impl ConfigPaths {
        fn for_host() -> Self {
            let root = |application| {
                directories::ProjectDirs::from("io", "LambdaEd1th", application)
                    .map(|dirs| dirs.config_dir().to_path_buf())
            };
            Self::resolve(
                std::env::var_os("PVZ_TOOLKIT_CONFIG_DIR").map(PathBuf::from),
                || root("pvz-toolkit"),
                || root("pam-editor"),
            )
        }

        fn resolve(
            override_root: Option<PathBuf>,
            toolkit_root: impl FnOnce() -> Option<PathBuf>,
            pam_root: impl FnOnce() -> Option<PathBuf>,
        ) -> Self {
            let current = |root: PathBuf| root.join("pam-editor").join("playback.json");
            if let Some(path) = override_root {
                return Self {
                    current: path.is_absolute().then(|| current(path)),
                    // Isolated desktop runs never read the real profile.
                    legacy: None,
                };
            }
            Self {
                current: toolkit_root().map(current),
                legacy: pam_root().map(|root| root.join("settings.json")),
            }
        }

        fn load(&self) -> Option<PlaybackPreferences> {
            self.current
                .iter()
                .chain(self.legacy.iter())
                .find_map(|path| PlaybackPreferences::decode(&fs::read_to_string(path).ok()?))
        }

        fn save(&self, text: &str) -> io::Result<()> {
            if let Some(path) = &self.current {
                let parent = path.parent().expect("the playback file is in a directory");
                fs::create_dir_all(parent)?;
                let mut staging = tempfile::NamedTempFile::new_in(parent)?;
                staging.write_all(text.as_bytes())?;
                staging.persist(path)?;
            }
            Ok(())
        }
    }

    pub(super) fn load() -> Option<PlaybackPreferences> {
        ConfigPaths::for_host().load()
    }

    pub(super) fn save(text: &str) {
        let _ = ConfigPaths::for_host().save(text);
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn migration_reads_legacy_without_modifying_it_and_prefers_new_settings() {
            let fixture = tempfile::tempdir().unwrap();
            let toolkit = fixture.path().join("toolkit");
            let pam = fixture.path().join("legacy");
            fs::create_dir(&pam).unwrap();
            let legacy =
                r#"{"locale":"En","theme":"dark","reverse":true,"keep_speed":true,"speed_fps":24}"#;
            let legacy_path = pam.join("settings.json");
            fs::write(&legacy_path, legacy).unwrap();
            let paths = ConfigPaths::resolve(None, || Some(toolkit), || Some(pam));
            let current_path = paths.current.as_ref().unwrap();

            assert_eq!(paths.load().unwrap().speed_fps, Some(24));
            assert!(paths.load().unwrap().reverse);
            assert!(!current_path.exists());

            let saved = PlaybackPreferences {
                reverse: false,
                loop_playback: false,
                ..PlaybackPreferences::default()
            };
            paths.save(&serde_json::to_string(&saved).unwrap()).unwrap();
            assert_eq!(paths.load(), Some(saved));
            assert_eq!(fs::read_to_string(&legacy_path).unwrap(), legacy);

            fs::write(current_path, "[]").unwrap();
            assert!(paths.load().unwrap().reverse);
            assert_eq!(fs::read_to_string(current_path).unwrap(), "[]");
        }

        #[test]
        fn isolation_uses_only_the_override_and_rejects_relative_paths() {
            let fixture = tempfile::tempdir().unwrap();
            let paths = ConfigPaths::resolve(
                Some(fixture.path().to_owned()),
                || panic!("toolkit profile queried"),
                || panic!("legacy profile queried"),
            );
            assert_eq!(
                paths.current,
                Some(fixture.path().join("pam-editor/playback.json"))
            );
            assert!(paths.load().is_none());
            assert!(paths.legacy.is_none());

            let paths = ConfigPaths::resolve(
                Some(PathBuf::from("relative")),
                || panic!("toolkit profile queried"),
                || panic!("legacy profile queried"),
            );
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
