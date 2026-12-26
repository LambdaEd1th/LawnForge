use rton_editor_core::WorkerEditorMode;

#[derive(Clone, Copy)]
enum Field {
    Mode,
    Wrap,
}

pub(super) fn load_mode() -> Option<WorkerEditorMode> {
    store::read(Field::Mode, parse_mode)
}

pub(super) fn save_mode(mode: WorkerEditorMode) {
    store::write(Field::Mode, mode_token(mode));
}

pub(super) fn load_wrap() -> bool {
    store::read(Field::Wrap, parse_wrap).unwrap_or(false)
}

pub(super) fn save_wrap(enabled: bool) {
    store::write(Field::Wrap, wrap_token(enabled));
}

fn parse_mode(value: &str) -> Option<WorkerEditorMode> {
    match value.trim().to_ascii_lowercase().as_str() {
        "rton" => Some(WorkerEditorMode::RtonHex),
        "json" => Some(WorkerEditorMode::Json),
        "yaml" => Some(WorkerEditorMode::Yaml),
        "toml" => Some(WorkerEditorMode::Toml),
        _ => None,
    }
}

fn mode_token(mode: WorkerEditorMode) -> &'static str {
    match mode {
        WorkerEditorMode::RtonHex => "rton",
        WorkerEditorMode::Json => "json",
        WorkerEditorMode::Yaml => "yaml",
        WorkerEditorMode::Toml => "toml",
    }
}

fn parse_wrap(value: &str) -> Option<bool> {
    match value.trim().to_ascii_lowercase().as_str() {
        "true" | "1" | "yes" | "on" => Some(true),
        "false" | "0" | "no" | "off" => Some(false),
        _ => None,
    }
}

fn wrap_token(enabled: bool) -> &'static str {
    if enabled { "true" } else { "false" }
}

#[cfg(target_arch = "wasm32")]
mod store {
    use super::Field;

    fn storage() -> Option<web_sys::Storage> {
        web_sys::window()?.local_storage().ok().flatten()
    }

    fn key(field: Field) -> &'static str {
        match field {
            Field::Mode => "rton-editor-editor-mode",
            Field::Wrap => "rton-editor-line-wrapping",
        }
    }

    pub(super) fn read<T>(field: Field, parse: impl Fn(&str) -> Option<T>) -> Option<T> {
        parse(&storage()?.get_item(key(field)).ok().flatten()?)
    }

    pub(super) fn write(field: Field, value: &str) {
        if let Some(storage) = storage() {
            let _ = storage.set_item(key(field), value);
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod store {
    use crate::preferences::paths::ConfigPaths;
    use std::path::PathBuf;

    use super::Field;

    const DIRECTORY: &str = "rton-editor";

    fn file_name(field: Field) -> &'static str {
        match field {
            Field::Mode => "editor-mode",
            Field::Wrap => "line-wrapping",
        }
    }

    fn paths(roots: ConfigPaths, field: Field) -> ConfigPaths {
        let file = format!("{DIRECTORY}/{}", file_name(field));
        roots.at(&file, &file)
    }

    fn for_host(field: Field) -> ConfigPaths {
        let roots = ConfigPaths::for_host(|| {
            legacy_root(std::env::consts::OS, |key| {
                std::env::var_os(key).map(PathBuf::from)
            })
        });
        paths(roots, field)
    }

    // RTON used its own plain-text config files in Dioxus native builds.
    fn legacy_root(os: &str, env: impl Fn(&str) -> Option<PathBuf>) -> Option<PathBuf> {
        match os {
            "macos" => env("HOME").map(|home| home.join("Library").join("Application Support")),
            "windows" => env("APPDATA"),
            _ => env("XDG_CONFIG_HOME").or_else(|| env("HOME").map(|home| home.join(".config"))),
        }
    }

    pub(super) fn read<T>(field: Field, parse: impl Fn(&str) -> Option<T>) -> Option<T> {
        for_host(field).read(parse)
    }

    pub(super) fn write(field: Field, value: &str) {
        let _ = for_host(field).save(value);
    }

    #[cfg(test)]
    mod tests {
        use super::super::{WorkerEditorMode, parse_mode, parse_wrap};
        use super::{ConfigPaths, Field, PathBuf, legacy_root, paths};
        use std::fs;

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
                legacy_root("macos", env),
                Some(home.join("Library").join("Application Support"))
            );
            assert_eq!(legacy_root("windows", env), Some(roaming.clone()));
            assert_eq!(legacy_root("linux", env), Some(xdg));
            assert_eq!(
                legacy_root("linux", |key| (key == "HOME").then(|| home.clone())),
                Some(home.join(".config"))
            );
            assert_eq!(legacy_root("windows", |_| None), None);
        }

        #[test]
        fn reads_legacy_fields_independently_and_only_writes_current() {
            let temp = tempfile::tempdir().unwrap();
            let app = temp.path().join("app");
            let legacy = temp.path().join("legacy");
            let old = legacy.join("rton-editor");
            fs::create_dir_all(&old).unwrap();
            fs::write(old.join("editor-mode"), "  YaML\n").unwrap();
            fs::write(old.join("line-wrapping"), "YeS").unwrap();

            let previous = temp.path().join("previous");
            let previous_mode = previous.join("rton-editor/editor-mode");
            fs::create_dir_all(previous_mode.parent().unwrap()).unwrap();
            let paths = |field| {
                paths(
                    ConfigPaths::resolve(
                        None,
                        || Some(app.clone()),
                        || Some(previous.clone()),
                        || Some(legacy.clone()),
                    ),
                    field,
                )
            };
            assert_eq!(
                paths(Field::Mode).read(parse_mode),
                Some(WorkerEditorMode::Yaml)
            );
            fs::write(&previous_mode, "json").unwrap();
            assert_eq!(
                paths(Field::Mode).read(parse_mode),
                Some(WorkerEditorMode::Json)
            );
            assert_eq!(paths(Field::Wrap).read(parse_wrap), Some(true));
            paths(Field::Wrap).save("false").unwrap();
            assert_eq!(
                paths(Field::Mode).read(parse_mode),
                Some(WorkerEditorMode::Json)
            );
            assert_eq!(paths(Field::Wrap).read(parse_wrap), Some(false));
            assert!(!app.join("rton-editor/editor-mode").exists());
            paths(Field::Mode).save("toml").unwrap();
            paths(Field::Wrap).save("invalid").unwrap();
            assert_eq!(
                paths(Field::Mode).read(parse_mode),
                Some(WorkerEditorMode::Toml)
            );
            assert_eq!(paths(Field::Wrap).read(parse_wrap), Some(true));
            assert_eq!(
                fs::read_to_string(old.join("editor-mode")).unwrap(),
                "  YaML\n"
            );
            assert_eq!(
                fs::read_to_string(old.join("line-wrapping")).unwrap(),
                "YeS"
            );
        }

        #[test]
        fn any_explicit_override_prevents_host_preference_access() {
            let temp = tempfile::tempdir().unwrap();
            let isolated = temp.path().join("isolated");
            let no_host = || panic!("override must not resolve a host configuration");
            let paths = |field| {
                paths(
                    ConfigPaths::resolve(Some(isolated.clone()), no_host, no_host, no_host),
                    field,
                )
            };
            assert_eq!(paths(Field::Mode).read(parse_mode), None);
            assert_eq!(paths(Field::Wrap).read(parse_wrap), None);
            paths(Field::Mode).save("rton").unwrap();
            paths(Field::Wrap).save("true").unwrap();
            assert_eq!(
                fs::read_to_string(isolated.join("rton-editor/editor-mode")).unwrap(),
                "rton"
            );
            assert_eq!(
                fs::read_to_string(isolated.join("rton-editor/line-wrapping")).unwrap(),
                "true"
            );

            let disabled =
                ConfigPaths::resolve(Some(PathBuf::from("relative")), no_host, no_host, no_host);
            assert!(disabled.current.is_none());
            assert_eq!(disabled.read(parse_mode), None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_legacy_mode_and_wrap_tokens_with_canonical_writes() {
        for (mode, token) in [
            (WorkerEditorMode::RtonHex, "rton"),
            (WorkerEditorMode::Json, "json"),
            (WorkerEditorMode::Yaml, "yaml"),
            (WorkerEditorMode::Toml, "toml"),
        ] {
            assert_eq!(
                parse_mode(&format!(" {}\n", token.to_ascii_uppercase())),
                Some(mode)
            );
            assert_eq!(mode_token(mode), token);
        }
        assert_eq!(parse_mode("hex"), None);
        for token in ["true", "1", " YeS ", "ON"] {
            assert_eq!(parse_wrap(token), Some(true));
        }
        for token in [" false ", "0", "NO", "off"] {
            assert_eq!(parse_wrap(token), Some(false));
        }
        assert_eq!(parse_wrap("invalid"), None);
        assert_eq!(wrap_token(true), "true");
        assert_eq!(wrap_token(false), "false");
    }
}
