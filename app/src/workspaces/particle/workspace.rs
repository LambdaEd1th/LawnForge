use crate::i18n::{Message, message};
use crate::workspaces::animation::workspace::{Model, Selection, Tab, Workspace};
use particle_tool::model::{self, ParticleDocument};

pub(crate) type ParticleWorkspace = Workspace<ParticleDocument>;
pub(super) type DocumentTab = Tab<ParticleDocument>;

impl From<model::DocumentError> for Message {
    fn from(error: model::DocumentError) -> Self {
        use model::DocumentError::*;
        match error {
            MissingEmitter => message!("animation.missing-emitter"),
            MissingTrailProperties => message!("animation.missing-trail-properties"),
            UnknownXml => message!("animation.unknown-xml"),
            Codec(detail) => Self::Detail(detail),
            InvalidBinary { particle, trail } => message!(
                "animation.invalid-binary",
                particle = particle,
                trail = trail
            ),
        }
    }
}

impl Model for ParticleDocument {
    const TITLE: &'static str = "Particle";
    const LOG: &'static str = "PARTICLE";
    const FORMAT: &'static str = "XML";
    const ACCEPT: &'static str =
        ".particle,.trail,.compiled,.xml,text/xml,application/xml,application/octet-stream";

    fn decode(name: &str, bytes: &[u8]) -> Result<Self, Message> {
        model::decode_document(name, bytes).map_err(Message::from)
    }
    fn apply(&self, draft: &str) -> Result<Self, Message> {
        self.parse_edit(draft).map_err(Message::from)
    }
    fn source(&self) -> Result<String, Message> {
        self.normalized_xml().map_err(Message::from)
    }
    fn encode(&self) -> Result<Vec<u8>, String> {
        ParticleDocument::encode(self)
    }
    fn output_name(&self, source_name: &str, compiled: bool) -> String {
        ParticleDocument::output_name(self, source_name, compiled)
    }

    fn clamp(&self, selected: Selection) -> Selection {
        let main = match self {
            Self::Particle { particles, .. } => selected
                .main
                .min(particles.emitters.len().saturating_sub(1)),
            Self::Trail { .. } => 0,
        };
        Selection { main, frame: 0 }
    }
}

impl ParticleWorkspace {
    pub(crate) fn blank(self, trail: bool) {
        if trail {
            self.new_document(
                "untitled.trail.xml",
                ParticleDocument::blank_trail(),
                nsh_core::t!("animation.trail-created"),
            );
        } else {
            self.new_document(
                "untitled.particle.xml",
                ParticleDocument::blank_particle(),
                nsh_core::t!("animation.particle-created"),
            );
        }
    }
}
