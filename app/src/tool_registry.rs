use crate::navigation::AppRoute;
use lawnforge_handoff::ToolKind;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ToolDescriptor {
    pub route: AppRoute,
    pub slug: &'static str,
    pub label: &'static str,
    pub library: &'static str,
    pub family: Family,
    pub tags: &'static [&'static str],
    pub experimental: bool,
}

impl ToolDescriptor {
    pub(crate) fn open_label(self, lang: crate::i18n::I18n) -> String {
        let key = if self.experimental {
            "home-open-experimental-tool"
        } else {
            "home-open-tool"
        };
        lang.with_tool(key, self.label)
    }

    pub(crate) fn kind(self) -> ToolKind {
        ToolKind::ALL
            .into_iter()
            .find(|kind| AppRoute::from(*kind) == self.route)
            .expect("every registered tool has a handoff route")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Family {
    Archives,
    Data,
    Motion,
    Audio,
}

impl Family {
    pub(crate) const ALL: [Self; 4] = [Self::Archives, Self::Data, Self::Motion, Self::Audio];

    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::Archives => "tools-archives",
            Self::Data => "tools-data",
            Self::Motion => "tools-motion",
            Self::Audio => "tools-audio",
        }
    }
}

pub(crate) const TOOLS: [ToolDescriptor; 14] = [
    ToolDescriptor {
        route: AppRoute::Rsb,
        slug: "rsb",
        label: "RSB Archive",
        library: "rsb-archive",
        family: Family::Archives,
        tags: &["Archive", "zlib", "PTX", "OBB", "RSG"],
        experimental: false,
    },
    ToolDescriptor {
        route: AppRoute::RsbPatch,
        slug: "rsb-patch",
        label: "RSB Patch",
        library: "rsb-patch",
        family: Family::Archives,
        tags: &["RSBP", "VCDIFF", "MD5", "patch", "rsbpatch"],
        experimental: false,
    },
    ToolDescriptor {
        route: AppRoute::Pak,
        slug: "pak",
        label: "PAK Archive",
        library: "pak-archive",
        family: Family::Archives,
        tags: &["Archive", "XOR", "ZIP"],
        experimental: false,
    },
    ToolDescriptor {
        route: AppRoute::Dzip,
        slug: "dzip",
        label: "DZip Archive",
        library: "dzip-archive",
        family: Family::Archives,
        tags: &["Archive", "DZ", "Volumes"],
        experimental: false,
    },
    ToolDescriptor {
        route: AppRoute::Smf,
        slug: "smf",
        label: "SMF Container",
        library: "smf-container",
        family: Family::Data,
        tags: &["zlib", "32/64-bit", "MD5 Tag"],
        experimental: false,
    },
    ToolDescriptor {
        route: AppRoute::CompiledText,
        slug: "compiled-text",
        label: "Compiled Text",
        library: "compiled-text",
        family: Family::Data,
        tags: &["Rijndael", "Base64", "SMF", "ctxt", "compiledtext", "txt"],
        experimental: false,
    },
    ToolDescriptor {
        route: AppRoute::CryptData,
        slug: "crypt-data",
        label: "Crypt-Data",
        library: "crypt-data",
        family: Family::Data,
        tags: &["CRYPT_RES", "XOR", "Local", "cdat", "cryptdata"],
        experimental: false,
    },
    ToolDescriptor {
        route: AppRoute::Rton,
        slug: "rton",
        label: "RTON Editor",
        library: "serde-rton",
        family: Family::Data,
        tags: &["Tree", "Text", "Hex", "json", "yaml", "yml", "toml"],
        experimental: false,
    },
    ToolDescriptor {
        route: AppRoute::Pam,
        slug: "pam",
        label: "PAM Editor",
        library: "pam-codec",
        family: Family::Motion,
        tags: &[
            "WGPU Preview",
            "Timeline",
            "Export",
            "json",
            "yaml",
            "yml",
            "toml",
            "png",
        ],
        experimental: false,
    },
    ToolDescriptor {
        route: AppRoute::Particle,
        slug: "particle",
        label: "Particle Editor",
        library: "particle-codec",
        family: Family::Motion,
        tags: &["Emitters", "Curves", "XML", "trail"],
        experimental: false,
    },
    ToolDescriptor {
        route: AppRoute::Reanim,
        slug: "reanim",
        label: "REANIM Editor",
        library: "reanim-codec",
        family: Family::Motion,
        tags: &[
            "Timeline",
            "Transform",
            "XFL",
            "json",
            "yaml",
            "yml",
            "toml",
        ],
        experimental: false,
    },
    ToolDescriptor {
        route: AppRoute::Wem,
        slug: "wem",
        label: "WEM Audio",
        library: "wem-audio",
        family: Family::Audio,
        tags: &[
            "Playback", "Vorbis", "WAV", "Ogg", "OGA", "AAC", "M4A", "MP4",
        ],
        experimental: false,
    },
    ToolDescriptor {
        route: AppRoute::Bnk,
        slug: "bnk",
        label: "BNK Archive",
        library: "bnk-archive",
        family: Family::Audio,
        tags: &["SoundBank", "HIRC", "WEM"],
        experimental: true,
    },
    ToolDescriptor {
        route: AppRoute::Newton,
        slug: "newton",
        label: "NEWTON Manifest",
        library: "newton-manifest",
        family: Family::Data,
        tags: &["Manifest", "JSON", "YAML", "YML", "TOML"],
        experimental: false,
    },
];

#[cfg(test)]
mod tests {
    use super::TOOLS;
    use crate::navigation::AppRoute;
    use lawnforge_handoff::ToolKind;

    #[test]
    fn tools_place_newton_after_audio() {
        assert_eq!(
            TOOLS.map(|tool| tool.route),
            [
                AppRoute::Rsb,
                AppRoute::RsbPatch,
                AppRoute::Pak,
                AppRoute::Dzip,
                AppRoute::Smf,
                AppRoute::CompiledText,
                AppRoute::CryptData,
                AppRoute::Rton,
                AppRoute::Pam,
                AppRoute::Particle,
                AppRoute::Reanim,
                AppRoute::Wem,
                AppRoute::Bnk,
                AppRoute::Newton,
            ]
        );
    }

    #[test]
    fn tool_ids_are_unique_and_cover_every_group() {
        assert_eq!(TOOLS.len(), ToolKind::ALL.len());
        for (index, tool) in TOOLS.iter().enumerate() {
            assert_eq!(AppRoute::from(tool.kind()), tool.route);
            assert!(
                TOOLS[..index]
                    .iter()
                    .all(|other| other.slug != tool.slug && other.route != tool.route)
            );
        }
        for family in super::Family::ALL {
            assert!(TOOLS.iter().any(|tool| tool.family == family));
        }
    }

    #[test]
    fn each_tool_names_its_format_library() {
        for library in crate::library_registry::LIBRARIES {
            assert_eq!(
                TOOLS
                    .iter()
                    .filter(|tool| tool.library == library.name)
                    .count(),
                1,
                "{}",
                library.name
            );
        }
    }
}
