use nsh_core::platform::Appearance;

#[derive(Clone, Copy)]
pub(crate) enum Preference {
    Locale,
    Appearance,
}

#[cfg(not(target_arch = "wasm32"))]
impl Preference {
    fn path(self) -> Option<std::path::PathBuf> {
        let dirs = directories::ProjectDirs::from("io", "LambdaEd1th", "pvz-toolkit")?;
        Some(dirs.config_dir().join(match self {
            Self::Locale => "locale",
            Self::Appearance => "appearance",
        }))
    }
}

#[cfg(target_arch = "wasm32")]
impl Preference {
    fn key(self) -> &'static str {
        match self {
            Self::Locale => "ed1ths-pvz-toolkit-locale",
            Self::Appearance => "ed1ths-pvz-toolkit-appearance",
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn read(preference: Preference) -> Option<String> {
    std::fs::read_to_string(preference.path()?)
        .ok()
        .map(|value| value.trim().to_owned())
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn save(preference: Preference, value: &str) {
    if let Some(path) = preference.path()
        && let Some(dir) = path.parent()
        && std::fs::create_dir_all(dir).is_ok()
    {
        let _ = std::fs::write(path, value);
    }
}

#[cfg(target_arch = "wasm32")]
fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok().flatten()
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn read(preference: Preference) -> Option<String> {
    storage()?.get_item(preference.key()).ok().flatten()
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn save(preference: Preference, value: &str) {
    if let Some(storage) = storage() {
        let _ = storage.set_item(preference.key(), value);
    }
}

pub(crate) fn appearance() -> Appearance {
    match read(Preference::Appearance).as_deref() {
        Some("light") => Appearance::Light,
        Some("dark") => Appearance::Dark,
        _ => Appearance::System,
    }
}

pub(crate) fn save_appearance(appearance: Appearance) {
    save(
        Preference::Appearance,
        match appearance {
            Appearance::System => "system",
            Appearance::Light => "light",
            Appearance::Dark => "dark",
        },
    );
}
