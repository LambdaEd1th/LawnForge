use nsh_core::platform::Appearance;

#[cfg(not(target_arch = "wasm32"))]
mod paths;

#[derive(Clone, Copy)]
pub(crate) enum Preference {
    Locale,
    Appearance,
    Accent,
    Shortcuts,
    PanelWidth(&'static str),
    PamPlayback,
    RtonMode,
    RtonWrap,
}

#[cfg(not(target_arch = "wasm32"))]
impl Preference {
    fn path(self) -> &'static str {
        match self {
            Self::Locale => "locale",
            Self::Appearance => "appearance",
            Self::Accent => "accent",
            Self::Shortcuts => "shortcuts",
            Self::PanelWidth(path) => path,
            Self::PamPlayback => "pam-editor/playback.json",
            Self::RtonMode => "rton-editor/editor-mode",
            Self::RtonWrap => "rton-editor/line-wrapping",
        }
    }
}

#[cfg(target_arch = "wasm32")]
impl Preference {
    fn key(self) -> std::borrow::Cow<'static, str> {
        match self {
            Self::Locale => "lawnforge-locale",
            Self::Appearance => "lawnforge-appearance",
            Self::Accent => "lawnforge-accent",
            Self::Shortcuts => "lawnforge-shortcuts",
            Self::PamPlayback => "lawnforge.pam-playback.v1",
            Self::RtonMode => "rton-editor-editor-mode",
            Self::RtonWrap => "rton-editor-line-wrapping",
            Self::PanelWidth(path) => {
                let key = path.replace('/', "-");
                return if path.starts_with("panels/") {
                    format!("lawnforge-{key}").into()
                } else {
                    key.into()
                };
            }
        }
        .into()
    }
}

#[cfg(target_arch = "wasm32")]
fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok().flatten()
}

pub(crate) fn read(preference: Preference) -> Option<String> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let value = std::fs::read_to_string(paths::directory()?.join(preference.path())).ok()?;
        Some(value.trim().to_owned())
    }
    #[cfg(target_arch = "wasm32")]
    storage()?.get_item(&preference.key()).ok().flatten()
}

pub(crate) fn read_with<T>(
    preference: Preference,
    parse: impl FnOnce(&str) -> Option<T>,
) -> Option<T> {
    parse(&read(preference)?)
}

pub(crate) fn save(preference: Preference, value: &str) {
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(directory) = paths::directory() {
        let _ = paths::save(&directory.join(preference.path()), value);
    }
    #[cfg(target_arch = "wasm32")]
    if let Some(storage) = storage() {
        let _ = storage.set_item(&preference.key(), value);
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
