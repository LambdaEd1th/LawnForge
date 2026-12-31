use rton_editor_core::WorkerEditorMode;

use crate::preferences::{self, Preference};

pub(super) fn load_mode() -> Option<WorkerEditorMode> {
    preferences::read_with(Preference::RtonMode, parse_mode)
}

pub(super) fn save_mode(mode: WorkerEditorMode) {
    preferences::save(Preference::RtonMode, mode_token(mode));
}

pub(super) fn load_wrap() -> bool {
    preferences::read(Preference::RtonWrap).as_deref() == Some("true")
}

pub(super) fn save_wrap(enabled: bool) {
    preferences::save(Preference::RtonWrap, if enabled { "true" } else { "false" });
}

fn parse_mode(value: &str) -> Option<WorkerEditorMode> {
    match value {
        "rton" => Some(WorkerEditorMode::RtonHex),
        "json" => Some(WorkerEditorMode::Json),
        "yaml" => Some(WorkerEditorMode::Yaml),
        "toml" => Some(WorkerEditorMode::Toml),
        _ => None,
    }
}

fn mode_token(mode: WorkerEditorMode) -> &'static str {
    match mode {
        WorkerEditorMode::RtonHex => "rton",
        WorkerEditorMode::Json => "json",
        WorkerEditorMode::Yaml => "yaml",
        WorkerEditorMode::Toml => "toml",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mode_tokens_round_trip() {
        for mode in [
            WorkerEditorMode::RtonHex,
            WorkerEditorMode::Json,
            WorkerEditorMode::Yaml,
            WorkerEditorMode::Toml,
        ] {
            assert_eq!(parse_mode(mode_token(mode)), Some(mode));
        }
        assert_eq!(parse_mode("hex"), None);
        assert_eq!(parse_mode(""), None);
    }
}
