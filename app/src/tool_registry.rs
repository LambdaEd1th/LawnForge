use lawnforge_handoff::ToolKind;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ToolDescriptor {
    pub kind: ToolKind,
    pub slug: &'static str,
    pub label: &'static str,
    pub library: &'static str,
    pub family: Family,
    pub tags: &'static [&'static str],
    pub experimental: bool,
}

impl ToolDescriptor {
    pub(crate) fn for_kind(kind: ToolKind) -> Self {
        TOOLS
            .into_iter()
            .find(|tool| tool.kind == kind)
            .expect("registered tool")
    }

    pub(crate) fn open_label(self, lang: crate::i18n::I18n) -> String {
        let key = if self.experimental {
            "home-open-experimental-tool"
        } else {
            "home-open-tool"
        };
        lang.with_tool(key, self.label)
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
        kind: ToolKind::Rsb,
        slug: "rsb",
        label: "RSB Archive",
        library: "rsb-archive",
        family: Family::Archives,
        tags: &["Archive", "zlib", "PTX", "OBB", "RSG"],
        experimental: false,
    },
    ToolDescriptor {
        kind: ToolKind::RsbPatch,
        slug: "rsb-patch",
        label: "RSB Patch",
        library: "rsb-patch",
        family: Family::Archives,
        tags: &["RSBP", "VCDIFF", "MD5", "patch", "rsbpatch"],
        experimental: false,
    },
    ToolDescriptor {
        kind: ToolKind::Pak,
        slug: "pak",
        label: "PAK Archive",
        library: "pak-archive",
        family: Family::Archives,
        tags: &["Archive", "XOR", "XCTD"],
        experimental: false,
    },
    ToolDescriptor {
        kind: ToolKind::Dzip,
        slug: "dzip",
        label: "DZip Archive",
        library: "dzip-archive",
        family: Family::Archives,
        tags: &["Archive", "DZ", "Volumes"],
        experimental: false,
    },
    ToolDescriptor {
        kind: ToolKind::Smf,
        slug: "smf",
        label: "SMF Container",
        library: "smf-container",
        family: Family::Data,
        tags: &["zlib", "32/64-bit", "MD5 Tag"],
        experimental: false,
    },
    ToolDescriptor {
        kind: ToolKind::CompiledText,
        slug: "compiled-text",
        label: "Compiled Text",
        library: "compiled-text",
        family: Family::Data,
        tags: &["Rijndael", "Base64", "SMF", "ctxt", "compiledtext", "txt"],
        experimental: false,
    },
    ToolDescriptor {
        kind: ToolKind::CryptData,
        slug: "crypt-data",
        label: "Crypt-Data",
        library: "crypt-data",
        family: Family::Data,
        tags: &["CRYPT_RES", "XOR", "Local", "cdat", "cryptdata"],
        experimental: false,
    },
    ToolDescriptor {
        kind: ToolKind::Rton,
        slug: "rton",
        label: "RTON Editor",
        library: "serde-rton",
        family: Family::Data,
        tags: &["Tree", "Text", "Hex", "json", "yaml", "yml", "toml"],
        experimental: false,
    },
    ToolDescriptor {
        kind: ToolKind::Pam,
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
        kind: ToolKind::Particle,
        slug: "particle",
        label: "Particle Editor",
        library: "particle-codec",
        family: Family::Motion,
        tags: &["Emitters", "Curves", "XML", "trail", "PS3", "Xbox 360"],
        experimental: false,
    },
    ToolDescriptor {
        kind: ToolKind::Reanim,
        slug: "reanim",
        label: "REANIM Editor",
        library: "reanim-codec",
        family: Family::Motion,
        tags: &[
            "Timeline",
            "Transform",
            "XFL",
            "XML",
            "PS3",
            "Xbox 360",
            "json",
            "yaml",
            "yml",
            "toml",
        ],
        experimental: false,
    },
    ToolDescriptor {
        kind: ToolKind::Wem,
        slug: "wem",
        label: "WEM Audio",
        library: "wwise-wem",
        family: Family::Audio,
        tags: &[
            "Playback",
            "Vorbis",
            "WAV",
            "Ogg",
            "OGA",
            "Opus",
            "PTADPCM",
            "IMA ADPCM",
            "AAC",
            "M4A",
            "MP4",
        ],
        experimental: false,
    },
    ToolDescriptor {
        kind: ToolKind::Bnk,
        slug: "bnk",
        label: "BNK Studio",
        library: "wwise-bnk",
        family: Family::Audio,
        tags: &["SoundBank", "HIRC", "WEM"],
        experimental: true,
    },
    ToolDescriptor {
        kind: ToolKind::Newton,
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
    use lawnforge_handoff::ToolKind;

    #[test]
    fn tools_follow_the_handoff_order() {
        assert_eq!(TOOLS.map(|tool| tool.kind), ToolKind::ALL);
    }

    #[test]
    fn tool_ids_are_unique_and_cover_every_group() {
        assert_eq!(TOOLS.len(), ToolKind::ALL.len());
        for (index, tool) in TOOLS.iter().enumerate() {
            assert_eq!(super::ToolDescriptor::for_kind(tool.kind), *tool);
            assert!(
                TOOLS[..index]
                    .iter()
                    .all(|other| other.slug != tool.slug && other.kind != tool.kind)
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
