use nsh_core::platform::Appearance;

#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
mod legacy_appearance;

const DRAWER_HANDLE_KEY: &str = "ed1ths-pvz-toolkit.tool-drawer-handle-ratio.v1";

#[derive(Clone, Copy)]
pub(crate) enum Preference {
    Locale,
    Appearance,
    DrawerHandle,
    #[cfg(not(target_arch = "wasm32"))]
    WindowSize,
}

#[cfg(not(target_arch = "wasm32"))]
impl Preference {
    fn path(self) -> Option<std::path::PathBuf> {
        let dir = match std::env::var_os("PVZ_TOOLKIT_CONFIG_DIR") {
            Some(path) => {
                let path = std::path::PathBuf::from(path);
                if !path.is_absolute() {
                    return None;
                }
                path
            }
            None => directories::ProjectDirs::from("io", "LambdaEd1th", "pvz-toolkit")?
                .config_dir()
                .to_path_buf(),
        };
        Some(dir.join(match self {
            Self::Locale => "locale",
            Self::Appearance => "appearance",
            Self::DrawerHandle => "tool-drawer-handle-ratio",
            Self::WindowSize => "window-size",
        }))
    }
}

#[cfg(target_arch = "wasm32")]
impl Preference {
    fn key(self) -> &'static str {
        match self {
            Self::Locale => "ed1ths-pvz-toolkit-locale",
            Self::Appearance => "ed1ths-pvz-toolkit-appearance",
            Self::DrawerHandle => DRAWER_HANDLE_KEY,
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
    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    let code = if std::env::var_os("PVZ_TOOLKIT_CONFIG_DIR").is_none() {
        Preference::Appearance.path().and_then(|path| {
            legacy_appearance::read_or_import(&path, legacy_appearance::from_system_profile)
        })
    } else {
        read(Preference::Appearance)
    };
    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
    let code = read(Preference::Appearance);
    match code.as_deref() {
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

fn parse_drawer_handle_ratio(value: &str) -> Option<f32> {
    let ratio: f32 = value.trim().parse().ok()?;
    ratio.is_finite().then(|| ratio.clamp(0.0, 1.0))
}

#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
fn decode_legacy_drawer_handle(bytes: &[u8]) -> Option<String> {
    if bytes.len() > 128 {
        return None;
    }
    let narrow = std::str::from_utf8(bytes)
        .ok()
        .and_then(parse_drawer_handle_ratio);
    narrow
        .or_else(|| {
            let (units, remainder) = bytes.as_chunks::<2>();
            if !remainder.is_empty() {
                return None;
            }
            let units: Vec<_> = units.iter().copied().map(u16::from_le_bytes).collect();
            parse_drawer_handle_ratio(&String::from_utf16(&units).ok()?)
        })
        .map(|ratio| ratio.to_string())
}

pub(crate) fn drawer_handle_ratio() -> Option<f32> {
    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    let value = if std::env::var_os("PVZ_TOOLKIT_CONFIG_DIR").is_none() {
        Preference::DrawerHandle.path().and_then(|path| {
            legacy_appearance::read_or_import(&path, || {
                legacy_appearance::from_system_profile_value(
                    DRAWER_HANDLE_KEY,
                    decode_legacy_drawer_handle,
                )
            })
        })
    } else {
        read(Preference::DrawerHandle)
    };
    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
    let value = read(Preference::DrawerHandle);
    value.as_deref().and_then(parse_drawer_handle_ratio)
}

pub(crate) fn save_drawer_handle_ratio(ratio: f32) {
    save(Preference::DrawerHandle, &ratio.to_string());
}

#[cfg(test)]
mod drawer_handle_tests {
    use super::*;

    #[test]
    fn drawer_ratio_is_finite_and_clamped() {
        assert_eq!(parse_drawer_handle_ratio(" 0.25\n"), Some(0.25));
        assert_eq!(parse_drawer_handle_ratio("-0.1"), Some(0.0));
        assert_eq!(parse_drawer_handle_ratio("1.2"), Some(1.0));
        for invalid in ["", "NaN", "Infinity", "oops"] {
            assert_eq!(parse_drawer_handle_ratio(invalid), None);
        }
    }

    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    #[test]
    fn drawer_ratio_accepts_both_legacy_storage_encodings() {
        assert_eq!(
            decode_legacy_drawer_handle(b"0.25").as_deref(),
            Some("0.25")
        );
        assert_eq!(
            decode_legacy_drawer_handle(&[b'0', 0, b'.', 0, b'5', 0]).as_deref(),
            Some("0.5")
        );
        assert_eq!(decode_legacy_drawer_handle(b"NaN"), None);
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod window_size {
    use nsh_core::{
        desktop::{WindowFrame, WindowMode},
        element::{
            Spawned,
            desktop::{current_window, display},
            stored,
        },
        prelude::*,
    };
    use std::{cell::Cell, time::Duration};

    use super::{Preference, read, save};

    #[derive(Clone, Copy, Debug, Eq, PartialEq)]
    struct WindowSize(u32, u32);

    impl WindowSize {
        const DEFAULT: Self = Self(1440, 900);

        fn parse(raw: &str) -> Option<Self> {
            let (width, height) = raw.trim().split_once(['x', 'X', ','])?;
            Some(Self::clamp(
                width.trim().parse().ok()?,
                height.trim().parse().ok()?,
            ))
        }

        fn clamp(width: u32, height: u32) -> Self {
            Self(width.clamp(720, 7680), height.clamp(560, 4320))
        }

        fn viewport(width: f32, height: f32) -> Option<Self> {
            if !width.is_finite() || !height.is_finite() {
                return None;
            }
            let width = width.round() as u32;
            let height = height.round() as u32;
            (width >= 720 && height >= 560).then(|| Self::clamp(width, height))
        }

        fn save(self) {
            save(Preference::WindowSize, &format!("{}x{}", self.0, self.1));
        }
    }

    pub(crate) fn mount() {
        let main = current_window();
        let saved = read(Preference::WindowSize)
            .as_deref()
            .and_then(WindowSize::parse);
        let ready = Cell::new(false);
        let observed = Cell::new(None::<WindowSize>);
        let pending = stored(None::<Spawned<()>>);
        effect(move || {
            let Some(state) = main.state() else {
                return;
            };
            if state.mode != WindowMode::Normal || state.minimized || !state.visible {
                return;
            }
            let current = state.content_bounds.size;
            let Some(size) = WindowSize::viewport(current.width.0, current.height.0) else {
                return;
            };
            if !ready.replace(true) {
                // The legacy file stores the content dimensions. NSH sets
                // the outer frame on AppKit/Win32, rather than the viewport.
                let desired = saved.unwrap_or(WindowSize::DEFAULT);
                let decor_w = (state.bounds.size.width.0 - current.width.0).max(0.0);
                let decor_h = (state.bounds.size.height.0 - current.height.0).max(0.0);
                let mut width = desired.0 as f32 + decor_w;
                let mut height = desired.1 as f32 + decor_h;
                if let Some(screen) = state.display.and_then(display) {
                    width = width.min(screen.visible_bounds.size.width.0);
                    height = height.min(screen.visible_bounds.size.height.0);
                }
                let expected = WindowSize::viewport(width - decor_w, height - decor_h);
                observed.set(expected.or(Some(size)));
                if expected != Some(size) {
                    main.set_bounds(WindowFrame {
                        width: Some(Points(width)),
                        height: Some(Points(height)),
                        ..Default::default()
                    });
                }
                return;
            }
            if observed.replace(Some(size)) == Some(size) {
                return;
            }
            // A resize emits multiple reports; only save the settled size.
            pending.with(|pending| {
                if let Some(previous) = pending.take() {
                    previous.cancel();
                }
                *pending = Some(set_timeout(Duration::from_millis(280), move || size.save()));
            });
        });
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn packaged_desktop_uses_the_legacy_default_size() {
            let config: serde_json::Value =
                serde_json::from_str(include_str!("../nsh.json")).unwrap();
            let options = nsh_core::desktop::MainWindowOptions::from_json(&config["window"])
                .expect("valid NSH window configuration");
            let size = options.default_size.unwrap();
            assert_eq!(
                WindowSize::viewport(size.width.0, size.height.0),
                Some(WindowSize::DEFAULT)
            );
        }

        #[test]
        fn window_size_uses_the_existing_format_and_rejects_unsettled_dimensions() {
            assert_eq!(
                WindowSize::parse(" 1280, 760 "),
                Some(WindowSize(1280, 760))
            );
            assert_eq!(WindowSize::parse("1440x900"), Some(WindowSize::DEFAULT));
            assert_eq!(WindowSize::parse("20X100000"), Some(WindowSize(720, 4320)));
            assert_eq!(WindowSize::parse("invalid"), None);
            assert_eq!(WindowSize::viewport(390.0, 844.0), None);
            assert_eq!(WindowSize::viewport(1440.0, f32::INFINITY), None);
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) use window_size::mount as window;
