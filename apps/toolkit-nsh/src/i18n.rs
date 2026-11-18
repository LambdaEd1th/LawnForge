use nsh_core::{i18n::Translations, platform::Locale, prelude::*};

use crate::preferences::{self, Preference};

pub(crate) const LANGUAGES: [(&str, &str); 5] = [
    ("zh-CN", "中文"),
    ("en-US", "English"),
    ("fr-FR", "Français"),
    ("es-ES", "Español"),
    ("ru-RU", "Русский"),
];

fn supported(code: &str) -> Option<&'static str> {
    let tag = Locale::parse(code)?;
    let base = tag.as_str().split('-').next()?;
    LANGUAGES
        .iter()
        .find(|(code, _)| code.split('-').next() == Some(base))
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
    let code = preferences::read(Preference::Locale)
        .as_deref()
        .and_then(supported)
        .or_else(|| {
            locale_settings()
                .languages
                .iter()
                .find_map(|language| supported(language.as_str()))
        })
        .or_else(|| supported(locale().as_str()))
        .unwrap_or("en-US");
    set(code);
    code
}

pub(crate) fn set(code: &str) {
    nsh_core::i18n::set_locale(Locale::parse(code));
}

#[cfg(not(target_arch = "wasm32"))]
fn embedded() -> Translations {
    use std::collections::HashMap;
    #[derive(serde::Deserialize)]
    struct Resource {
        _version: u32,
        #[serde(flatten)]
        keys: HashMap<String, HashMap<String, String>>,
    }
    let source: Resource = serde_json::from_str(include_str!("../locales/toolkit.json"))
        .expect("embedded NSH locale catalog");
    let mut locales = HashMap::<String, HashMap<String, String>>::new();
    for (key, messages) in source.keys {
        for (code, message) in messages {
            locales
                .entry(code)
                .or_default()
                .insert(key.clone(), message);
        }
    }
    Translations::from_map(locales)
}

#[derive(Clone, Copy)]
pub(crate) struct I18n(&'static str);

impl I18n {
    pub(crate) fn new(code: &'static str) -> Self {
        Self(code)
    }

    pub(crate) fn t(self, key: &str) -> String {
        nsh_core::t!(key, locale = self.0)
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

pub(crate) fn pam(locale: pam_tool::model::Locale, key: &str) -> String {
    let code = if locale == pam_tool::model::Locale::ZhCn {
        "zh"
    } else {
        "en"
    };
    nsh_core::t!(&format!("pam.{key}"), locale = code)
}

#[cfg(test)]
mod tests {
    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn nsh_cli_and_direct_rust_startup_load_the_same_catalog() {
        let directory = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let map = nsh_i18n::read_translations(directory).unwrap();
        let embedded = super::embedded();
        assert_eq!(embedded.locales(), &["en", "es", "fr", "ru", "zh"]);
        assert_eq!(map.len(), embedded.locales().len());
        for (locale, messages) in map {
            assert!(messages.len() >= 300, "{locale}");
            for (key, message) in messages {
                assert_eq!(
                    embedded.lookup(&locale, &key).as_deref(),
                    Some(message.as_str())
                );
            }
        }
    }

    #[test]
    fn matches_legacy_locale_codes_and_region_variants() {
        assert_eq!(super::supported("zh_Hans_CN"), Some("zh-CN"));
        assert_eq!(super::supported("es-MX"), Some("es-ES"));
        assert_eq!(super::supported("en-GB"), Some("en-US"));
        assert_eq!(super::supported("fr"), Some("fr-FR"));
        assert_eq!(super::supported("ja"), None);
    }
}
