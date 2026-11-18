use fluent_bundle::{FluentArgs, FluentBundle, FluentResource};
use unic_langid::LanguageIdentifier;

pub(crate) const LANGUAGES: [(&str, &str); 5] = [
    ("zh-CN", "中文"),
    ("en-US", "English"),
    ("fr-FR", "Français"),
    ("es-ES", "Español"),
    ("ru-RU", "Русский"),
];

pub(crate) fn language(code: &str) -> &'static str {
    let language = code.split('-').next().unwrap_or("en");
    LANGUAGES
        .iter()
        .find(|(code, _)| code.split('-').next() == Some(language))
        .map_or("en-US", |(code, _)| *code)
}

pub(crate) struct I18n {
    selected: FluentBundle<FluentResource>,
    fallback: FluentBundle<FluentResource>,
}

impl I18n {
    pub(crate) fn new(locale: &str) -> Self {
        let source = match locale {
            "zh-CN" => include_str!("../../toolkit/assets/i18n/zh-CN.ftl"),
            "fr-FR" => include_str!("../../toolkit/assets/i18n/fr-FR.ftl"),
            "es-ES" => include_str!("../../toolkit/assets/i18n/es-ES.ftl"),
            "ru-RU" => include_str!("../../toolkit/assets/i18n/ru-RU.ftl"),
            _ => ENGLISH,
        };
        Self {
            selected: bundle(locale, source),
            fallback: bundle("en-US", ENGLISH),
        }
    }

    pub(crate) fn t(&self, key: &str) -> String {
        self.format(key, None)
    }

    pub(crate) fn with_tool(&self, key: &str, tool: &str) -> String {
        let mut args = FluentArgs::new();
        args.set("tool", tool);
        self.format(key, Some(&args))
    }

    fn format(&self, key: &str, args: Option<&FluentArgs<'_>>) -> String {
        [&self.selected, &self.fallback]
            .iter()
            .find_map(|bundle| {
                let message = bundle.get_message(key)?.value()?;
                Some(
                    bundle
                        .format_pattern(message, args, &mut Vec::new())
                        .into_owned(),
                )
            })
            .unwrap_or_else(|| key.to_owned())
    }
}

const ENGLISH: &str = include_str!("../../toolkit/assets/i18n/en-US.ftl");

fn bundle(locale: &str, source: &str) -> FluentBundle<FluentResource> {
    let id: LanguageIdentifier = locale.parse().expect("built-in locale tag");
    let mut bundle = FluentBundle::new(vec![id]);
    bundle.set_use_isolating(false);
    let resource = FluentResource::try_new(source.to_owned()).expect("built-in Fluent resources");
    bundle
        .add_resource(resource)
        .expect("unique built-in Fluent keys");
    bundle
}
