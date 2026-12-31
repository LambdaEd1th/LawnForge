//! One policy for archive rows, context menus and opening extracted bytes.
use super::{ToolKind, Xbox360Ptx};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AudioFormat {
    Wav,
    Wem,
    Ogg,
    Flac,
    Mp3,
    Aac,
    M4a,
}

impl AudioFormat {
    pub fn label(self) -> &'static str {
        match self {
            Self::Wav => "WAV",
            Self::Wem => "WEM",
            Self::Ogg => "Ogg",
            Self::Flac => "FLAC",
            Self::Mp3 => "MP3",
            Self::Aac => "AAC",
            Self::M4a => "M4A",
        }
    }

    /// WEM requires a decode pass that determines the playable MIME type.
    pub fn playback_mime(self) -> Option<&'static str> {
        Some(match self {
            Self::Wav => "audio/wav",
            Self::Wem => return None,
            Self::Ogg => "audio/ogg",
            Self::Flac => "audio/flac",
            Self::Mp3 => "audio/mpeg",
            Self::Aac => "audio/aac",
            Self::M4a => "audio/mp4",
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntryAction {
    Image,
    Text,
    /// Explicit raw view. Never selected by path or header detection.
    Hex,
    Audio(AudioFormat),
    Tool(ToolKind),
    Archive,
    Unknown,
}

impl EntryAction {
    /// Cheap enough for virtual rows. Do not decompress a file to paint its icon.
    pub fn from_path(path: &str) -> Self {
        let name = path
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or(path)
            .to_ascii_lowercase();
        let extension = name.rsplit_once('.').map(|(_, ext)| ext);
        match extension {
            Some("wav" | "wave") => Self::Audio(AudioFormat::Wav),
            Some("ogg" | "oga" | "opus") => Self::Audio(AudioFormat::Ogg),
            Some("flac") => Self::Audio(AudioFormat::Flac),
            Some("mp3") => Self::Audio(AudioFormat::Mp3),
            Some("aac") => Self::Audio(AudioFormat::Aac),
            Some("m4a" | "mp4") => Self::Audio(AudioFormat::M4a),
            Some(
                "png" | "jpeg" | "jpg" | "webp" | "bmp" | "gif" | "ico" | "tif" | "tiff" | "dds",
            ) => Self::Image,
            Some("txt") if !name.ends_with(".compiled.txt") => Self::Text,
            Some("json" | "yaml" | "yml" | "toml") => match ToolKind::from_name(&name) {
                Some(kind @ (ToolKind::Pam | ToolKind::Reanim | ToolKind::Newton)) => {
                    Self::Tool(kind)
                }
                _ => Self::Text,
            },
            Some(
                "rsg" | "rsgp" | "zip" | "apk" | "rar" | "7z" | "tar" | "tgz" | "gz" | "xz" | "bz2",
            ) => Self::Archive,
            Some(ext) if ext.len() == 3 && ext.bytes().all(|b| b.is_ascii_digit()) => Self::Archive,
            _ => match ToolKind::from_name(&name) {
                Some(kind) if kind.can_open_from_archive() => Self::Tool(kind),
                Some(_) => Self::Archive,
                None => Self::Unknown,
            },
        }
    }

    /// Only inspect signatures when opening. Refuse renamed archives even when the
    /// suffix would normally select a tool. Specialized compiled formats can
    /// share an SMF header, so prefer their explicit filename.
    pub fn resolve(self, data: &[u8]) -> Self {
        let (detected, _) = Self::identify(data);
        match (self, detected) {
            (_, Self::Archive) => Self::Archive,
            (Self::Unknown, _) => detected,
            _ => self,
        }
    }

    /// Inspect the header and texture footer. The extension is used for nameless DIDX entries,
    /// where an ID is the only metadata. Wwise PCM and WAV can be identical.
    pub fn identify(data: &[u8]) -> (Self, &'static str) {
        use EntryAction::{Archive, Audio, Image, Tool, Unknown};
        match data.get(..4).unwrap_or_default() {
            b"1bsr" | b"rsb1" => (Archive, "rsb"),
            b"pgsr" | b"rsgp" => (Archive, "rsg"),
            b"DTRZ" => (Archive, "dz"),
            b"BKHD" => (Tool(ToolKind::Bnk), "bnk"),
            b"\xc0\x4a\xc0\xba" | b"\x37\xbd\x37\x4d" | b"\x0f\xf5\x12\xed" => (Archive, "pak"),
            b"PK\x03\x04" | b"PK\x05\x06" | b"PK\x07\x08" => (Archive, "zip"),
            b"Rar!" if data.get(4..6) == Some(b"\x1a\x07") => (Archive, "rar"),
            b"7z\xbc\xaf" if data.get(4..6) == Some(b"\x27\x1c") => (Archive, "7z"),
            _ if data.starts_with(b"\x1f\x8b\x08") => (Archive, "gz"),
            _ if data.starts_with(b"\xfd7zXZ\0") => (Archive, "xz"),
            _ if Xbox360Ptx::parse(data).is_some() => (Image, "ptx"),
            b"\x89PNG" if data.get(4..8) == Some(b"\r\n\x1a\n") => (Image, "png"),
            b"DDS " => (Image, "dds"),
            b"GIF8" if matches!(data.get(4..6), Some(b"7a" | b"9a")) => (Image, "gif"),
            b"II*\0" | b"MM\0*" => (Image, "tiff"),
            b"\0\0\x01\0" if data.len() >= 22 && data[4..6] != [0, 0] => (Image, "ico"),
            b"RIFF" if data.get(8..12) == Some(b"WEBP") => (Image, "webp"),
            b"RIFF"
                if data.get(8..16) == Some(b"WAVEfmt ")
                    && matches!(data.get(20..22), Some([1 | 3 | 6 | 7, 0] | [0xfe, 0xff])) =>
            {
                (Audio(AudioFormat::Wav), "wav")
            }
            b"RIFF" | b"RIFX" if data.get(8..12) == Some(b"WAVE") => (Tool(ToolKind::Wem), "wem"),
            b"OggS" => (Audio(AudioFormat::Ogg), "ogg"),
            b"fLaC" => (Audio(AudioFormat::Flac), "flac"),
            [b'I', b'D', b'3', 2..=4] if data.len() >= 10 => (Audio(AudioFormat::Mp3), "mp3"),
            [0xff, 0xfb | 0xfa | 0xf3 | 0xf2 | 0xe3 | 0xe2, rate, _]
                if rate & 0xf0 != 0xf0 && rate & 0x0c != 0x0c =>
            {
                (Audio(AudioFormat::Mp3), "mp3")
            }
            b"RTON" => (Tool(ToolKind::Rton), "rton"),
            b"T\x19\xf0\xba" => (Tool(ToolKind::Pam), "pam"),
            b"PBSR" => (Tool(ToolKind::RsbPatch), "rsbp"),
            b"\xd4\xfe\xad\xde" => (Tool(ToolKind::Smf), "smf"),
            _ if data.starts_with(b"CRYPT_RES\n\0") => (Tool(ToolKind::CryptData), "cdat"),
            _ if data.starts_with(b"\xff\xd8\xff") => (Image, "jpg"),
            _ if data.starts_with(b"BM")
                && data.len() >= 26
                && matches!(data[14..18], [12 | 40 | 52 | 56 | 64 | 108 | 124, 0, 0, 0]) =>
            {
                (Image, "bmp")
            }
            _ if data.get(4..8) == Some(b"ftyp")
                && matches!(
                    data.get(8..12),
                    Some(b"M4A " | b"M4B " | b"mp41" | b"mp42" | b"isom" | b"iso2")
                ) =>
            {
                (Audio(AudioFormat::M4a), "m4a")
            }
            _ if data.len() >= 7
                && data[0] == 0xff
                && data[1] & 0xf6 == 0xf0
                && (data[2] & 0x3c) <= 0x30 =>
            {
                (Audio(AudioFormat::Aac), "aac")
            }
            _ => (Unknown, "bin"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        AudioFormat,
        EntryAction::{self, *},
        ToolKind::*,
    };

    #[test]
    fn detects_supported_entries_without_opening_containers() {
        for name in ["a.PNG", r"images\pic.jpeg", "b.jpg", "d.BMP", "x.WebP"] {
            assert_eq!(EntryAction::from_path(name), Image, "{name}");
        }
        for name in [
            "a.rsb", "b.OBB", "c.rsg", "a.Pak", "a.zip", "a.Dz", "a.dzip", "a.001",
        ] {
            assert_eq!(
                EntryAction::from_path(name).resolve(b"RTON"),
                Archive,
                "{name}"
            );
        }
        for data in [
            b"1bsr",
            b"pgsr",
            b"PK\x03\x04",
            b"DTRZ",
            b"\x37\xbd\x37\x4d",
            b"\xc0\x4a\xc0\xba",
            b"\x0f\xf5\x12\xed",
        ] {
            assert_eq!(EntryAction::from_path("wrong.json").resolve(data), Archive);
            assert_eq!(Hex.resolve(data), Archive);
            assert_eq!(Text.resolve(data), Archive);
        }
        assert_eq!(EntryAction::from_path("pam.yaml/x"), Unknown);
        assert_eq!(EntryAction::from_path("images/png"), Unknown);
        assert_eq!(Unknown.resolve(b"RIFF....WEBP"), Image);
        assert_eq!(EntryAction::from_path("SEEDS.DDS"), Image);
        assert_eq!(
            EntryAction::from_path("images/seeds.ptx").resolve(b"DDS "),
            Image
        );
        assert_eq!(EntryAction::from_path("raw.ptx").resolve(b"raw"), Unknown);
        assert_eq!(Hex.resolve(b"DDS "), Hex);
        assert_eq!(Unknown.resolve(b"RIFF....WAVE"), Tool(Wem));
        assert_eq!(Unknown.resolve(b"RTON"), Tool(Rton));
        assert_eq!(Unknown.resolve(b"data"), Unknown);
        assert_eq!(
            Unknown.resolve(b"BM plain text that starts with BM"),
            Unknown
        );
        assert_eq!(Unknown.resolve(b"\x89PNG"), Unknown);
        assert_eq!(Unknown.resolve(b"....ftypavif"), Unknown);
        assert_eq!(Unknown.resolve(b"....ftypM4A "), Audio(AudioFormat::M4a));
        assert_eq!(
            Unknown.resolve(b"\xff\xf1\x50\x80\x00\xff\xfc"),
            Audio(AudioFormat::Aac)
        );
        assert_eq!(Unknown.resolve(b"fLaC"), Audio(AudioFormat::Flac));
        assert_eq!(Unknown.resolve(b"OggS"), Audio(AudioFormat::Ogg));
        assert_eq!(
            Unknown.resolve(b"\xff\xfb\x90\x00"),
            Audio(AudioFormat::Mp3)
        );
        assert_eq!(
            Unknown.resolve(b"RIFF....WAVEfmt ....\x01\0"),
            Audio(AudioFormat::Wav)
        );
        assert_eq!(EntryAction::from_path("note.txt"), Text);
        assert_eq!(
            EntryAction::from_path("note.compiled.txt"),
            Tool(CompiledText)
        );
        assert_eq!(EntryAction::identify(b"\x89PNG\r\n\x1a\n"), (Image, "png"));
    }

    #[test]
    fn banks_open_by_name_or_header_without_bypassing_archive_checks() {
        assert!(Bnk.is_archive());
        assert_eq!(EntryAction::identify(b"BKHD"), (Tool(Bnk), "bnk"));
        assert_eq!(
            EntryAction::from_path("audio/0001").resolve(b"BKHD"),
            Tool(Bnk)
        );
        assert_eq!(
            EntryAction::from_path("bank.BnK").resolve(b"BKHD"),
            Tool(Bnk)
        );
        assert_eq!(EntryAction::from_path("bank.bnk").resolve(b"DTRZ"), Archive);
        assert_eq!(EntryAction::from_path("bank.zip").resolve(b"BKHD"), Archive);
        assert_eq!(Hex.resolve(b"BKHD"), Hex);
        assert_eq!(Text.resolve(b"BKHD"), Text);
    }

    #[test]
    fn xbox_ptx_uses_a_checked_footer_before_audio_signatures() {
        // An alpha block can look like an MP3 frame. Exact-width textures
        // still have a full extra 512 bytes of padding per block row.
        let mut data = vec![0; 1024 * 9 / 4];
        data[..4].copy_from_slice(&[0xff, 0xfb, 0x80, 0]);
        for field in [128u32, 5, 1024, 0x5400_201a] {
            data.extend_from_slice(&field.to_be_bytes());
        }
        assert_eq!(EntryAction::identify(&data), (Image, "ptx"));
        assert_eq!(EntryAction::from_path("a.PTX").resolve(&data), Image);
        assert_eq!(Hex.resolve(&data), Hex);
        assert_eq!(Text.resolve(&data), Text);
        let texture = super::Xbox360Ptx::parse(&data).unwrap();
        assert_eq!(
            texture.block_rows().map(<[u8]>::len).collect::<Vec<_>>(),
            [512, 512]
        );
        for i in [0, 4, 8, 12] {
            let mut bad = data.clone();
            let offset = bad.len() - 16 + i;
            bad[offset..offset + 4].fill(0xff);
            assert!(super::Xbox360Ptx::parse(&bad).is_none());
        }
        assert!(super::Xbox360Ptx::parse(&data[1..]).is_none());
    }

    #[test]
    fn every_eligible_destination_has_an_automatic_route() {
        let cases = [
            ("change.rsbp", RsbPatch),
            ("blob.smf", Smf),
            ("strings.txt.compiled", CompiledText),
            ("secret.cdat", CryptData),
            ("data.rton", Rton),
            ("a.pam", Pam),
            ("a.particle.xml", Particle),
            ("a.reanim.compiled", Reanim),
            ("a.reanim.xml", Reanim),
            ("bgm.wem", Wem),
            ("soundbanks/effects.BNK", Bnk),
            ("list.newton", Newton),
        ];
        for (name, kind) in cases {
            assert_eq!(EntryAction::from_path(name), Tool(kind), "{name}");
        }
        for kind in super::ToolKind::ALL {
            assert_eq!(
                cases.iter().any(|(_, k)| *k == kind),
                kind.can_open_from_archive()
            );
        }
        for ext in [
            "wav", "ogg", "oga", "opus", "flac", "MP3", "aac", "m4a", "MP4",
        ] {
            assert!(matches!(
                EntryAction::from_path(&format!("dir/clip.{ext}")),
                Audio(_)
            ));
        }
        for ext in ["json", "yaml", "yml", "toml"] {
            for name in ["config", "data.rton"] {
                assert_eq!(EntryAction::from_path(&format!("{name}.{ext}")), Text);
            }
            for (stem, kind) in [
                ("anim.PAM", Pam),
                ("fly.reanim", Reanim),
                ("info.NEWTON", Newton),
            ] {
                assert_eq!(
                    EntryAction::from_path(&format!(r"a\b\{stem}.{ext}")),
                    Tool(kind)
                );
            }
        }
        assert_eq!(
            EntryAction::from_path("a.xml.compiled").resolve(b"\xd4\xfe\xad\xde"),
            Tool(Particle)
        );
    }
}
