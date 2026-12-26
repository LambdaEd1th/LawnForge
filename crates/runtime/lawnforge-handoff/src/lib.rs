//! Framework-independent format routing and files for in-memory handoffs.
use std::sync::Arc;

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

    pub fn from_path(path: &str) -> Option<Self> {
        let path = path.to_ascii_lowercase();
        if [".pam.json", ".pam.yaml", ".pam.yml", ".pam.toml"]
            .iter()
            .any(|extension| path.ends_with(extension))
        {
            return Some(Self::Pam);
        }
        if [
            ".reanim.compiled",
            ".reanim.json",
            ".reanim.yaml",
            ".reanim.yml",
            ".reanim.toml",
        ]
        .iter()
        .any(|extension| path.ends_with(extension))
        {
            return Some(Self::Reanim);
        }
        if [
            ".xml.compiled",
            ".particle.compiled",
            ".trail.compiled",
            ".particle.xml",
            ".trail.xml",
        ]
        .iter()
        .any(|extension| path.ends_with(extension))
        {
            return Some(Self::Particle);
        }
        if path.ends_with(".compiled.txt") {
            return Some(Self::CompiledText);
        }
        match path.rsplit('.').next()? {
            "rsb" | "obb" => Some(Self::Rsb),
            "patch" | "rsbp" | "rsbpatch" => Some(Self::RsbPatch),
            "pak" => Some(Self::Pak),
            "dz" | "dzip" => Some(Self::Dzip),
            "smf" => Some(Self::Smf),
            "ctxt" | "compiledtext" | "compiled" | "txt" => Some(Self::CompiledText),
            "crypt" | "cryptdata" | "cdat" => Some(Self::CryptData),
            "rton" => Some(Self::Rton),
            "pam" => Some(Self::Pam),
            "particle" | "trail" => Some(Self::Particle),
            "reanim" => Some(Self::Reanim),
            "wem" => Some(Self::Wem),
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
