//! Each library has its own release history and repository. Derive the
//! catalog and links from the same registry used by the workspace.
use crate::ui::form;
use nsh_core::{LiveRegion, prelude::*};

use crate::{
    i18n::I18n,
    library_registry::{LIBRARIES, LibraryDescriptor},
    shell::Shell,
    tool_registry::{TOOLS, ToolDescriptor},
    ui::{
        Palette, button, card, icon, icons, label, mix,
        portal::{self, body, chip, heading},
    },
};

pub(crate) fn page(
    shell: Shell,
    p: Palette,
    lang: I18n,
    content_width: f32,
    viewport: f32,
) -> Scroll {
    let phone = viewport <= 720.0;
    let width = (content_width - if phone { 24.0 } else { 40.0 }).clamp(0.0, 1120.0);
    let narrow = width < 600.0;
    scroll()
        .test_id("lawnforge-libraries")
        .flex_1()
        .min_h(px(0.0))
        .items_center()
        .child(
            view()
                .w(px(width))
                .pt(px(if phone { 2.0 } else { 8.0 }))
                .pb(px(30.0))
                .gap(px(26.0))
                .child(hero(p, lang, width))
                .child(catalog(shell, p, lang, narrow))
                .child(principles(p, lang, narrow))
                .child(
                    portal::footer(p, narrow, lang.t("libraries-footer"), "AGPL-3.0-or-later")
                        .test_id("lawnforge-libraries-footer"),
                ),
        )
}

fn hero(p: Palette, lang: I18n, width: f32) -> View {
    let narrow = width < 600.0;
    let split = width >= 840.0;
    let copy = view()
        .gap(px(12.0))
        .min_w(px(0.0))
        .when(split, |v| v.flex_1())
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .child(icon(
                    icons::route(crate::navigation::AppRoute::Libraries),
                    p.on_soft,
                    18.0,
                ))
                .child(label(lang.t("libraries-kicker"), 14.0, 550, p.on_soft)),
        )
        .child(
            label(
                lang.t("libraries-title"),
                if narrow { 27.0 } else { 36.0 },
                700,
                p.ink,
            )
            .line_height(px(if narrow { 34.0 } else { 44.0 }))
            .letter_spacing(px(-0.9))
            .role(AccessibilityRole::Header)
            .accessibility_level(1),
        )
        .child(
            body(p, lang.t("libraries-intro"))
                .text_color(rgb(p.on_soft))
                .max_w(px(620.0)),
        )
        .child(
            portal::repository(p, lang.t("libraries-project-github"))
                .mt(px(7.0))
                .test_id("lawnforge-libraries-repository"),
        );
    let summary = view()
        .test_id("lawnforge-libraries-summary")
        .role(AccessibilityRole::Group)
        .label(lang.t("libraries-summary-label"))
        .gap(px(6.0))
        .when(split, |v| v.w(px(310.0)))
        .when(!split && !narrow, |v| v.flex_row())
        .children(
            [
                (
                    LIBRARIES.len().to_string(),
                    "libraries-independent-repositories",
                ),
                ("Rust".to_owned(), "libraries-typed-apis"),
                ("No SDK".to_owned(), "libraries-depend-only"),
            ]
            .map(|(value, key)| {
                view()
                    .test_id("lawnforge-libraries-stat")
                    .bg(rgb(p.tool_surface()))
                    .rounded(px(16.0))
                    .min_w(px(0.0))
                    .px(px(14.0))
                    .py(px(12.0))
                    .gap(px(6.0))
                    .when(split || narrow, |v| v.flex_row().items_center())
                    .when(!split && !narrow, |v| v.flex_1())
                    .child(label(value, 18.0, 700, p.accent_text).min_w(px(80.0)))
                    .child(
                        label(lang.t(key), 13.0, 500, p.ink).when(split || narrow, |t| t.flex_1()),
                    )
            }),
        );
    view()
        .test_id("lawnforge-libraries-hero")
        .bg(rgb(p.accent_soft))
        .rounded(px(if narrow { 24.0 } else { 30.0 }))
        .gap(px(if split { 34.0 } else { 20.0 }))
        .p(px(if narrow { 20.0 } else { 32.0 }))
        .when(split, |v| v.flex_row().items_center())
        .child(copy)
        .child(summary)
}

fn matching(query: &str) -> Vec<(LibraryDescriptor, Option<ToolDescriptor>)> {
    let query = query.trim().trim_start_matches('.').to_lowercase();
    let contains = |name: &str| name.to_lowercase().contains(&query);
    LIBRARIES
        .into_iter()
        .filter_map(|library| {
            let tool = TOOLS
                .iter()
                .find(|tool| tool.library == library.name)
                .copied();
            let matched = contains(library.name)
                || contains(library.family)
                || library.tags.iter().any(|tag| contains(tag))
                || tool.is_some_and(|tool| {
                    contains(tool.label) || tool.tags.iter().any(|tag| contains(tag))
                });
            matched.then_some((library, tool))
        })
        .collect()
}

fn catalog(shell: Shell, p: Palette, lang: I18n, narrow: bool) -> View {
    let query = shell.dashboard.library_query;
    let results = computed(move || query.with(|value| matching(value)));
    let field = element_ref();
    let hint = lang.t("libraries-filter");
    view()
        .test_id("lawnforge-libraries-catalog")
        .gap(px(10.0))
        .child(
            view()
                .gap(px(8.0))
                .items_start()
                .when(!narrow, |v| v.flex_row().items_center().justify_between())
                .child(heading(p, lang.t("libraries-section-title")))
                .child(dynamic(move || {
                    let n = results.with(Vec::len);
                    let count = if n == LIBRARIES.len() {
                        lang.t_args("libraries-repository-count", &[("count", n.to_string())])
                    } else {
                        format!("{n} / {}", LIBRARIES.len())
                    };
                    chip(p, count, true)
                        .test_id("lawnforge-library-count")
                        .accessibility_live_region(|| LiveRegion::Polite)
                })),
        )
        .child(body(p, lang.t("libraries-section-intro")).max_w(px(820.0)))
        .child(
            view()
                .test_id("lawnforge-library-search")
                .flex_row()
                .items_center()
                .h(px(48.0))
                .rounded_full()
                .bg(rgb(p.tool_surface()))
                .pl(px(16.0))
                .pr(px(6.0))
                .gap(px(10.0))
                .child(icon(icons::SEARCH, p.muted, 19.0))
                .child(
                    form::text_input(p)
                        .element_ref(&field)
                        .auto_capitalize(AutoCapitalize::None)
                        .auto_correct(false)
                        .submit_behavior(SubmitBehavior::Submit)
                        .label(hint.clone())
                        .placeholder(hint)
                        .value(move || query.get())
                        .on_change(move |value: &str| query.set(value.to_owned()))
                        .on_submit(move |_: &str| {
                            if let [(_, Some(tool))] = results.get_untracked().as_slice() {
                                shell.open(tool.route());
                            }
                        })
                        .flex_1()
                        .min_w(px(0.0))
                        .h(px(44.0))
                        .border(px(0.0))
                        .px(px(0.0))
                        .bg(rgba(0))
                        .text_size(px(16.0))
                        .text_color(rgb(p.ink)),
                )
                .child(dynamic(move || {
                    (!query.with(String::is_empty)).then(|| {
                        button(lang.t("libraries-clear"), move || {
                            query.set(String::new());
                            field.focus();
                        })
                        .focusable(true)
                        .test_id("lawnforge-library-clear")
                        .size(px(36.0))
                        .rounded_full()
                        .bg(rgb(p.control))
                        .hover(move |s| s.bg(rgb(p.control_hover)))
                        .child(icon(icons::CLOSE, p.muted, 17.0))
                    })
                })),
        )
        .child(dynamic(move || {
            let entries = results.get();
            if entries.is_empty() {
                return view()
                    .items_center()
                    .py(px(30.0))
                    .child(body(p, lang.t("desk-no-results")));
            }
            super::grid(
                &entries,
                if narrow { 1 } else { 2 },
                12.0,
                |(library, tool)| library_card(shell, p, lang, library, tool),
            )
            .test_id("lawnforge-libraries-grid")
            .mt(px(6.0))
        }))
}

fn library_card(
    shell: Shell,
    p: Palette,
    lang: I18n,
    library: LibraryDescriptor,
    tool: Option<ToolDescriptor>,
) -> View {
    let badge = tool.map_or_else(
        || {
            view()
                .size(px(42.0))
                .items_center()
                .justify_center()
                .child(icon(
                    icons::route(crate::navigation::AppRoute::Libraries),
                    p.accent_text,
                    24.0,
                ))
        },
        |tool| super::tool_badge(p, tool, 42.0),
    );
    let name = lang.t_args("github-open-library", &[("name", library.name.to_owned())]);
    view()
        .test_id("lawnforge-library-card")
        .flex_1()
        .min_w(px(0.0))
        .p(px(18.0))
        .gap(px(12.0))
        .rounded(px(20.0))
        .border_1()
        .border_color(rgb(mix(p.tool_surface(), p.border, 75)))
        .bg(rgb(p.tool_surface()))
        .child(
            portal::external(name, library.repository)
                .rounded(px(12.0))
                .hover(move |s| s.bg(rgb(p.control_hover)))
                .gap(px(12.0))
                .child(badge)
                .child(
                    view()
                        .flex_1()
                        .min_w(px(0.0))
                        .gap(px(2.0))
                        .child(label(library.name, 17.0, 650, p.ink).truncate())
                        .child(
                            label(format!("v{}", library.version), 12.0, 500, p.muted)
                                .test_id("lawnforge-library-version")
                                .font_family("monospace"),
                        ),
                )
                .child(icon(portal::EXTERNAL, p.muted, 19.0)),
        )
        .child(body(p, lang.t(&format!("library-{}-overview", library.name))).flex_grow(1.0))
        .child(
            view().flex_row().flex_wrap().gap(px(6.0)).children(
                library
                    .tags
                    .iter()
                    .map(|tag| chip(p, *tag, false).test_id("lawnforge-library-tag")),
            ),
        )
        .child(tool.map(|tool| {
            let title = tool.open_label(lang);
            button(title.clone(), move || shell.open(tool.route()))
                .test_id(&format!("lawnforge-library-launch-{}", tool.slug))
                .focusable(true)
                .min_h(px(40.0))
                .px(px(14.0))
                .py(px(5.0))
                .rounded_full()
                .bg(rgb(p.accent_soft))
                .hover(move |s| s.bg(rgb(mix(p.accent_soft, p.accent, 15))))
                .child(label(title, 13.0, 600, p.on_soft))
                .child(icon(icons::ARROW, p.on_soft, 17.0))
        }))
}

fn principles(p: Palette, lang: I18n, narrow: bool) -> View {
    view()
        .test_id("lawnforge-libraries-principles")
        .gap(px(12.0))
        .when(!narrow, |s| s.flex_row())
        .children(["release", "gui", "compose"].map(|name| {
            card(p, 20.0)
                .p(px(18.0))
                .gap(px(8.0))
                .when(!narrow, |v| v.flex_1())
                .child(
                    heading(p, lang.t(&format!("libraries-principle-{name}-title")))
                        .text_size(px(17.0)),
                )
                .child(body(p, lang.t(&format!("libraries-principle-{name}-body"))))
        }))
}
