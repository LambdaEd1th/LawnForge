//! Desktop settings are written only to LawnForge. Earlier app profiles
//! remain read-only, and a test/profile override excludes all host profiles.
use std::{
    fs,
    io::{self, Write},
    path::PathBuf,
};

pub(crate) struct ConfigPaths {
    pub(crate) current: Option<PathBuf>,
    pub(crate) previous: Option<PathBuf>,
    pub(crate) legacy: Option<PathBuf>,
}

fn app_override_dir() -> Option<PathBuf> {
    std::env::var_os("LAWNFORGE_CONFIG_DIR").map(PathBuf::from)
}

pub(crate) fn override_dir() -> Option<PathBuf> {
    app_override_dir().or_else(|| std::env::var_os("PVZ_TOOLKIT_CONFIG_DIR").map(PathBuf::from))
}

pub(crate) fn project_dir(name: &str) -> Option<PathBuf> {
    directories::ProjectDirs::from("io", "LambdaEd1th", name)
        .map(|dirs| dirs.config_dir().to_path_buf())
}

// RTON used its own plain-text config files in Dioxus native builds.
fn legacy_rton_root(os: &str, env: impl Fn(&str) -> Option<PathBuf>) -> Option<PathBuf> {
    match os {
        "macos" => env("HOME").map(|home| home.join("Library").join("Application Support")),
        "windows" => env("APPDATA"),
        _ => env("XDG_CONFIG_HOME").or_else(|| env("HOME").map(|home| home.join(".config"))),
    }
}

impl ConfigPaths {
    pub(crate) fn current_only() -> Self {
        Self::resolve(
            app_override_dir(),
            || project_dir(env!("CARGO_PKG_NAME")),
            || None,
            || None,
        )
    }

    pub(crate) fn for_rton() -> Self {
        Self::for_host(|| {
            legacy_rton_root(std::env::consts::OS, |key| {
                std::env::var_os(key).map(PathBuf::from)
            })
        })
    }

    pub(crate) fn for_host(legacy: impl FnOnce() -> Option<PathBuf>) -> Self {
        Self::resolve(
            override_dir(),
            || project_dir(env!("CARGO_PKG_NAME")),
            || project_dir("pvz-toolkit"),
            legacy,
        )
    }

    pub(crate) fn resolve(
        override_dir: Option<PathBuf>,
        current: impl FnOnce() -> Option<PathBuf>,
        previous: impl FnOnce() -> Option<PathBuf>,
        legacy: impl FnOnce() -> Option<PathBuf>,
    ) -> Self {
        if let Some(path) = override_dir {
            return Self {
                current: path.is_absolute().then_some(path),
                previous: None,
                legacy: None,
            };
        }
        Self {
            current: current(),
            previous: previous(),
            legacy: legacy(),
        }
    }

    pub(crate) fn at(self, app_path: &str, legacy_path: &str) -> Self {
        Self {
            current: self.current.map(|dir| dir.join(app_path)),
            previous: self.previous.map(|dir| dir.join(app_path)),
            legacy: self.legacy.map(|dir| dir.join(legacy_path)),
        }
    }

    pub(crate) fn read<T>(&self, parse: impl Fn(&str) -> Option<T>) -> Option<T> {
        self.current
            .iter()
            .chain(&self.previous)
            .chain(&self.legacy)
            .find_map(|path| parse(&fs::read_to_string(path).ok()?))
    }

    pub(crate) fn save(&self, value: &str) -> io::Result<()> {
        if let Some(path) = &self.current {
            let parent = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
            fs::create_dir_all(parent)?;
            let mut staging = tempfile::NamedTempFile::new_in(parent)?;
            staging.write_all(value.as_bytes())?;
            staging.persist(path)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{PathBuf, legacy_rton_root};

    #[test]
    fn legacy_paths_match_native_hosts() {
        let home = PathBuf::from("example-home");
        let roaming = PathBuf::from("example-roaming");
        let xdg = PathBuf::from("example-xdg");
        let env = |key: &str| match key {
            "HOME" => Some(home.clone()),
            "APPDATA" => Some(roaming.clone()),
            "XDG_CONFIG_HOME" => Some(xdg.clone()),
            _ => None,
        };
        assert_eq!(
            legacy_rton_root("macos", env),
            Some(home.join("Library").join("Application Support"))
        );
        assert_eq!(legacy_rton_root("windows", env), Some(roaming.clone()));
        assert_eq!(legacy_rton_root("linux", env), Some(xdg));
        assert_eq!(
            legacy_rton_root("linux", |key| (key == "HOME").then(|| home.clone())),
            Some(home.join(".config"))
        );
        assert_eq!(legacy_rton_root("windows", |_| None), None);
    }
}
