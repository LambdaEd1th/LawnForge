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

pub(crate) fn override_dir() -> Option<PathBuf> {
    std::env::var_os("LAWNFORGE_CONFIG_DIR")
        .or_else(|| std::env::var_os("PVZ_TOOLKIT_CONFIG_DIR"))
        .map(PathBuf::from)
}

pub(crate) fn project_dir(name: &str) -> Option<PathBuf> {
    directories::ProjectDirs::from("io", "LambdaEd1th", name)
        .map(|dirs| dirs.config_dir().to_path_buf())
}

impl ConfigPaths {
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
