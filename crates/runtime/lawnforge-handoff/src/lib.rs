//! Framework-independent format routing and files for in-memory handoffs.
use std::sync::Arc;

mod entry;
mod text;
pub use entry::{AudioFormat, EntryAction};
pub use text::TextEncoding;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolKind {
    Rsb,
    RsbPatch,
    Pak,
    Dzip,
    Smf,
    CompiledText,
    CryptData,
    Rton,
    Pam,
    Particle,
    Reanim,
    Wem,
    Bnk,
    Newton,
}

impl ToolKind {
    pub const ALL: [Self; 14] = [
        Self::Rsb,
        Self::RsbPatch,
        Self::Pak,
        Self::Dzip,
        Self::Smf,
        Self::CompiledText,
        Self::CryptData,
        Self::Rton,
        Self::Pam,
        Self::Particle,
        Self::Reanim,
        Self::Wem,
        Self::Bnk,
        Self::Newton,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Rsb => "RSB",
            Self::RsbPatch => "RSB Patch",
            Self::Pak => "PAK",
            Self::Dzip => "DZIP",
            Self::Smf => "SMF",
            Self::CompiledText => "Compiled Text",
            Self::CryptData => "CryptData",
            Self::Rton => "RTON",
            Self::Pam => "PAM",
            Self::Particle => "Particle",
            Self::Reanim => "Reanim",
            Self::Wem => "WEM",
            Self::Bnk => "BNK",
            Self::Newton => "NEWTON",
        }
    }

    pub fn is_archive(self) -> bool {
        matches!(self, Self::Rsb | Self::Pak | Self::Dzip | Self::Bnk)
    }

    pub fn from_path(path: &str) -> Option<Self> {
        Self::from_name(&path.rsplit(['/', '\\']).next()?.to_ascii_lowercase())
    }

    fn from_name(path: &str) -> Option<Self> {
        let (stem, extension) = path.rsplit_once('.')?;
        let variant = stem.rsplit_once('.').map(|(_, subtype)| subtype);
        match (variant, extension) {
            (Some("reanim"), "compiled") => return Some(Self::Reanim),
            (Some("xml" | "particle" | "trail"), "compiled")
            | (Some("particle" | "trail"), "xml") => return Some(Self::Particle),
            (_, "json" | "yaml" | "yml" | "toml") => {
                return match variant {
                    Some("pam") => Some(Self::Pam),
                    Some("reanim") => Some(Self::Reanim),
                    Some("newton") => Some(Self::Newton),
                    Some("rton") => Some(Self::Rton),
                    _ => None,
                };
            }
            _ => {}
        }
        match extension {
            "rsb" | "obb" => Some(Self::Rsb),
            "patch" | "rsbp" | "rsbpatch" => Some(Self::RsbPatch),
            "pak" | "zip" => Some(Self::Pak),
            "dz" | "dzip" => Some(Self::Dzip),
            "smf" => Some(Self::Smf),
            "ctxt" | "compiledtext" | "compiled" | "txt" => Some(Self::CompiledText),
            "crypt" | "cryptdata" | "cdat" => Some(Self::CryptData),
            "rton" => Some(Self::Rton),
            "pam" => Some(Self::Pam),
            "particle" | "trail" => Some(Self::Particle),
            "reanim" => Some(Self::Reanim),
            "wem" | "wav" | "ogg" | "oga" | "aac" | "m4a" | "mp4" => Some(Self::Wem),
            "bnk" => Some(Self::Bnk),
            "newton" => Some(Self::Newton),
            _ => None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct ToolFile {
    pub name: String,
    pub bytes: Arc<Vec<u8>>,
}

impl ToolFile {
    pub fn new(name: impl Into<String>, bytes: Vec<u8>) -> Self {
        Self {
            name: name.into(),
            bytes: Arc::new(bytes),
        }
    }

    /// The PAM loader picks its animation by extension. A manifest or binary
    /// header may have identified the file even when its name did not.
    pub fn ensure_pam_extension(&mut self) {
        if !self.name.rsplit_once('.').is_some_and(|(_, ext)| {
            matches!(
                ext.to_ascii_lowercase().as_str(),
                "pam" | "json" | "yaml" | "yml" | "toml"
            )
        }) {
            self.name.push_str(".pam");
        }
    }

    pub fn into_bytes(self) -> (String, Vec<u8>) {
        (self.name, Arc::unwrap_or_clone(self.bytes))
    }

    pub fn leaf_name(&self) -> &str {
        self.name
            .rsplit(['/', '\\'])
            .find(|part| !part.is_empty())
            .unwrap_or(&self.name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn routes_compound_extensions_before_generic_containers() {
        assert_eq!(ToolKind::from_path("PLANT.PAM"), Some(ToolKind::Pam));
        assert_eq!(ToolKind::from_path("plant.pam.yaml"), Some(ToolKind::Pam));
        assert_eq!(
            ToolKind::from_path("zombie.reanim.compiled"),
            Some(ToolKind::Reanim)
        );
        assert_eq!(
            ToolKind::from_path("effect.xml.compiled"),
            Some(ToolKind::Particle)
        );
        for name in [
            "snow.PARTICLE.XML",
            "snow.particle.compiled",
            "smoke.trail.compiled",
            "smoke.trail",
        ] {
            assert_eq!(ToolKind::from_path(name), Some(ToolKind::Particle));
        }
        for name in ["walk.reanim.json", "walk.reanim.yml", "walk.reanim.toml"] {
            assert_eq!(ToolKind::from_path(name), Some(ToolKind::Reanim));
        }
        assert_eq!(
            ToolKind::from_path("lawnstrings.txt.compiled"),
            Some(ToolKind::CompiledText)
        );
        assert_eq!(ToolKind::from_path("patch.rsbp"), Some(ToolKind::RsbPatch));
        assert_eq!(ToolKind::from_path("data.cdat"), Some(ToolKind::CryptData));
        assert_eq!(
            ToolKind::from_path("unknown.json"),
            None,
            "ambiguous schemas require Open with"
        );
        assert_eq!(
            ToolKind::from_path("atlas.ptx"),
            None,
            "textures use resource preview"
        );
    }

    #[test]
    fn extracted_name_keeps_the_path_and_exposes_a_download_basename() {
        let file = ToolFile::new("data\\strings\\config.txt", b"lawnforge".to_vec());
        assert_eq!(file.leaf_name(), "config.txt");
        assert_eq!(
            file.into_bytes(),
            ("data\\strings\\config.txt".into(), b"lawnforge".to_vec())
        );
    }
}
