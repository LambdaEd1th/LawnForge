//! Framework-independent Particle/Trail workspace model.

use particle_codec::{
    Particles, ParticlesEmitter, ParticlesTrackNode, ParticlesVersion, decode_pc, decode_phone32,
    decode_phone64, encode, trail, trail::Trail, xml,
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
pub enum ParticleDocument {
    Particle {
        particles: Particles,
        version: ParticlesVersion,
    },
    Trail(Trail),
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
            version: ParticlesVersion::PC,
        }
    }

    pub fn blank_trail() -> Self {
        Self::Trail(Trail {
            max_points: 20,
            min_point_distance: 1.0,
            trail_flags: 0,
            image: None,
            width_over_length: None,
            width_over_life: None,
            alpha_over_length: None,
            alpha_over_life: None,
        })
    }

    pub fn parse_edit(&self, source: &str) -> Result<Self, DocumentError> {
        match self {
            Self::Particle { version, .. } => {
                if !source.trim().is_empty() && !source.contains("<Emitter") {
                    return Err(DocumentError::MissingEmitter);
                }
                xml::parse_particles_xml(source)
                    .map(|particles| Self::Particle {
                        particles,
                        version: *version,
                    })
                    .map_err(|error| DocumentError::Codec(error.to_string()))
            }
            Self::Trail(_) => {
                if !looks_like_trail_xml(source) {
                    return Err(DocumentError::MissingTrailProperties);
                }
                xml::parse_trail_xml(source)
                    .map(Self::Trail)
                    .map_err(|error| DocumentError::Codec(error.to_string()))
            }
        }
    }

    pub fn output_name(&self, source_name: &str, compiled: bool) -> String {
        let stem = document_stem(source_name);
        let kind = if matches!(self, Self::Trail(_)) {
            "trail"
        } else {
            "particle"
        };
        let extension = if compiled { "compiled" } else { "xml" };
        format!("{stem}.{kind}.{extension}")
    }

    pub const fn kind_label(&self) -> &'static str {
        match self {
            Self::Particle { .. } => "PARTICLE",
            Self::Trail(_) => "TRAIL",
        }
    }

    pub fn normalized_xml(&self) -> Result<String, String> {
        match self {
            Self::Particle { particles, .. } => {
                xml::format_particles_xml(particles).map_err(|error| error.to_string())
            }
            Self::Trail(trail) => xml::format_trail_xml(trail).map_err(|error| error.to_string()),
        }
    }

    pub fn encode(&self) -> Result<Vec<u8>, String> {
        match self {
            Self::Particle { particles, version } => {
                encode(particles, *version).map_err(|error| error.to_string())
            }
            Self::Trail(trail) => trail::encode_trail(trail).map_err(|error| error.to_string()),
        }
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
        ParticleDocument::Particle { particles, version } => DocumentSummary {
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
            format_label: version_label(*version).to_string(),
        },
        ParticleDocument::Trail(trail) => DocumentSummary {
            subtitle_key: "animation.max-points",
            count: trail.max_points.max(0) as usize,
            track_nodes: trail_track_node_count(trail),
            images: usize::from(trail.image.is_some()),
            format_label: "Trail".to_string(),
        },
    }
}

#[derive(Clone)]
pub struct TrackSummary<'a> {
    pub points: &'a [ParticlesTrackNode],
    pub name: &'static str,
    pub nodes: usize,
    pub preview: String,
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
        preview: xml::format_track_nodes(nodes),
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
    if lower.ends_with(".particle.xml")
        && std::str::from_utf8(bytes)
            .is_ok_and(|text| text.trim_start_matches('\u{feff}').trim().is_empty())
    {
        return Ok(ParticleDocument::Particle {
            particles: Particles {
                emitters: Vec::new(),
            },
            version: ParticlesVersion::PC,
        });
    }
    if let Ok(text) = std::str::from_utf8(bytes)
        && looks_like_xml(text)
    {
        if text.contains("<Emitter") {
            return xml::parse_particles_xml(text)
                .map(|particles| ParticleDocument::Particle {
                    particles,
                    version: ParticlesVersion::PC,
                })
                .map_err(|error| DocumentError::Codec(error.to_string()));
        }
        if lower.contains("trail") || looks_like_trail_xml(text) {
            return xml::parse_trail_xml(text)
                .map(ParticleDocument::Trail)
                .map_err(|error| DocumentError::Codec(error.to_string()));
        }
        return Err(DocumentError::UnknownXml);
    }

    if lower.contains("trail") {
        return trail::decode_trail(bytes)
            .map(ParticleDocument::Trail)
            .map_err(|error| DocumentError::Codec(error.to_string()));
    }

    decode_particle_binary(bytes).or_else(|particle_error| {
        trail::decode_trail(bytes)
            .map(ParticleDocument::Trail)
            .map_err(|trail_error| DocumentError::InvalidBinary {
                particle: particle_error,
                trail: trail_error.to_string(),
            })
    })
}

fn decode_particle_binary(bytes: &[u8]) -> Result<ParticleDocument, String> {
    if let Ok(particles) = decode_pc(bytes) {
        return Ok(ParticleDocument::Particle {
            particles,
            version: ParticlesVersion::PC,
        });
    }
    if let Ok(particles) = decode_phone32(bytes) {
        return Ok(ParticleDocument::Particle {
            particles,
            version: ParticlesVersion::Phone32,
        });
    }
    decode_phone64(bytes)
        .map(|particles| ParticleDocument::Particle {
            particles,
            version: ParticlesVersion::Phone64,
        })
        .map_err(|error| error.to_string())
}

fn looks_like_xml(text: &str) -> bool {
    let trimmed = text.trim_start_matches('\u{feff}').trim_start();
    trimmed.starts_with('<')
}

/// Only route generic XML to this editor when it contains a particle or trail.
pub fn is_particle_xml(name: &str, text: &str) -> bool {
    looks_like_xml(text)
        && (text.contains("<Emitter")
            || name.to_ascii_lowercase().contains("trail")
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
        ".particle.compiled",
        ".trail.compiled",
        ".particle.xml",
        ".trail.xml",
        ".compiled",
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
    }
}

pub fn parse_version(value: &str) -> ParticlesVersion {
    match value {
        "phone32" => ParticlesVersion::Phone32,
        "phone64" => ParticlesVersion::Phone64,
        _ => ParticlesVersion::PC,
    }
}

pub const fn version_label(version: ParticlesVersion) -> &'static str {
    match version {
        ParticlesVersion::PC => "PC · 32-bit",
        ParticlesVersion::Phone32 => "Mobile · 32-bit",
        ParticlesVersion::Phone64 => "Mobile · 64-bit",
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
        assert!(matches!(trail, ParticleDocument::Trail(_)));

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
        ] {
            let bytes = encode(&particles, expected).unwrap();
            let decoded = decode_document("test.compiled", &bytes).unwrap();
            let ParticleDocument::Particle { version, .. } = decoded else {
                panic!("expected Particle document");
            };
            assert_eq!(version, expected);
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
}
