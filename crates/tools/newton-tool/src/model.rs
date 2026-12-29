//! Shared NEWTON document and format operations.

use newton_manifest::{
    CompositeGroup, Resource, ResourceGroup, ResourceManifest, ResourceType, SimpleGroup, Subgroup,
    from_bytes, to_bytes,
};

pub const MANIFEST_FILE_ACCEPT: &str = ".newton,.json,.yaml,.yml,.toml,application/json,application/yaml,text/yaml,text/plain,application/octet-stream";
pub const GROUP_PAGE_SIZE: usize = 120;
pub const RECORD_PAGE_SIZE: usize = 160;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ManifestFormat {
    #[default]
    Newton,
    Json,
    Yaml,
    Toml,
}

impl ManifestFormat {
    pub const ALL: [Self; 4] = [Self::Newton, Self::Json, Self::Yaml, Self::Toml];
    #[cfg(test)]
    const TEXT: [Self; 3] = [Self::Json, Self::Yaml, Self::Toml];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Newton => "NEWTON",
            Self::Json => "JSON",
            Self::Yaml => "YAML",
            Self::Toml => "TOML",
        }
    }

    pub const fn description_key(self) -> &'static str {
        match self {
            Self::Newton => "newton-format-binary",
            Self::Json => "newton-format-json",
            Self::Yaml => "newton-format-yaml",
            Self::Toml => "newton-format-toml",
        }
    }

    pub const fn extension(self) -> &'static str {
        match self {
            Self::Newton => "newton",
            Self::Json => "json",
            Self::Yaml => "yaml",
            Self::Toml => "toml",
        }
    }

    pub const fn filter_name(self) -> &'static str {
        match self {
            Self::Newton => "NEWTON manifest",
            Self::Json => "JSON document",
            Self::Yaml => "YAML document",
            Self::Toml => "TOML document",
        }
    }

    pub const fn filter_extensions(self) -> &'static [&'static str] {
        match self {
            Self::Newton => &["newton"],
            Self::Json => &["json"],
            Self::Yaml => &["yaml", "yml"],
            Self::Toml => &["toml"],
        }
    }

    const fn export_extension(self) -> &'static str {
        match self {
            Self::Newton => "NEWTON",
            _ => self.extension(),
        }
    }

    pub fn from_file_name(name: &str) -> Self {
        match name.rsplit_once('.').map(|(_, extension)| extension) {
            Some(extension) if extension.eq_ignore_ascii_case("json") => Self::Json,
            Some(extension)
                if extension.eq_ignore_ascii_case("yaml")
                    || extension.eq_ignore_ascii_case("yml") =>
            {
                Self::Yaml
            }
            Some(extension) if extension.eq_ignore_ascii_case("toml") => Self::Toml,
            _ => Self::Newton,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ManifestSelection {
    #[default]
    Group,
    Record(usize),
}

#[derive(Debug)]
pub enum ManifestError {
    Decode(ManifestFormat, String),
    InvalidTomlEncoding(std::str::Utf8Error),
    Encode(ManifestFormat, String),
}

pub fn decode_manifest(
    format: ManifestFormat,
    bytes: &[u8],
) -> Result<ResourceManifest, ManifestError> {
    match format {
        ManifestFormat::Newton => from_bytes(bytes).map_err(|error| error.to_string()),
        ManifestFormat::Json => serde_json::from_slice(bytes).map_err(|error| error.to_string()),
        ManifestFormat::Yaml => yaml_serde::from_slice(bytes).map_err(|error| error.to_string()),
        ManifestFormat::Toml => {
            let text = std::str::from_utf8(bytes).map_err(ManifestError::InvalidTomlEncoding)?;
            toml::from_str(text).map_err(|error| error.to_string())
        }
    }
    .map_err(|detail| ManifestError::Decode(format, detail))
}

pub fn encode_manifest(
    format: ManifestFormat,
    manifest: &ResourceManifest,
) -> Result<Vec<u8>, ManifestError> {
    match format {
        ManifestFormat::Newton => to_bytes(manifest).map_err(|error| error.to_string()),
        ManifestFormat::Json => serde_json::to_vec_pretty(manifest)
            .map(|mut bytes| {
                bytes.push(b'\n');
                bytes
            })
            .map_err(|error| error.to_string()),
        ManifestFormat::Yaml => yaml_serde::to_string(manifest)
            .map(String::into_bytes)
            .map_err(|error| error.to_string()),
        ManifestFormat::Toml => toml::to_string_pretty(manifest)
            .map(String::into_bytes)
            .map_err(|error| error.to_string()),
    }
    .map_err(|detail| ManifestError::Encode(format, detail))
}

pub fn manifest_export_name(source_name: &str, format: ManifestFormat) -> String {
    let leaf = source_name
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(source_name);
    let stem = leaf
        .rsplit_once('.')
        .map(|(stem, _)| stem)
        .filter(|stem| !stem.is_empty())
        .unwrap_or("RESOURCES");
    format!("{stem}.{}", format.export_extension())
}

pub fn append_group(manifest: &mut ResourceManifest, composite: bool) -> usize {
    let id = unique_group_id(
        manifest,
        if composite {
            "NEW_COMPOSITE"
        } else {
            "NEW_GROUP"
        },
    );
    let index = manifest.groups.len();
    manifest.groups.push(if composite {
        ResourceGroup::Composite(CompositeGroup {
            id,
            resolution: None,
            parent: None,
            subgroups: Vec::new(),
        })
    } else {
        ResourceGroup::Simple(SimpleGroup {
            id,
            resolution: None,
            parent: None,
            resources: Vec::new(),
        })
    });
    index
}

pub fn append_record(manifest: &mut ResourceManifest, group: usize) -> Option<(usize, bool)> {
    Some(match manifest.groups.get_mut(group)? {
        ResourceGroup::Composite(group) => {
            let index = group.subgroups.len();
            group.subgroups.push(Subgroup {
                id: format!("NEW_SUBGROUP_{}", index + 1),
                resolution: None,
            });
            (index, true)
        }
        ResourceGroup::Simple(group) => {
            let index = group.resources.len();
            group.resources.push(Resource {
                resource_type: ResourceType::File,
                slot: manifest.slot_count,
                id: format!("NEW_RESOURCE_{}", index + 1),
                path: String::new(),
                width: None,
                height: None,
                x: None,
                y: None,
                ax: None,
                ay: None,
                aw: None,
                ah: None,
                cols: None,
                rows: None,
                atlas: false,
                parent: None,
            });
            manifest.slot_count = manifest.slot_count.saturating_add(1);
            (index, false)
        }
    })
}

pub fn remove_record(manifest: &mut ResourceManifest, group: usize, index: usize) -> bool {
    match manifest.groups.get_mut(group) {
        Some(ResourceGroup::Composite(group)) if index < group.subgroups.len() => {
            group.subgroups.remove(index);
            true
        }
        Some(ResourceGroup::Simple(group)) if index < group.resources.len() => {
            group.resources.remove(index);
            true
        }
        _ => false,
    }
}

fn unique_group_id(manifest: &ResourceManifest, base: &str) -> String {
    if !manifest.groups.iter().any(|group| group.id() == base) {
        return base.to_string();
    }
    (2..)
        .map(|index| format!("{base}_{index}"))
        .find(|candidate| !manifest.groups.iter().any(|group| group.id() == candidate))
        .unwrap_or_else(|| format!("{base}_NEW"))
}

pub fn nonempty(value: String) -> Option<String> {
    (!value.trim().is_empty()).then_some(value)
}

pub fn resource_type_label(resource_type: ResourceType) -> &'static str {
    match resource_type {
        ResourceType::Image => "Image",
        ResourceType::PopAnim => "PopAnim",
        ResourceType::SoundBank => "SoundBank",
        ResourceType::File => "File",
        ResourceType::PrimeFont => "PrimeFont",
        ResourceType::RenderEffect => "RenderEffect",
        ResourceType::DecodedSoundBank => "DecodedSoundBank",
    }
}

pub fn resource_type_short(resource_type: ResourceType) -> &'static str {
    match resource_type {
        ResourceType::Image => "IMG",
        ResourceType::PopAnim => "PAM",
        ResourceType::SoundBank => "BNK",
        ResourceType::File => "FILE",
        ResourceType::PrimeFont => "FONT",
        ResourceType::RenderEffect => "FX",
        ResourceType::DecodedSoundBank => "WEM",
    }
}

pub fn resource_type_key(resource_type: ResourceType) -> &'static str {
    resource_type_label(resource_type)
}

pub fn resource_type_from_key(value: &str) -> Option<ResourceType> {
    match value {
        "Image" => Some(ResourceType::Image),
        "PopAnim" => Some(ResourceType::PopAnim),
        "SoundBank" => Some(ResourceType::SoundBank),
        "File" => Some(ResourceType::File),
        "PrimeFont" => Some(ResourceType::PrimeFont),
        "RenderEffect" => Some(ResourceType::RenderEffect),
        "DecodedSoundBank" => Some(ResourceType::DecodedSoundBank),
        _ => None,
    }
}

pub fn resource_type_options() -> Vec<(&'static str, &'static str)> {
    vec![
        ("Image", "Image"),
        ("PopAnim", "PopAnim"),
        ("SoundBank", "SoundBank"),
        ("File", "File"),
        ("PrimeFont", "PrimeFont"),
        ("RenderEffect", "RenderEffect"),
        ("DecodedSoundBank", "DecodedSoundBank"),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_manifest() -> ResourceManifest {
        ResourceManifest {
            slot_count: 2,
            groups: vec![
                ResourceGroup::Composite(CompositeGroup {
                    id: "ManifestGroup".into(),
                    resolution: Some(1536),
                    parent: None,
                    subgroups: vec![Subgroup {
                        id: "ManifestGroup_1536".into(),
                        resolution: Some(1536),
                    }],
                }),
                ResourceGroup::Simple(SimpleGroup {
                    id: "ManifestGroup_1536".into(),
                    resolution: Some(1536),
                    parent: Some("ManifestGroup".into()),
                    resources: vec![Resource {
                        resource_type: ResourceType::Image,
                        slot: 1,
                        id: "IMAGE_TEST".into(),
                        path: "images/test.ptx".into(),
                        width: Some(64),
                        height: Some(32),
                        x: Some(-2),
                        y: Some(3),
                        ax: Some(4),
                        ay: Some(5),
                        aw: Some(60),
                        ah: Some(28),
                        cols: Some(1),
                        rows: Some(1),
                        atlas: true,
                        parent: Some("IMAGE_ATLAS".into()),
                    }],
                }),
            ],
        }
    }

    #[test]
    fn every_export_format_round_trips_the_semantic_manifest() {
        let expected = sample_manifest();
        for format in ManifestFormat::TEXT {
            let encoded = encode_manifest(format, &expected)
                .unwrap_or_else(|error| panic!("{} encode failed: {error:?}", format.label()));
            let decoded = decode_manifest(format, &encoded)
                .unwrap_or_else(|error| panic!("{} decode failed: {error:?}", format.label()));
            assert_eq!(decoded, expected, "{} round trip", format.label());
        }
    }

    #[test]
    fn parse_errors_preserve_the_input_format_and_location() {
        let Err(ManifestError::Decode(ManifestFormat::Json, detail)) =
            decode_manifest(ManifestFormat::Json, br#"{"groups":"#)
        else {
            panic!("expected an incomplete JSON value");
        };
        assert!(detail.contains("line 1 column 10"));
        assert!(matches!(
            decode_manifest(ManifestFormat::Toml, &[0xff]),
            Err(ManifestError::InvalidTomlEncoding(_))
        ));
    }

    #[test]
    fn binary_round_trip_normalizes_only_the_explicit_default_grid_dimensions() {
        let manifest = sample_manifest();
        let bytes = encode_manifest(ManifestFormat::Newton, &manifest).unwrap();
        let mut expected = manifest;
        let ResourceGroup::Simple(group) = &mut expected.groups[1] else {
            panic!("expected a simple group");
        };
        group.resources[0].cols = None;
        group.resources[0].rows = None;
        assert_eq!(
            decode_manifest(ManifestFormat::Newton, &bytes).unwrap(),
            expected
        );
    }

    #[test]
    fn group_and_resource_commands_keep_ids_unique_and_allocate_the_next_slot() {
        let mut manifest = sample_manifest();
        let simple = append_group(&mut manifest, false);
        let other = append_group(&mut manifest, false);
        assert_eq!(manifest.groups[simple].id(), "NEW_GROUP");
        assert_eq!(manifest.groups[other].id(), "NEW_GROUP_2");

        let (record, composite) = append_record(&mut manifest, simple).unwrap();
        assert!(!composite);
        let ResourceGroup::Simple(group) = &manifest.groups[simple] else {
            panic!("expected a simple group");
        };
        assert_eq!(group.resources[record].slot, 2);
        assert_eq!(manifest.slot_count, 3);
        assert!(remove_record(&mut manifest, simple, record));
        assert!(!remove_record(&mut manifest, simple, record));
        assert_eq!(
            manifest.slot_count, 3,
            "delete does not implicitly renumber slots"
        );
    }

    #[test]
    fn format_detection_and_export_names_follow_extensions() {
        assert_eq!(
            ManifestFormat::from_file_name("RESOURCES.NEWTON"),
            ManifestFormat::Newton
        );
        assert_eq!(
            ManifestFormat::from_file_name("resources.JSON"),
            ManifestFormat::Json
        );
        assert_eq!(
            ManifestFormat::from_file_name("resources.yml"),
            ManifestFormat::Yaml
        );
        assert_eq!(
            ManifestFormat::from_file_name("resources.toml"),
            ManifestFormat::Toml
        );
        assert_eq!(
            manifest_export_name("folder/RESOURCES.NEWTON", ManifestFormat::Yaml),
            "RESOURCES.yaml"
        );
    }
}
