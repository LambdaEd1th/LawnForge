use nsh_core::prelude::*;

use crate::{
    home::tool_badge,
    i18n::I18n,
    shell::Shell,
    tool_registry::{TOOLS, ToolDescriptor},
    ui::{
        Palette, button, card, icon, icons, label, mix,
        portal::{self, body, chip, external, heading},
    },
};

const PROFILE: &str = "https://space.bilibili.com/8217621";
const AVATAR: &str = "https://github.com/LambdaEd1th.png?size=192";
const CREDITS: [(&str, &str, &str); 3] = [
    (
        "Twinning",
        "https://github.com/twinstar6980/Twinning",
        "about-twinning-body",
    ),
    (
        "Moesekai",
        "https://github.com/StarMoe-org/Moesekai",
        "about-moesekai-body",
    ),
    (
        "vgmstream",
        "https://github.com/vgmstream/vgmstream",
        "about-vgmstream-body",
    ),
];

pub(crate) fn page(shell: Shell, p: Palette, lang: I18n, host_width: f32) -> View {
    let phone = host_width <= 720.0;
    let width = (host_width - if phone { 24.0 } else { 40.0 }).clamp(0.0, 1040.0);
    let narrow = width < 600.0;
    let columns = if narrow {
        1u16
    } else if width < 840.0 {
        2
    } else {
        3
    };
    let content = view()
        .w(px(width))
        .test_id("lawnforge-about-content")
        .gap(px(16.0))
        .child(
            view()
                .test_id("lawnforge-about-hero")
                .rounded(px(28.0))
                .bg(rgb(p.accent_soft))
                .p(px(if phone { 20.0 } else { 32.0 }))
                .gap(px(12.0))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .child(icons::brand(p, 27.0))
                        .child(
                            label(lang.t("about-kicker"), 14.0, 600, p.on_soft)
                                .test_id("lawnforge-about-kicker"),
                        ),
                )
                .child(portal::wordmark(
                    p,
                    lang.t("about-title"),
                    if phone { 30.0 } else { 42.0 },
                ))
                .child(
                    body(p, lang.t("about-intro"))
                        .text_color(rgb(p.on_soft))
                        .max_w(px(850.0))
                        .test_id("lawnforge-about-intro"),
                ),
        )
        .child(
            view()
                .grid()
                .grid_cols(columns)
                .gap(px(16.0))
                .child(mission(p, lang, narrow).col_span(columns.min(2)))
                .child(maintainer(p, lang, narrow))
                .child(stack(p, lang, narrow))
                .child(credits(p, lang, narrow).col_span(columns.min(2)))
                .child(workspaces(shell, p, lang, columns).col_span_full())
                .child(
                    panel(p, narrow)
                        .test_id("lawnforge-about-notice")
                        .child(heading(p, lang.t("about-notice-title")))
                        .child(chip(p, lang.t("about-unofficial-label"), false).self_start())
                        .child(body(p, lang.t("about-notice-body")))
                        .col_span_full(),
                ),
        )
        .child(
            portal::footer(p, phone, lang.t("about-footer"), "2026")
                .test_id("lawnforge-about-footer"),
        );
    view()
        .flex_1()
        .min_h(px(0.0))
        .test_id("lawnforge-about")
        .child(
            scroll()
                .flex_1()
                .min_h(px(0.0))
                .items_center()
                .child(content.pt(px(if phone { 2.0 } else { 8.0 })).pb(px(32.0))),
        )
}

fn panel(p: Palette, narrow: bool) -> View {
    card(p, 22.0)
        .p(px(if narrow { 18.0 } else { 22.0 }))
        .gap(px(12.0))
        .border_color(rgb(mix(p.tool_surface(), p.border, 75)))
}

fn mission(p: Palette, lang: I18n, narrow: bool) -> View {
    panel(p, narrow)
        .test_id("lawnforge-about-mission")
        .child(
            view()
                .flex_row()
                .items_center()
                .flex_wrap()
                .justify_between()
                .gap(px(8.0))
                .child(label(lang.t("about-mission-kicker"), 13.0, 500, p.muted))
                .child(
                    chip(p, concat!("v", env!("CARGO_PKG_VERSION")), true)
                        .test_id("lawnforge-about-version"),
                ),
        )
        .child(heading(p, lang.t("about-mission-title")))
        .child(
            view()
                .h(px(1.0))
                .bg(rgb(p.border))
                .test_id("lawnforge-about-divider"),
        )
        .child(body(p, lang.t("about-mission-body-one")).test_id("lawnforge-about-mission-text"))
        .child(body(p, lang.t("about-mission-body-two")))
        .child(
            view()
                .test_id("lawnforge-about-principles")
                .flex_row()
                .flex_wrap()
                .gap(px(6.0))
                .children(
                    ["local", "libraries", "workspace"]
                        .map(|key| chip(p, lang.t(&format!("about-principle-{key}")), true)),
                ),
        )
}

fn maintainer(p: Palette, lang: I18n, narrow: bool) -> View {
    panel(p, narrow)
        .test_id("lawnforge-about-maintainer-card")
        .items_center()
        .justify_center()
        .child(label(lang.t("about-maintainer"), 13.0, 550, p.muted).self_start())
        .child(
            external(lang.t("about-maintainer-link"), PROFILE)
                .test_id("lawnforge-maintainer")
                .size(px(84.0))
                .flex_shrink_0()
                .rounded_full()
                .bg(rgb(p.accent))
                .border(px(3.0))
                .border_color(rgb(p.accent_soft))
                .hover(move |s| s.border_color(rgb(p.accent)))
                .overflow_hidden()
                .child(
                    label("E", 30.0, 750, Palette::ON_ACCENT).accessibility_elements_hidden(true),
                )
                .child(
                    image(AVATAR)
                        .absolute()
                        .inset_0()
                        .size_full()
                        .pointer_events(PointerEvents::None)
                        .accessibility_elements_hidden(true),
                ),
        )
        .child(heading(p, "LambdaEd1th".into()).text_center())
        .child(chip(p, lang.t("about-maintainer-role"), true))
        .child(body(p, lang.t("about-maintainer-tagline")).text_center())
}

fn stack(p: Palette, lang: I18n, narrow: bool) -> View {
    let technologies: [SharedString; 6] = [
        "Rust".into(),
        format!("Native Shell {}", nsh_core::element::description::VERSION).into(),
        "WGPU 31".into(),
        "WebAssembly".into(),
        "Serde".into(),
        "WebGPU".into(),
    ];
    panel(p, narrow)
        .test_id("lawnforge-about-stack")
        .child(label(lang.t("about-tech-stack"), 13.0, 550, p.muted))
        .child(heading(p, lang.t("about-tech-title")))
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap(px(7.0))
                .children(technologies.map(|name| chip(p, name, false))),
        )
        .child(body(p, lang.t("about-tech-body")))
}

fn credits(p: Palette, lang: I18n, narrow: bool) -> View {
    let reference = view()
        .min_w(px(0.0))
        .gap(px(9.0))
        .when(!narrow, |v| v.flex_1())
        .child(label(lang.t("about-research-title"), 14.0, 600, p.ink))
        .children(CREDITS.map(|(name, url, key)| {
            view()
                .gap(px(3.0))
                .child(
                    external(name.into(), url)
                        .self_start()
                        .gap(px(5.0))
                        .rounded(px(6.0))
                        .child(label(name, 14.0, 650, p.accent_text))
                        .child(icon(portal::EXTERNAL, p.accent_text, 15.0)),
                )
                .child(label(lang.t(key), 13.0, 400, p.muted).line_height(px(19.0)))
        }));
    let license = view()
        .min_w(px(0.0))
        .gap(px(12.0))
        .when(!narrow, |v| v.flex_1())
        .child(label(lang.t("about-license-title"), 14.0, 600, p.ink))
        .child(body(
            p,
            format!(
                "{} AGPL-3.0-or-later{}",
                lang.t("about-license-prefix"),
                lang.t("about-license-suffix")
            ),
        ))
        .child(portal::repository(p, lang.t("github-repository")).test_id("lawnforge-repository"));
    panel(p, narrow)
        .test_id("lawnforge-about-credits")
        .child(heading(p, lang.t("about-credits-title")))
        .child(
            view()
                .gap(px(22.0))
                .when(!narrow, |v| v.flex_row())
                .child(reference)
                .child(license),
        )
}

fn workspaces(shell: Shell, p: Palette, lang: I18n, columns: u16) -> View {
    let count = lang.t_args("about-tools-count", &[("count", TOOLS.len().to_string())]);
    panel(p, columns == 1)
        .test_id("lawnforge-about-formats")
        .child(label(lang.t("about-workspaces-label"), 13.0, 500, p.muted))
        .child(
            view()
                .flex_row()
                .items_center()
                .flex_wrap()
                .gap(px(10.0))
                .justify_between()
                .child(heading(p, lang.t("about-workspaces-title")))
                .child(chip(p, count, true)),
        )
        .child(
            view()
                .grid()
                .grid_cols(columns)
                .gap(px(10.0))
                .children(TOOLS.map(|tool| workspace(shell, p, lang, tool))),
        )
}

fn workspace(shell: Shell, p: Palette, lang: I18n, tool: ToolDescriptor) -> View {
    button(tool.open_label(lang), move || shell.open(tool.route()))
        .test_id("lawnforge-about-format")
        .focusable(true)
        .flex_col()
        .items_stretch()
        .justify_start()
        .hover(move |s| s.bg(rgb(p.accent_soft)))
        .bg(rgb(if p.dark { p.control } else { p.surface }))
        .rounded(px(16.0))
        .p(px(15.0))
        .min_w(px(0.0))
        .gap(px(10.0))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(10.0))
                .child(tool_badge(p, tool, 40.0).test_id("lawnforge-about-format-badge"))
                .child(
                    view()
                        .flex_1()
                        .min_w(px(0.0))
                        .gap(px(3.0))
                        .child(label(tool.label, 15.0, 600, p.ink).truncate())
                        .child(
                            label(tool.library, 12.0, 450, p.muted)
                                .font_family("monospace")
                                .truncate(),
                        ),
                )
                .child(icon(icons::ARROW, p.accent_text, 16.0)),
        )
        .child(
            label(
                lang.t(&format!("tool-{}-description", tool.slug)),
                13.0,
                400,
                p.muted,
            )
            .line_height(px(20.0)),
        )
}
