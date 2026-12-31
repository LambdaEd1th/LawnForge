#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LibraryDescriptor {
    pub(crate) name: &'static str,
    pub(crate) version: &'static str,
    pub(crate) repository: &'static str,
    pub(crate) family: &'static str,
    pub(crate) tags: &'static [&'static str],
}

macro_rules! library {
    ($repo:literal, $family:literal, $tags:expr) => {
        LibraryDescriptor {
            name: $repo,
            version: env!(concat!("LAWNFORGE_LIB_", $repo)),
            repository: concat!("https://github.com/LambdaEd1th/", $repo),
            family: $family,
            tags: &$tags,
        }
    };
}

pub(crate) const LIBRARIES: [LibraryDescriptor; 14] = [
    library!("rsb-archive", "archive", ["RSB", "RSG", "PTX"]),
    library!("rsb-patch", "patch", ["RSBP", "VCDIFF", "MD5"]),
    library!("pak-archive", "archive", ["PAK", "XOR", "XCTD"]),
    library!("dzip-archive", "archive", ["DZip", "Volumes", "LZMA"]),
    library!("smf-container", "container", ["SMF", "zlib", "MD5"]),
    library!("serde-rton", "data", ["Serde", "RTON", "Crypto"]),
    library!("pam-codec", "animation", ["PAM", "Animation", "Serde"]),
    library!("particle-codec", "animation", ["Particle", "Trail", "XML"]),
    library!("reanim-codec", "animation", ["REANIM", "XFL", "Compiled"]),
    library!(
        "wwise-wem",
        "audio",
        ["WEM", "Vorbis", "Opus", "ADPCM", "WAV"]
    ),
    library!("wwise-bnk", "audio", ["BNK", "HIRC", "WEM"]),
    library!("compiled-text", "security", ["Rijndael", "Base64", "Text"]),
    library!("crypt-data", "security", ["CRYPT_RES", "XOR", "Local"]),
    library!("newton-manifest", "data", ["NEWTON", "Manifest", "Atlas"]),
];

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    #[test]
    fn every_displayed_version_matches_the_locked_repository() {
        let lock: toml::Table = toml::from_str(include_str!("../../Cargo.lock")).unwrap();
        let packages = lock["package"].as_array().unwrap();
        for library in LIBRARIES {
            let source = format!("git+{}.git?", library.repository);
            assert!(
                packages.iter().any(|pkg| {
                    pkg.get("source")
                        .and_then(toml::Value::as_str)
                        .is_some_and(|url| url.starts_with(&source))
                        && pkg["version"].as_str() == Some(library.version)
                }),
                "wrong version for {}",
                library.name
            );
        }
    }
}
