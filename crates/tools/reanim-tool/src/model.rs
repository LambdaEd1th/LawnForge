//! Framework-independent REANIM workspace model.

use reanim_codec::{Reanim, ReanimTrack, ReanimTransform, ReanimVersion, decode_with_version};

pub const FRAMES_PER_PAGE: usize = 36;

pub fn blank_animation() -> Reanim {
    Reanim {
        do_scale: None,
        fps: 30.0,
        tracks: vec![ReanimTrack {
            name: "Track 1".into(),
            transforms: vec![ReanimTransform::default()],
        }],
    }
}

#[derive(Debug)]
pub enum DocumentError {
    Decode(&'static str, String),
    InvalidTomlEncoding(std::str::Utf8Error),
    EncodeJson(String),
}

pub fn decode_document(name: &str, bytes: &[u8]) -> Result<(Reanim, ReanimVersion), DocumentError> {
    let lower = name.to_ascii_lowercase();
    if lower.ends_with(".json") {
        return serde_json::from_slice(bytes)
            .map(|reanim| (reanim, ReanimVersion::PC))
            .map_err(|error| DocumentError::Decode("JSON", error.to_string()));
    }
    if lower.ends_with(".yaml") || lower.ends_with(".yml") {
        return yaml_serde::from_slice(bytes)
            .map(|reanim| (reanim, ReanimVersion::PC))
            .map_err(|error| DocumentError::Decode("YAML", error.to_string()));
    }
    if lower.ends_with(".toml") {
        let text = std::str::from_utf8(bytes).map_err(DocumentError::InvalidTomlEncoding)?;
        return toml::from_str(text)
            .map(|reanim| (reanim, ReanimVersion::PC))
            .map_err(|error| DocumentError::Decode("TOML", error.to_string()));
    }
    if let Ok(text) = std::str::from_utf8(bytes)
        && text
            .trim_start_matches('\u{feff}')
            .trim_start()
            .starts_with('{')
    {
        return serde_json::from_str(text)
            .map(|reanim| (reanim, ReanimVersion::PC))
            .map_err(|error| DocumentError::Decode("JSON", error.to_string()));
    }
    decode_with_version(bytes).map_err(|error| DocumentError::Decode("REANIM", error.to_string()))
}

pub fn format_json(reanim: &Reanim) -> Result<String, DocumentError> {
    serde_json::to_string_pretty(reanim)
        .map_err(|error| DocumentError::EncodeJson(error.to_string()))
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug)]
pub enum XflError {
    InvalidDirectory,
    InvalidImage(String),
    Create(std::io::Error),
    Export {
        path: std::path::PathBuf,
        detail: String,
    },
    NamesExhausted,
}

/// Reserve a new XFL directory, even if somebody already has one with this
/// name. The codec writes symbol IDs under its library directory, so validate
/// those IDs before creating anything on disk.
#[cfg(not(target_arch = "wasm32"))]
pub fn export_xfl_folder(
    parent: &std::path::Path,
    name: &str,
    animation: &Reanim,
) -> Result<std::path::PathBuf, XflError> {
    use std::{fs, io::ErrorKind};
    fn component(name: &str) -> bool {
        if name.is_empty()
            || name.ends_with(['.', ' '])
            || name.contains(['/', '\\', ':', '<', '>', '"', '|', '?', '*'])
            || name.chars().any(char::is_control)
        {
            return false;
        }
        // Windows interprets these names as devices, even with an XML suffix.
        let stem = name.split('.').next().unwrap_or_default().trim_end();
        let stem = stem.to_ascii_uppercase();
        !matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
            && !stem
                .strip_prefix("COM")
                .or_else(|| stem.strip_prefix("LPT"))
                .is_some_and(|number| {
                    matches!(
                        number,
                        "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
                    )
                })
    }
    if !component(name) {
        return Err(XflError::InvalidDirectory);
    }
    for id in animation
        .tracks
        .iter()
        .flat_map(|item| &item.transforms)
        .filter_map(|frame| frame.i.as_deref())
    {
        let symbol = id.strip_prefix("IMAGE_REANIM_").unwrap_or(id);
        if !component(symbol) {
            return Err(XflError::InvalidImage(id.into()));
        }
    }
    for index in 1..10_000 {
        let folder = if index == 1 {
            parent.join(name)
        } else {
            parent.join(format!("{name}-{index}"))
        };
        match fs::create_dir(&folder) {
            Ok(()) => {
                return reanim_codec::encode_xfl(animation, &folder)
                    .map(|()| folder.clone())
                    .map_err(|error| XflError::Export {
                        path: folder,
                        detail: error.to_string(),
                    });
            }
            Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(XflError::Create(error)),
        }
    }
    Err(XflError::NamesExhausted)
}

pub fn document_stem(name: &str) -> String {
    let lower = name.to_ascii_lowercase();
    for suffix in [
        ".reanim.compiled",
        ".reanim.json",
        ".reanim.yaml",
        ".reanim.yml",
        ".reanim.toml",
        ".compiled",
        ".reanim",
        ".json",
        ".yaml",
        ".yml",
        ".toml",
        ".xfl",
    ] {
        if lower.ends_with(suffix) {
            let stem = &name[..name.len() - suffix.len()];
            return if stem.is_empty() {
                "untitled".to_string()
            } else {
                stem.to_string()
            };
        }
    }
    if name.is_empty() {
        "untitled".to_string()
    } else {
        name.to_string()
    }
}

pub fn track_name(track: &ReanimTrack, index: usize) -> String {
    if track.name.trim().is_empty() {
        format!("Track {}", index + 1)
    } else {
        track.name.clone()
    }
}

pub fn frame_title(transform: &ReanimTransform) -> String {
    transform
        .i
        .clone()
        .or_else(|| transform.text.clone())
        .unwrap_or_else(|| "Transform".to_string())
}

pub fn frame_detail(transform: &ReanimTransform, hidden: &str) -> Option<String> {
    let mut parts = Vec::new();
    if let Some(x) = transform.x {
        parts.push(format!("x {}", format_float(x)));
    }
    if let Some(y) = transform.y {
        parts.push(format!("y {}", format_float(y)));
    }
    if let Some(a) = transform.a {
        parts.push(format!("α {}", format_float(a)));
    }
    if transform.f == Some(-1.0) {
        parts.push(hidden.to_string());
    }
    (!parts.is_empty()).then(|| parts.join(" · "))
}

pub const fn version_code(version: ReanimVersion) -> &'static str {
    match version {
        ReanimVersion::PC => "pc",
        ReanimVersion::Phone32 => "phone32",
        ReanimVersion::Phone64 => "phone64",
    }
}

pub fn parse_version(value: &str) -> ReanimVersion {
    match value {
        "phone32" => ReanimVersion::Phone32,
        "phone64" => ReanimVersion::Phone64,
        _ => ReanimVersion::PC,
    }
}

pub const fn version_label(version: ReanimVersion) -> &'static str {
    match version {
        ReanimVersion::PC => "PC · 32-bit",
        ReanimVersion::Phone32 => "Mobile · 32-bit",
        ReanimVersion::Phone64 => "Mobile · 64-bit",
    }
}

pub const fn do_scale_code(value: Option<i8>) -> &'static str {
    match value {
        Some(0) => "0",
        Some(_) => "1",
        None => "none",
    }
}

pub fn format_float(value: f32) -> String {
    let formatted = format!("{value:.4}");
    formatted
        .trim_end_matches('0')
        .trim_end_matches('.')
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use reanim_codec::encode;

    #[test]
    fn detects_structured_formats_and_binary_layouts() {
        let source = Reanim {
            fps: 30.0,
            ..Default::default()
        };
        let json = serde_json::to_vec(&source).unwrap();
        assert_eq!(decode_document("test.json", &json).unwrap().0, source);
        assert_eq!(
            decode_document("test.reanim.yml", b"fps: 30.0\ntracks: []\n")
                .unwrap()
                .0,
            source,
        );
        assert_eq!(
            decode_document("test.reanim.toml", b"fps = 30.0\ntracks = []\n")
                .unwrap()
                .0,
            source,
        );

        for version in [
            ReanimVersion::PC,
            ReanimVersion::Phone32,
            ReanimVersion::Phone64,
        ] {
            let bytes = encode(&source, version).unwrap();
            assert_eq!(decode_document("test.reanim", &bytes).unwrap().1, version);
        }
    }

    #[test]
    fn output_names_do_not_stack_extensions() {
        assert_eq!(document_stem("idle.reanim.compiled"), "idle");
        assert_eq!(document_stem("idle.reanim.json"), "idle");
        assert_eq!(document_stem("idle.xfl"), "idle");
    }

    #[test]
    fn frame_details_are_compact() {
        let transform = ReanimTransform {
            x: Some(1.0),
            a: Some(0.5),
            ..Default::default()
        };
        assert_eq!(
            frame_detail(&transform, "hidden").as_deref(),
            Some("x 1 · α 0.5")
        );
    }
}
