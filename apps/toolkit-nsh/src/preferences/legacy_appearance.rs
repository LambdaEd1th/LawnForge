//! One-time import of the old desktop app's preferences. The browser
//! data is only a source: no browser engine is started and no old files are written.
use std::{
    fs,
    io::{self, Write},
    path::Path,
};

#[cfg(any(target_os = "linux", target_os = "macos"))]
mod webkit;
#[cfg(any(target_os = "windows", test))]
mod webview2;

const KEY: &str = "ed1ths-pvz-toolkit-appearance";

pub(super) fn from_system_profile() -> Option<&'static str> {
    from_system_profile_value(KEY, decode)
}

pub(super) fn from_system_profile_value<T>(key: &str, decode: fn(&[u8]) -> Option<T>) -> Option<T> {
    let dirs = directories::BaseDirs::new()?;
    #[cfg(target_os = "macos")]
    {
        webkit::macos(dirs.home_dir(), key, decode)
    }
    #[cfg(target_os = "linux")]
    {
        webkit::linux(dirs.data_dir(), key, decode)
    }
    #[cfg(target_os = "windows")]
    {
        webview2::load(dirs.data_local_dir(), key, decode)
    }
}

pub(super) fn read_or_import<T: AsRef<str>>(
    path: &Path,
    find_legacy: impl FnOnce() -> Option<T>,
) -> Option<String> {
    match fs::read_to_string(path) {
        Ok(value) => return Some(value.trim().to_owned()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(_) => return None,
    }
    let mode = find_legacy()?;
    let persist = || -> io::Result<()> {
        let parent = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
        fs::create_dir_all(parent)?;
        let mut staged = tempfile::NamedTempFile::new_in(parent)?;
        staged.write_all(mode.as_ref().as_bytes())?;
        staged.persist_noclobber(path).map_err(|err| err.error)?;
        Ok(())
    };
    if let Err(error) = persist()
        && error.kind() == io::ErrorKind::AlreadyExists
    {
        // A concurrent launch or an explicit user choice got there first.
        return fs::read_to_string(path)
            .ok()
            .map(|value| value.trim().to_owned());
    }
    Some(mode.as_ref().to_owned())
}

fn decode(bytes: &[u8]) -> Option<&'static str> {
    match bytes {
        b"system" | b"s\0y\0s\0t\0e\0m\0" => Some("system"),
        b"light" | b"l\0i\0g\0h\0t\0" => Some("light"),
        b"dark" | b"d\0a\0r\0k\0" => Some("dark"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn persists_legacy_choice_once_and_prefers_new_choices() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("config/appearance");
        assert_eq!(read_or_import(&path, || None::<&str>), None);
        assert!(!path.exists());
        assert_eq!(
            read_or_import(&path, || Some("dark")).as_deref(),
            Some("dark")
        );
        assert_eq!(fs::read_to_string(&path).unwrap(), "dark");
        fs::write(&path, "light\n").unwrap();
        assert_eq!(
            read_or_import::<&str>(&path, || panic!("should not open old profile")).as_deref(),
            Some("light")
        );
        assert_eq!(fs::read_to_string(&path).unwrap(), "light\n");
    }

    #[test]
    fn does_not_overwrite_a_choice_written_during_import() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("appearance");
        let read = read_or_import(&path, || {
            fs::write(&path, "light").unwrap();
            Some("dark")
        });
        assert_eq!(read.as_deref(), Some("light"));
        assert_eq!(fs::read_to_string(&path).unwrap(), "light");
    }
}
