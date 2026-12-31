//! Framework-independent REANIM workspace model.

use reanim_codec::{
    Reanim, ReanimFormat, ReanimTrack, ReanimTransform, ReanimVersion, decode_with_format,
};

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

pub fn decode_document(name: &str, bytes: &[u8]) -> Result<(Reanim, ReanimFormat), DocumentError> {
    let lower = name.to_ascii_lowercase();
    if lower.ends_with(".json") {
        return serde_json::from_slice(bytes)
            .map(|reanim| (reanim, ReanimFormat::new(ReanimVersion::PC)))
            .map_err(|error| DocumentError::Decode("JSON", error.to_string()));
    }
    if lower.ends_with(".yaml") || lower.ends_with(".yml") {
        return yaml_serde::from_slice(bytes)
            .map(|reanim| (reanim, ReanimFormat::new(ReanimVersion::PC)))
            .map_err(|error| DocumentError::Decode("YAML", error.to_string()));
    }
    if lower.ends_with(".toml") {
        let text = std::str::from_utf8(bytes).map_err(DocumentError::InvalidTomlEncoding)?;
        return toml::from_str(text)
            .map(|reanim| (reanim, ReanimFormat::new(ReanimVersion::PC)))
            .map_err(|error| DocumentError::Decode("TOML", error.to_string()));
    }
    if let Ok(text) = std::str::from_utf8(bytes) {
        let source = text.trim_start_matches('\u{feff}').trim_start();
        if source.starts_with('<') {
            return reanim_codec::decode_xml(source)
                .map(|animation| (animation, ReanimFormat::new(ReanimVersion::PC)))
                .map_err(|error| DocumentError::Decode("REANIM XML", error.to_string()));
        }
        if source.starts_with('{') {
            return serde_json::from_str(source)
                .map(|animation| (animation, ReanimFormat::new(ReanimVersion::PC)))
                .map_err(|error| DocumentError::Decode("JSON", error.to_string()));
        }
    }
    decode_with_format(bytes).map_err(|error| DocumentError::Decode("REANIM", error.to_string()))
}

pub fn encode_document(
    animation: &Reanim,
    source: &ReanimFormat,
    target: ReanimVersion,
) -> Result<Vec<u8>, String> {
    if target == source.version() {
        reanim_codec::encode_with_format(animation, source)
    } else {
        reanim_codec::encode(animation, target)
    }
    .map_err(|error| error.to_string())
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
        ".reanim.xml",
        ".reanim.json",
        ".reanim.yaml",
        ".reanim.yml",
        ".reanim.toml",
        ".compiled",
        ".reanim",
        ".xml",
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
        ReanimVersion::Console => "console",
    }
}

pub fn parse_version(value: &str) -> ReanimVersion {
    match value {
        "phone32" => ReanimVersion::Phone32,
        "phone64" => ReanimVersion::Phone64,
        "console" => ReanimVersion::Console,
        _ => ReanimVersion::PC,
    }
}

pub const fn version_label(version: ReanimVersion) -> &'static str {
    match version {
        ReanimVersion::PC => "PC · 32-bit",
        ReanimVersion::Phone32 => "Mobile · 32-bit",
        ReanimVersion::Phone64 => "Mobile · 64-bit",
        ReanimVersion::Console => "PS3 / Xbox 360",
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
            ReanimVersion::Console,
        ] {
            let bytes = encode(&source, version).unwrap();
            assert_eq!(
                decode_document("test.reanim", &bytes).unwrap().1.version(),
                version
            );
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

    #[test]
    fn reads_popcap_xml_and_exports_the_selected_layout() {
        let source = b"<fps>7</fps><track><name>A & B</name><t/><t><x>4.5</x></t></track>";
        let (doc, format) = decode_document("Credits.reanim", source).unwrap();
        assert_eq!(doc.tracks[0].name, "A & B");
        assert_eq!(doc.tracks[0].transforms.len(), 2);
        let encoded = encode_document(&doc, &format, ReanimVersion::Console).unwrap();
        assert_eq!(encoded[20..24], 12_u32.to_be_bytes());
        let (other, retained) = decode_document("Credits.reanim.compiled", &encoded).unwrap();
        assert_eq!(doc, other);
        assert_eq!(retained.version(), ReanimVersion::Console);
        assert!(!retained.is_compressed());
        assert_eq!(document_stem("Credits.reanim.xml"), "Credits");
        assert!(decode_document("bad.reanim", b"<track>").is_err());
    }

    #[test]
    fn json_edits_preserve_big_endian_wrappers() {
        let format = ReanimFormat::new(ReanimVersion::Console).with_compression(true);
        let bytes = reanim_codec::encode_with_format(&blank_animation(), &format).unwrap();
        let (doc, original) = decode_document("Cloth.reanim.compiled", &bytes).unwrap();
        let mut edited: Reanim = serde_json::from_str(&format_json(&doc).unwrap()).unwrap();
        edited.fps = 12.5;
        let changed = encode_document(&edited, &original, ReanimVersion::Console).unwrap();
        assert_eq!(&changed[..4], &[0xde, 0xad, 0xfe, 0xd4]);
        assert_eq!(reanim_codec::decode_console(&changed).unwrap(), edited);
        let pc = encode_document(&edited, &original, ReanimVersion::PC).unwrap();
        assert_eq!(&pc[..4], &[0xd4, 0xfe, 0xad, 0xde]);
        assert_eq!(reanim_codec::decode_pc(&pc).unwrap(), edited);
    }
}
