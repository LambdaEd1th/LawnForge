//! Native preferences share one LawnForge profile. An invalid override
//! disables persistence so tests and isolated sessions never use the host profile.
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

pub(super) fn directory() -> Option<PathBuf> {
    resolve(
        std::env::var_os("LAWNFORGE_CONFIG_DIR").map(PathBuf::from),
        || {
            directories::ProjectDirs::from("io", "LambdaEd1th", env!("CARGO_PKG_NAME"))
                .map(|dirs| dirs.config_dir().to_owned())
        },
    )
}

fn resolve(
    override_dir: Option<PathBuf>,
    default: impl FnOnce() -> Option<PathBuf>,
) -> Option<PathBuf> {
    match override_dir {
        Some(path) => path.is_absolute().then_some(path),
        None => default(),
    }
}

pub(super) fn save(path: &Path, value: &str) -> io::Result<()> {
    let parent = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    fs::create_dir_all(parent)?;
    let mut staging = tempfile::NamedTempFile::new_in(parent)?;
    staging.write_all(value.as_bytes())?;
    staging.persist(path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::Preference;
    use super::*;

    #[test]
    fn explicit_overrides_never_consult_the_host() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("isolated");
        let no_host = || panic!("unexpected host profile access");
        assert_eq!(resolve(Some(path.clone()), no_host), Some(path.clone()));
        assert_eq!(resolve(Some("relative".into()), no_host), None);
        assert_eq!(resolve(Some(PathBuf::new()), no_host), None);
        assert_eq!(resolve(None, || Some(path.clone())), Some(path));
    }

    #[test]
    fn writes_only_the_requested_setting_in_the_selected_profile() {
        let temp = tempfile::tempdir().unwrap();
        for (pref, path, value) in [
            (Preference::Appearance, "appearance", "dark"),
            (Preference::RtonMode, "rton-editor/editor-mode", "yaml"),
            (Preference::RtonWrap, "rton-editor/line-wrapping", "false"),
            (Preference::PamPlayback, "pam-editor/playback.json", "{}"),
        ] {
            let file = temp.path().join(pref.path());
            save(&file, "initial").unwrap();
            save(&file, value).unwrap();
            assert_eq!(fs::read_to_string(temp.path().join(path)).unwrap(), value);
        }
    }
}
