use nsh_core::{i18n::Translations, platform::Locale, prelude::*};

use crate::preferences::{self, Preference};

const ZH_CN: &str = "zh-CN";
const ZH_TW: &str = "zh-TW";

pub(crate) const LANGUAGES: [(&str, &str); 6] = [
    (ZH_CN, "简体中文"),
    (ZH_TW, "繁體中文"),
    ("en-US", "English"),
    ("fr-FR", "Français"),
    ("es-ES", "Español"),
    ("ru-RU", "Русский"),
];

pub(crate) fn language(code: &str) -> Option<(&'static str, &'static str)> {
    LANGUAGES.into_iter().find(|(id, _)| *id == code)
}

fn system_language(tag: Locale) -> Option<&'static str> {
    if tag.language() == "zh" {
        // An explicit script precedes the region and takes priority over it.
        return match tag.as_str().split('-').nth(1)? {
            "Hant" | "TW" | "HK" | "MO" => Some(ZH_TW),
            "Hans" | "CN" | "SG" | "MY" => Some(ZH_CN),
            _ => None,
        };
    }
    LANGUAGES
        .iter()
        .find(|(code, _)| code.split('-').next() == Some(tag.language()))
        .map(|(code, _)| *code)
}

pub(crate) fn initialize() -> &'static str {
    // The NSH CLI embeds locales/ on native and web. A direct Rust launch
    // doesn't use the CLI-generated host, so install the same catalog there.
    #[cfg(not(target_arch = "wasm32"))]
    {
        let translations = global::<Translations>();
        if translations.with_untracked(|catalog| catalog.locales().is_empty()) {
            translations.set(embedded());
        }
    }
    let code = preferences::read_with(Preference::Locale, language)
        .map(|(code, _)| code)
        .or_else(|| locale_settings().languages.iter().find_map(system_language))
        .or_else(|| system_language(locale()))
        .unwrap_or("en-US");
    set(code);
    code
}

pub(crate) fn set(code: &str) {
    nsh_core::i18n::set_locale(Locale::parse(code));
    // Match browser font selection and assistive pronunciation to the UI.
    #[cfg(target_arch = "wasm32")]
    if let Some(root) = web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| document.document_element())
    {
        let _ = root.set_attribute("lang", code);
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn embedded() -> Translations {
    Translations::from_json(include_str!(concat!(
        env!("OUT_DIR"),
        "/nsh-translations.json"
    )))
    .expect("embedded NSH locale catalog")
}

/// An error produced by a model or a blocking task. Keep translation on the
/// surface that displays it, even if the language changes during an operation.
#[derive(Debug)]
pub(crate) enum Message {
    Detail(String),
    Localized(&'static str, Vec<(&'static str, String)>),
}

impl From<String> for Message {
    fn from(detail: String) -> Self {
        Self::Detail(detail)
    }
}

impl Message {
    pub(crate) fn resolve(self) -> String {
        match self {
            Self::Detail(detail) => detail,
            Self::Localized(key, args) => global::<Translations>().with(|catalog| {
                let shown = catalog
                    .pick(locale_settings().languages.iter())
                    .unwrap_or_else(locale);
                catalog.translate(shown.as_str(), key, &args)
            }),
        }
    }
}

macro_rules! message {
    ($key:literal $(, $name:ident = $value:expr)* $(,)?) => {
        $crate::i18n::Message::Localized($key, vec![$((stringify!($name), ($value).to_string())),*])
    };
}
pub(crate) use message;

#[derive(Clone, Copy)]
pub(crate) struct I18n(&'static str);

impl I18n {
    pub(crate) fn new(code: &'static str) -> Self {
        Self(code)
    }

    pub(crate) fn t(self, key: &str) -> String {
        nsh_core::t!(key, locale = self.0)
    }

    pub(crate) fn pam(self, key: &str) -> String {
        self.t(&format!("pam.{key}"))
    }

    pub(crate) fn with_tool(self, key: &str, tool: &str) -> String {
        nsh_core::t!(key, locale = self.0, tool = tool)
    }

    pub(crate) fn t_args(self, key: &str, args: &[(&str, String)]) -> String {
        global::<Translations>().with(|catalog| catalog.translate(self.0, key, args))
    }
}

#[derive(Clone, Copy)]
pub(crate) struct RtonI18n(&'static str);

impl RtonI18n {
    pub(crate) fn new(code: &'static str) -> Self {
        Self(code)
    }

    pub(crate) fn t(self, key: &str) -> String {
        nsh_core::t!(&format!("rton.{key}"), locale = self.0)
    }

    pub(crate) fn t_args(self, key: &str, args: &[(&str, String)]) -> String {
        global::<Translations>()
            .with(|catalog| catalog.translate(self.0, &format!("rton.{key}"), args))
    }
}

#[cfg(test)]
mod tests {
    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn nsh_cli_and_direct_rust_startup_load_the_same_catalog() {
        let directory = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let locales_dir = directory.join(nsh_i18n::LOCALES_DIR);
        let files = nsh_i18n::locale_files(directory);
        let names: Vec<_> = files
            .iter()
            .map(|file| file.strip_prefix(&locales_dir).unwrap().to_str().unwrap())
            .collect();
        assert_eq!(
            names,
            [
                "en.toml",
                "es.toml",
                "fr.toml",
                "ru.toml",
                "zh-CN.toml",
                "zh-TW.toml",
            ]
        );

        let map = nsh_i18n::read_translations(directory).unwrap();
        let embedded = super::embedded();
        assert_eq!(
            embedded.locales(),
            &["en", "es", "fr", "ru", "zh-CN", "zh-TW"]
        );
        assert_eq!(map.len(), embedded.locales().len());
        assert_eq!(map.len(), super::LANGUAGES.len());
        for (code, name) in super::LANGUAGES {
            assert_eq!(super::language(code), Some((code, name)));
            assert_eq!(
                embedded.lookup(code, "language-self").as_deref(),
                Some(name)
            );
        }
        assert_eq!(
            embedded.translate("zh-TW", "home-open-tool", &[("tool", "PAM Editor".into())]),
            "開啟 PAM Editor",
        );
        assert_eq!(
            embedded.lookup("zh-CN", "pam.add_sprite").as_deref(),
            Some("新增 Sprite")
        );
        assert_eq!(
            embedded.lookup("fr-FR", "pam.add_sprite").as_deref(),
            Some("Ajouter un sprite")
        );
        assert_eq!(
            embedded.translate("fr-CA", "home-open-tool", &[("tool", "PAM Editor".into())]),
            "Ouvrir PAM Editor",
        );
        assert_eq!(
            embedded.translate(
                "fr-CA",
                "rton.editor-caret-position",
                &[("line", "12".into()), ("column", "3".into())],
            ),
            "L. 12, col. 3",
        );
        for (locale, messages) in map {
            assert_eq!(
                embedded.lookup(&locale, "app-name").as_deref(),
                Some(crate::APP_NAME),
                "{locale}"
            );
            assert!(messages.len() >= 300, "{locale}");
            for (key, message) in messages {
                assert_eq!(
                    embedded.lookup(&locale, &key).as_deref(),
                    Some(message.as_str())
                );
            }
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn every_locale_has_the_same_keys_and_placeholders() {
        use std::collections::BTreeSet;

        fn placeholders(text: &str) -> BTreeSet<&str> {
            text.split("%{")
                .skip(1)
                .map(|part| part.split_once('}').expect("unclosed placeholder").0)
                .collect()
        }

        let catalog =
            nsh_i18n::read_translations(std::path::Path::new(env!("CARGO_MANIFEST_DIR"))).unwrap();
        let reference = &catalog["en"];
        for (locale, messages) in &catalog {
            for (key, expected) in reference {
                let value = messages
                    .get(key)
                    .unwrap_or_else(|| panic!("missing {locale}.{key}"));
                assert!(!value.trim().is_empty(), "empty {locale}.{key}");
                assert!(!value.contains("%%{"), "invalid placeholder {locale}.{key}");
                assert_eq!(
                    placeholders(value),
                    placeholders(expected),
                    "{locale}.{key}"
                );
            }
            for key in messages.keys() {
                assert!(reference.contains_key(key), "unexpected {locale}.{key}");
            }
        }
    }

    #[test]
    fn only_settings_language_codes_are_accepted_as_preferences() {
        for code in ["zh", "zh_CN", "zh-Hant", "zh-HK", "中文", "fr-CA", "en"] {
            assert_eq!(super::language(code), None, "{code}");
        }
    }

    #[test]
    fn system_languages_respect_chinese_script_before_region() {
        let detect = |code| super::system_language(super::Locale::parse(code).unwrap());
        for code in ["zh-TW", "zh-HK", "zh-MO", "zh-Hant", "zh-Hant-CN"] {
            assert_eq!(detect(code), Some("zh-TW"), "{code}");
        }
        for code in ["zh-CN", "zh-SG", "zh-MY", "zh-Hans", "zh-Hans-TW"] {
            assert_eq!(detect(code), Some("zh-CN"), "{code}");
        }
        assert_eq!(detect("zh"), None);
        assert_eq!(detect("es-MX"), Some("es-ES"));
        assert_eq!(detect("en-GB"), Some("en-US"));
        assert_eq!(detect("fr"), Some("fr-FR"));
        assert_eq!(detect("ja"), None);
    }
}
