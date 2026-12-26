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
    Translations::from_json(include_str!(concat!(
        env!("OUT_DIR"),
        "/nsh-translations.json"
    )))
    .expect("embedded NSH locale catalog")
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
        let locales_dir = directory.join(nsh_i18n::LOCALES_DIR);
        let files = nsh_i18n::locale_files(directory);
        let names: Vec<_> = files
            .iter()
            .map(|file| file.strip_prefix(&locales_dir).unwrap().to_str().unwrap())
            .collect();
        assert_eq!(
            names,
            ["en.toml", "es.toml", "fr.toml", "ru.toml", "zh.toml"]
        );

        let map = nsh_i18n::read_translations(directory).unwrap();
        let embedded = super::embedded();
        assert_eq!(embedded.locales(), &["en", "es", "fr", "ru", "zh"]);
        assert_eq!(map.len(), embedded.locales().len());
        assert_eq!(
            embedded.lookup("zh-CN", "pam.add_sprite").as_deref(),
            Some("新增 Sprite")
        );
        assert_eq!(
            embedded.lookup("fr-FR", "pam.add_sprite").as_deref(),
            Some("Add sprite")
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

    #[test]
    fn matches_legacy_locale_codes_and_region_variants() {
        assert_eq!(super::supported("zh_Hans_CN"), Some("zh-CN"));
        assert_eq!(super::supported("es-MX"), Some("es-ES"));
        assert_eq!(super::supported("en-GB"), Some("en-US"));
        assert_eq!(super::supported("fr"), Some("fr-FR"));
        assert_eq!(super::supported("ja"), None);
    }
}
