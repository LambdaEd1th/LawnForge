//! Framework-independent Particle/Trail workspace model.

use particle_codec::{
    Particles, ParticlesEmitter, ParticlesFormat, ParticlesTrackNode, ParticlesVersion,
    decode_with_format, encode_with_format, trail, trail::Trail, xml,
};

#[derive(Debug)]
pub enum DocumentError {
    MissingEmitter,
    MissingTrailProperties,
    UnknownXml,
    Codec(String),
    InvalidBinary { particle: String, trail: String },
}

#[derive(Clone)]
pub struct Layout {
    source: ParticlesFormat,
    target: ParticlesVersion,
}

impl Layout {
    fn new(source: ParticlesFormat) -> Self {
        Self {
            target: source.version(),
            source,
        }
    }

    fn pc() -> Self {
        Self::new(ParticlesFormat::new(ParticlesVersion::PC))
    }

    fn output(&self) -> ParticlesFormat {
        if self.target == self.source.version() {
            self.source.clone()
        } else {
            ParticlesFormat::new(self.target)
        }
    }
}

#[derive(Clone)]
pub enum ParticleDocument {
    Particle {
        particles: Particles,
        layout: Layout,
    },
    Trail {
        trail: Trail,
        layout: Layout,
    },
}

impl ParticleDocument {
    pub fn blank_particle() -> Self {
        Self::Particle {
            particles: Particles {
                emitters: vec![ParticlesEmitter {
                    name: Some("Emitter 1".into()),
                    ..Default::default()
                }],
            },
            layout: Layout::pc(),
        }
    }

    pub fn blank_trail() -> Self {
        Self::Trail {
            trail: Trail {
                max_points: 20,
                min_point_distance: 1.0,
                ..Default::default()
            },
            layout: Layout::pc(),
        }
    }

    fn layout(&self) -> &Layout {
        match self {
            Self::Particle { layout, .. } | Self::Trail { layout, .. } => layout,
        }
    }

    pub fn version(&self) -> ParticlesVersion {
        self.layout().target
    }

    pub fn source_version(&self) -> ParticlesVersion {
        self.layout().source.version()
    }

    pub fn set_version(&mut self, version: ParticlesVersion) -> bool {
        let layout = match self {
            Self::Trail { .. }
                if !matches!(version, ParticlesVersion::PC | ParticlesVersion::Console) =>
            {
                return false;
            }
            Self::Particle { layout, .. } | Self::Trail { layout, .. } => layout,
        };
        if layout.target == version {
            return false;
        }
        layout.target = version;
        true
    }

    pub fn parse_edit(&self, source: &str) -> Result<Self, DocumentError> {
        let version = self.source_version();
        match self {
            Self::Particle { layout, .. } => {
                if !source.trim().is_empty() && !source.contains("<Emitter") {
                    return Err(DocumentError::MissingEmitter);
                }
                xml::parse_particles_xml_for_version(source, version)
                    .map(|particles| Self::Particle {
                        particles,
                        layout: layout.clone(),
                    })
                    .map_err(|error| DocumentError::Codec(error.to_string()))
            }
            Self::Trail { layout, .. } => {
                if !looks_like_trail_xml(source) {
                    return Err(DocumentError::MissingTrailProperties);
                }
                xml::parse_trail_xml_for_version(source, version)
                    .map(|trail| Self::Trail {
                        trail,
                        layout: layout.clone(),
                    })
                    .map_err(|error| DocumentError::Codec(error.to_string()))
            }
        }
    }

    pub fn output_name(&self, source_name: &str, compiled: bool) -> String {
        let stem = document_stem(source_name);
        let console = self.version() == ParticlesVersion::Console;
        let lower = source_name.to_ascii_lowercase();
        let suffix = match (self, compiled) {
            (Self::Trail { .. }, true) => "trail.compiled",
            (Self::Trail { .. }, false) if console || lower.ends_with(".trail") => "trail",
            (Self::Trail { .. }, false) => "trail.xml",
            (Self::Particle { .. }, true) if console || lower.ends_with(".xml.compiled") => {
                "xml.compiled"
            }
            (Self::Particle { .. }, true) => "particle.compiled",
            (Self::Particle { .. }, false) if console || lower.ends_with(".xml.compiled") => "xml",
            (Self::Particle { .. }, false) => "particle.xml",
        };
        format!("{stem}.{suffix}")
    }

    pub fn normalized_xml(&self) -> Result<String, String> {
        let version = self.source_version();
        match self {
            Self::Particle { particles, .. } => {
                xml::format_particles_xml_for_version(particles, version)
            }
            Self::Trail { trail, .. } => xml::format_trail_xml_for_version(trail, version),
        }
        .map_err(|error| error.to_string())
    }

    pub fn encode(&self) -> Result<Vec<u8>, String> {
        let format = self.layout().output();
        // Numeric enum values differ across platforms. Translate through the
        // symbolic source only when crossing that boundary, never on normal saves.
        let convert = (self.source_version() == ParticlesVersion::Console)
            != (format.version() == ParticlesVersion::Console);
        match self {
            Self::Particle { particles, .. } if !convert => encode_with_format(particles, &format),
            Self::Trail { trail, .. } if !convert => {
                trail::encode_trail_with_format(trail, &format)
            }
            Self::Particle { .. } => {
                xml::parse_particles_xml_for_version(&self.normalized_xml()?, format.version())
                    .and_then(|particles| encode_with_format(&particles, &format))
            }
            Self::Trail { .. } => {
                xml::parse_trail_xml_for_version(&self.normalized_xml()?, format.version())
                    .and_then(|trail| trail::encode_trail_with_format(&trail, &format))
            }
        }
        .map_err(|error| error.to_string())
    }
}

#[derive(Clone)]
pub struct DocumentSummary {
    pub subtitle_key: &'static str,
    pub count: usize,
    pub track_nodes: usize,
    pub images: usize,
    pub format_label: String,
}

pub fn document_summary(document: &ParticleDocument) -> DocumentSummary {
    match document {
        ParticleDocument::Particle { particles, .. } => DocumentSummary {
            subtitle_key: "animation.emitter-count",
            count: particles.emitters.len(),
            track_nodes: particles
                .emitters
                .iter()
                .map(emitter_track_node_count)
                .sum(),
            images: particles
                .emitters
                .iter()
                .filter(|emitter| emitter.image.is_some() || emitter.image_path.is_some())
                .count(),
            format_label: version_label(document.version()).to_string(),
        },
        ParticleDocument::Trail { trail, .. } => DocumentSummary {
            subtitle_key: "animation.max-points",
            count: trail.max_points.max(0) as usize,
            track_nodes: trail_track_node_count(trail),
            images: usize::from(trail.image.is_some()),
            format_label: format!("Trail · {}", version_label(document.version())),
        },
    }
}

#[derive(Clone)]
pub struct TrackSummary<'a> {
    pub points: &'a [ParticlesTrackNode],
    pub name: &'static str,
    pub nodes: usize,
}

fn track_summary<'a>(
    output: &mut Vec<TrackSummary<'a>>,
    name: &'static str,
    nodes: &'a Option<Vec<ParticlesTrackNode>>,
) {
    let Some(nodes) = nodes.as_ref().filter(|nodes| !nodes.is_empty()) else {
        return;
    };
    output.push(TrackSummary {
        points: nodes,
        name,
        nodes: nodes.len(),
    });
}

pub fn emitter_tracks(emitter: &ParticlesEmitter) -> Vec<TrackSummary<'_>> {
    let mut tracks = Vec::new();
    track_summary(&mut tracks, "SystemDuration", &emitter.system_duration);
    track_summary(
        &mut tracks,
        "CrossFadeDuration",
        &emitter.cross_fade_duration,
    );
    track_summary(&mut tracks, "SpawnRate", &emitter.spawn_rate);
    track_summary(&mut tracks, "SpawnMinActive", &emitter.spawn_min_active);
    track_summary(&mut tracks, "SpawnMaxActive", &emitter.spawn_max_active);
    track_summary(&mut tracks, "SpawnMaxLaunched", &emitter.spawn_max_launched);
    track_summary(&mut tracks, "EmitterRadius", &emitter.emitter_radius);
    track_summary(&mut tracks, "EmitterOffsetX", &emitter.emitter_offset_x);
    track_summary(&mut tracks, "EmitterOffsetY", &emitter.emitter_offset_y);
    track_summary(&mut tracks, "EmitterBoxX", &emitter.emitter_box_x);
    track_summary(&mut tracks, "EmitterBoxY", &emitter.emitter_box_y);
    track_summary(&mut tracks, "EmitterPath", &emitter.emitter_path);
    track_summary(&mut tracks, "EmitterSkewX", &emitter.emitter_skew_x);
    track_summary(&mut tracks, "EmitterSkewY", &emitter.emitter_skew_y);
    track_summary(&mut tracks, "ParticleDuration", &emitter.particle_duration);
    track_summary(&mut tracks, "SystemRed", &emitter.system_red);
    track_summary(&mut tracks, "SystemGreen", &emitter.system_green);
    track_summary(&mut tracks, "SystemBlue", &emitter.system_blue);
    track_summary(&mut tracks, "SystemAlpha", &emitter.system_alpha);
    track_summary(&mut tracks, "SystemBrightness", &emitter.system_brightness);
    track_summary(&mut tracks, "LaunchSpeed", &emitter.launch_speed);
    track_summary(&mut tracks, "LaunchAngle", &emitter.launch_angle);
    track_summary(&mut tracks, "ParticleRed", &emitter.particle_red);
    track_summary(&mut tracks, "ParticleGreen", &emitter.particle_green);
    track_summary(&mut tracks, "ParticleBlue", &emitter.particle_blue);
    track_summary(&mut tracks, "ParticleAlpha", &emitter.particle_alpha);
    track_summary(
        &mut tracks,
        "ParticleBrightness",
        &emitter.particle_brightness,
    );
    track_summary(
        &mut tracks,
        "ParticleSpinAngle",
        &emitter.particle_spin_angle,
    );
    track_summary(
        &mut tracks,
        "ParticleSpinSpeed",
        &emitter.particle_spin_speed,
    );
    track_summary(&mut tracks, "ParticleScale", &emitter.particle_scale);
    track_summary(&mut tracks, "ParticleStretch", &emitter.particle_stretch);
    track_summary(&mut tracks, "CollisionReflect", &emitter.collision_reflect);
    track_summary(&mut tracks, "CollisionSpin", &emitter.collision_spin);
    track_summary(&mut tracks, "ClipTop", &emitter.clip_top);
    track_summary(&mut tracks, "ClipBottom", &emitter.clip_bottom);
    track_summary(&mut tracks, "ClipLeft", &emitter.clip_left);
    track_summary(&mut tracks, "ClipRight", &emitter.clip_right);
    track_summary(&mut tracks, "AnimationRate", &emitter.animation_rate);
    tracks
}

pub fn trail_tracks(trail: &Trail) -> Vec<TrackSummary<'_>> {
    let mut tracks = Vec::new();
    track_summary(&mut tracks, "WidthOverLength", &trail.width_over_length);
    track_summary(&mut tracks, "WidthOverLife", &trail.width_over_life);
    track_summary(&mut tracks, "AlphaOverLength", &trail.alpha_over_length);
    track_summary(&mut tracks, "AlphaOverLife", &trail.alpha_over_life);
    tracks
}

pub fn emitter_track_count(emitter: &ParticlesEmitter) -> usize {
    emitter_tracks(emitter).len()
}

fn emitter_track_node_count(emitter: &ParticlesEmitter) -> usize {
    emitter_tracks(emitter)
        .into_iter()
        .map(|track| track.nodes)
        .sum::<usize>()
        + emitter
            .field
            .iter()
            .chain(emitter.system_field.iter())
            .flatten()
            .flat_map(|field| [&field.x, &field.y])
            .filter_map(Option::as_ref)
            .map(Vec::len)
            .sum::<usize>()
}

pub fn trail_track_node_count(trail: &Trail) -> usize {
    trail_tracks(trail)
        .into_iter()
        .map(|track| track.nodes)
        .sum()
}

pub fn decode_document(name: &str, bytes: &[u8]) -> Result<ParticleDocument, DocumentError> {
    let lower = name.to_ascii_lowercase();
    if let Ok(text) = std::str::from_utf8(bytes) {
        let text = text.trim_start_matches('\u{feff}');
        if lower.ends_with(".particle.xml") && text.trim().is_empty() {
            return ParticleDocument::blank_particle().parse_edit("");
        }
        if looks_like_xml(text) {
            if text.contains("<Emitter") {
                return ParticleDocument::blank_particle().parse_edit(text);
            }
            if is_trail_path(&lower) || looks_like_trail_xml(text) {
                return xml::parse_trail_xml(text)
                    .map(|trail| ParticleDocument::Trail {
                        trail,
                        layout: Layout::pc(),
                    })
                    .map_err(|e| DocumentError::Codec(e.to_string()));
            }
            return Err(DocumentError::UnknownXml);
        }
    }
    let read_trail = || {
        trail::decode_trail_with_format(bytes).map(|(trail, format)| ParticleDocument::Trail {
            trail,
            layout: Layout::new(format),
        })
    };
    if is_trail_path(&lower) {
        return read_trail().map_err(|error| DocumentError::Codec(error.to_string()));
    }
    decode_with_format(bytes)
        .map(|(particles, format)| ParticleDocument::Particle {
            particles,
            layout: Layout::new(format),
        })
        .or_else(|particle_error| {
            if lower.ends_with(".xml.compiled") || lower.ends_with(".particle.compiled") {
                return Err(DocumentError::Codec(particle_error.to_string()));
            }
            read_trail().map_err(|trail_error| DocumentError::InvalidBinary {
                particle: particle_error.to_string(),
                trail: trail_error.to_string(),
            })
        })
}

fn is_trail_path(lower: &str) -> bool {
    [".trail", ".trail.xml", ".trail.compiled"]
        .iter()
        .any(|suffix| lower.ends_with(suffix))
}

fn looks_like_xml(text: &str) -> bool {
    let trimmed = text.trim_start_matches('\u{feff}').trim_start();
    trimmed.starts_with('<')
}

/// Only route generic XML to this editor when it contains a particle or trail.
pub fn is_particle_xml(name: &str, text: &str) -> bool {
    looks_like_xml(text)
        && (text.contains("<Emitter")
            || is_trail_path(&name.to_ascii_lowercase())
            || looks_like_trail_xml(text))
}

fn looks_like_trail_xml(text: &str) -> bool {
    [
        "<MaxPoints",
        "<MinPointDistance",
        "<WidthOverLength",
        "<WidthOverLife",
        "<AlphaOverLength",
        "<AlphaOverLife",
    ]
    .iter()
    .any(|tag| text.contains(tag))
}

pub fn document_stem(name: &str) -> String {
    let mut stem = name.to_string();
    for suffix in [
        ".xml.compiled",
        ".particle.compiled",
        ".trail.compiled",
        ".particle.xml",
        ".trail.xml",
        ".compiled",
        ".particle",
        ".trail",
        ".xml",
    ] {
        if stem.to_ascii_lowercase().ends_with(suffix) {
            stem.truncate(stem.len() - suffix.len());
            break;
        }
    }
    if stem.is_empty() {
        "untitled".to_string()
    } else {
        stem
    }
}

pub const fn version_code(version: ParticlesVersion) -> &'static str {
    match version {
        ParticlesVersion::PC => "pc",
        ParticlesVersion::Phone32 => "phone32",
        ParticlesVersion::Phone64 => "phone64",
        ParticlesVersion::Console => "console",
    }
}

pub fn parse_version(value: &str) -> ParticlesVersion {
    match value {
        "phone32" => ParticlesVersion::Phone32,
        "phone64" => ParticlesVersion::Phone64,
        "console" => ParticlesVersion::Console,
        _ => ParticlesVersion::PC,
    }
}

pub const fn version_label(version: ParticlesVersion) -> &'static str {
    match version {
        ParticlesVersion::PC => "PC · 32-bit",
        ParticlesVersion::Phone32 => "Mobile · 32-bit",
        ParticlesVersion::Phone64 => "Mobile · 64-bit",
        ParticlesVersion::Console => "PS3 / Xbox 360",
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

    #[test]
    fn detects_particle_and_trail_xml() {
        let particle = decode_document("test.xml", b"<Emitter><Name>A</Name></Emitter>").unwrap();
        assert!(matches!(particle, ParticleDocument::Particle { .. }));

        let trail = decode_document("test.trail.xml", b"<MaxPoints>20</MaxPoints>").unwrap();
        assert!(matches!(trail, ParticleDocument::Trail { .. }));

        assert!(matches!(
            decode_document("unknown.xml", b"<Unknown />"),
            Err(DocumentError::UnknownXml)
        ));
        assert!(matches!(
            particle.parse_edit("<Sample/>"),
            Err(DocumentError::MissingEmitter)
        ));
        assert!(matches!(
            trail.parse_edit("<Sample/>"),
            Err(DocumentError::MissingTrailProperties)
        ));
    }

    #[test]
    fn output_names_do_not_stack_extensions() {
        assert_eq!(document_stem("fire.particle.compiled"), "fire");
        assert_eq!(document_stem("ice.trail.xml"), "ice");
    }

    #[test]
    fn summary_counts_track_nodes() {
        let emitter = ParticlesEmitter {
            spawn_rate: Some(vec![ParticlesTrackNode::default(); 3]),
            particle_scale: Some(vec![ParticlesTrackNode::default(); 2]),
            ..Default::default()
        };
        assert_eq!(emitter_track_count(&emitter), 2);
        assert_eq!(emitter_track_node_count(&emitter), 5);
    }

    #[test]
    fn compiled_layout_detection_roundtrips_all_versions() {
        let particles = Particles {
            emitters: vec![ParticlesEmitter {
                name: Some("Test".to_string()),
                image: Some("12".to_string()),
                ..Default::default()
            }],
        };
        for expected in [
            ParticlesVersion::PC,
            ParticlesVersion::Phone32,
            ParticlesVersion::Phone64,
            ParticlesVersion::Console,
        ] {
            let bytes = particle_codec::encode(&particles, expected).unwrap();
            let decoded = decode_document("test.compiled", &bytes).unwrap();
            let ParticleDocument::Particle { .. } = decoded else {
                panic!("expected Particle document");
            };
            assert_eq!(decoded.version(), expected);
        }
    }

    #[test]
    fn trail_curves_and_empty_particle_are_editable_roundtrips() {
        let trail = ParticleDocument::blank_trail()
            .parse_edit("<MaxPoints>42</MaxPoints><MinPointDistance>2.5</MinPointDistance><WidthOverLength>1</WidthOverLength>")
            .unwrap();
        assert_eq!(document_summary(&trail).track_nodes, 1);
        let decoded = decode_document("tracks.trail.compiled", &trail.encode().unwrap()).unwrap();
        assert_eq!(
            decoded.normalized_xml().unwrap(),
            trail.normalized_xml().unwrap()
        );
        assert!(decoded.parse_edit("<Emitter/>").is_err());

        let empty = ParticleDocument::blank_particle().parse_edit("").unwrap();
        let reopened = decode_document(
            "empty.particle.xml",
            empty.normalized_xml().unwrap().as_bytes(),
        )
        .unwrap();
        assert_eq!(document_summary(&reopened).count, 0);
    }

    #[test]
    fn trail_in_a_particle_filename_does_not_override_the_compiled_suffix() {
        let xml = concat!(
            "<Emitter><Name>Snow</Name><EmitterType>Circle</EmitterType>",
            "<FullScreen>1</FullScreen><SpawnRate>1 Bounce 5,80</SpawnRate></Emitter>"
        );
        let mut source = decode_document("SnowPeaTrail.xml", xml.as_bytes()).unwrap();
        assert!(source.set_version(ParticlesVersion::Console));
        let bytes = source.encode().unwrap();
        let direct = xml::parse_particles_xml_for_version(xml, ParticlesVersion::Console).unwrap();
        assert_eq!(
            bytes,
            particle_codec::encode(&direct, ParticlesVersion::Console).unwrap()
        );
        let console = particle_codec::decode_console(&bytes).unwrap();
        assert_eq!(console.emitters[0].emitter_type, Some(0));
        assert_eq!(console.emitters[0].particle_flags, 512);
        assert_eq!(
            console.emitters[0].spawn_rate.as_ref().unwrap()[0].curve_type,
            Some(9)
        );
        for path in [
            "SnowPeaTrail.xml.compiled",
            "Fireball_Trail.xml.compiled",
            "trail/Effect.xml.compiled",
            "TRAILS.PARTICLE.COMPILED",
        ] {
            let decoded = decode_document(path, &bytes).unwrap();
            assert!(matches!(decoded, ParticleDocument::Particle { .. }));
            assert_eq!(decoded.version(), ParticlesVersion::Console);
            let changed = decoded
                .parse_edit(&decoded.normalized_xml().unwrap().replace("Snow", "Rain"))
                .unwrap();
            let out = changed.encode().unwrap();
            assert_eq!(
                particle_codec::decode_console(&out).unwrap().emitters[0]
                    .name
                    .as_deref(),
                Some("Rain")
            );
        }
        assert!(!is_particle_xml("TrailDescription.xml", "<Other/>"));
        assert_eq!(
            source.output_name("SnowPeaTrail.xml.compiled", true),
            "SnowPeaTrail.xml.compiled"
        );
        assert_eq!(
            source.output_name("SnowPeaTrail.xml", true),
            "SnowPeaTrail.xml.compiled"
        );
        assert_eq!(
            source.output_name("SnowPeaTrail.xml.compiled", false),
            "SnowPeaTrail.xml"
        );
    }

    #[test]
    fn keeps_the_source_wrapper_when_returning_to_a_console_trail() {
        let format = ParticlesFormat::new(ParticlesVersion::Console).with_compression(true);
        let trail = Trail {
            max_points: 20,
            min_point_distance: 3.0,
            ..Trail::default()
        };
        let input = trail::encode_trail_with_format(&trail, &format).unwrap();
        let mut doc = decode_document("Ice.trail.compiled", &input).unwrap();
        assert_eq!(doc.version(), ParticlesVersion::Console);
        assert!(!doc.set_version(ParticlesVersion::Phone64));
        assert!(doc.set_version(ParticlesVersion::PC));
        assert_eq!(&doc.encode().unwrap()[..4], &[0xd4, 0xfe, 0xad, 0xde]);
        doc.set_version(ParticlesVersion::Console);
        let changed = doc
            .parse_edit("<MaxPoints>32</MaxPoints><WidthOverLength>10 2</WidthOverLength>")
            .unwrap();
        let (output, format) = trail::decode_trail_with_format(&changed.encode().unwrap()).unwrap();
        assert_eq!(output.max_points, 32);
        assert_eq!(format.version(), ParticlesVersion::Console);
        assert!(format.is_compressed());
        assert_eq!(doc.output_name("Ice.trail", true), "Ice.trail.compiled");
        assert_eq!(doc.output_name("Ice.trail.compiled", false), "Ice.trail");
    }
}
