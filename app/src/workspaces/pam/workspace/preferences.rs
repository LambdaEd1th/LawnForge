use pam_tool::model::Preferences;

use crate::preferences::{self, Preference};

fn decode(text: &str) -> Option<Preferences> {
    // Serde also accepts positional arrays for structs. Require a JSON object.
    if !text.trim_start().starts_with('{') {
        return None;
    }
    let mut settings: Preferences = serde_json::from_str(text).ok()?;
    settings.speed_fps = if settings.keep_speed {
        settings.speed_fps.map(|fps| fps.clamp(1, 120))
    } else {
        None
    };
    Some(settings)
}

pub(super) fn load() -> Preferences {
    preferences::read_with(Preference::PamPlayback, decode).unwrap_or_default()
}

pub(super) fn save(settings: Preferences) {
    if let Ok(text) = serde_json::to_string(&settings) {
        preferences::save(Preference::PamPlayback, &text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decoding_ignores_shell_fields_and_bounds_remembered_speed() {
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
    fn saved_reverse_and_speed_seed_new_documents() {
        use pam_editor_core::{FrameInfo, PamDocument};
        use pam_tool::model::EditorTab;

        let settings = decode(r#"{"reverse":true,"keep_speed":true,"speed_fps":24}"#).unwrap();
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
