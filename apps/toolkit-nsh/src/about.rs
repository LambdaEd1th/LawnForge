use nsh_core::prelude::*;

use crate::{
    i18n::I18n,
    tool_registry::{TOOLS, ToolDescriptor},
    ui::{Palette, button, card, label},
};

const REPOSITORY: &str = "https://github.com/LambdaEd1th/ed1ths-pvz-toolkit";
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

pub(crate) fn page(palette: Palette, i18n: I18n, width: f32) -> View {
    let narrow = width <= 590.0;
    let compact = width <= 850.0;
    let about = view()
        .w_full()
        .max_w(px(1040.0))
        .min_w(px(0.0))
        .gap(px(16.0))
        .child(
            view()
                .px(px(8.0))
                .pt(px(18.0))
                .pb(px(14.0))
                .gap(px(8.0))
                .child(label(
                    i18n.t("about-kicker").to_uppercase(),
                    10.0,
                    800,
                    palette.accent_text,
                ))
                .child(
                    label(
                        i18n.t("about-title"),
                        (width * 0.042).clamp(32.0, 48.0),
                        850,
                        palette.ink,
                    )
                    .role(AccessibilityRole::Header)
                    .accessibility_level(1),
                )
                .child(
                    label(i18n.t("about-intro"), 14.0, 500, palette.muted)
                        .max_w(px(720.0))
                        .line_height(px(24.0)),
                ),
        );
    let about = if narrow {
        about
            .child(mission(palette, i18n, true))
            .child(maintainer(palette, i18n, true))
            .child(stack(palette, i18n, true))
            .child(credits(palette, i18n, true))
    } else if compact {
        about
            .child(mission(palette, i18n, false))
            .child(
                view()
                    .flex_row()
                    .gap(px(16.0))
                    .child(maintainer(palette, i18n, false).flex_1())
                    .child(stack(palette, i18n, false).flex_1()),
            )
            .child(credits(palette, i18n, false))
    } else {
        let third = |v: View| v.w(percentage(0.323)).flex_shrink_0();
        about
            .child(
                view()
                    .flex_row()
                    .gap(px(16.0))
                    .child(mission(palette, i18n, false).flex_1())
                    .child(third(maintainer(palette, i18n, false))),
            )
            .child(
                view()
                    .flex_row()
                    .gap(px(16.0))
                    .child(third(stack(palette, i18n, false)))
                    .child(credits(palette, i18n, false).flex_1()),
            )
    };
    view()
        .flex_1()
        .min_h(px(0.0))
        .test_id("toolkit-about")
        .child(
            scroll().flex_1().min_h(px(0.0)).w_full().child(
                view()
                    .items_center()
                    .w_full()
                    .px(px(if narrow { 10.0 } else { 22.0 }))
                    .pt(px(if narrow { 6.0 } else { 17.0 }))
                    .pb(px(46.0))
                    .child(
                        about
                            .child(workspaces(palette, i18n, narrow))
                            .child(notice(palette, i18n, narrow))
                            .child(footer(palette, i18n, narrow)),
                    ),
            ),
        )
}

fn panel(palette: Palette, narrow: bool) -> View {
    card(palette, if narrow { 21.0 } else { 26.0 })
        .p(px(if narrow { 20.0 } else { 24.0 }))
        .gap(px(12.0))
        .shadow_sm()
        .bg(rgb(palette.card))
        .hover(move |s| s.border_color(rgba((palette.accent << 8) | 0x6a)))
}

fn kicker(palette: Palette, text: String) -> nsh_core::element::Text {
    label(text.to_uppercase(), 11.0, 800, palette.faint)
}

fn title(palette: Palette, text: String) -> nsh_core::element::Text {
    label(text, 19.0, 750, palette.ink)
        .role(AccessibilityRole::Header)
        .accessibility_level(2)
}

fn body(palette: Palette, text: String) -> nsh_core::element::Text {
    label(text, 12.0, 500, palette.muted).line_height(px(21.0))
}

fn chip(palette: Palette, value: impl Into<SharedString>, strong: bool) -> View {
    card(palette, 12.0)
        .px(px(10.0))
        .py(px(5.0))
        .flex_shrink_0()
        .bg(rgb(if strong {
            palette.accent_soft
        } else {
            palette.control
        }))
        .child(label(
            value,
            11.0,
            710,
            if strong {
                palette.accent_text
            } else {
                palette.muted
            },
        ))
}

fn mission(palette: Palette, i18n: I18n, narrow: bool) -> View {
    panel(palette, narrow)
        .child(
            view()
                .gap(px(6.0))
                .when(!narrow, |v| v.flex_row().items_start().justify_between())
                .child(
                    view()
                        .gap(px(4.0))
                        .child(title(palette, i18n.t("about-mission-title")))
                        .child(kicker(palette, i18n.t("about-mission-kicker"))),
                )
                .child(view().items_start().child(chip(
                    palette,
                    concat!("v", env!("CARGO_PKG_VERSION")),
                    true,
                ))),
        )
        .child(view().w_full().h(px(1.0)).bg(rgb(palette.border)))
        .child(body(palette, i18n.t("about-mission-body-one")))
        .child(body(palette, i18n.t("about-mission-body-two")))
        .child(
            view().flex_row().flex_wrap().gap(px(7.0)).children(
                [
                    "about-principle-local",
                    "about-principle-libraries",
                    "about-principle-workspace",
                ]
                .map(|key| chip(palette, i18n.t(key), true)),
            ),
        )
}

fn maintainer(palette: Palette, i18n: I18n, narrow: bool) -> View {
    let name = i18n.t("about-maintainer-link");
    panel(palette, narrow)
        .min_h(px(269.0))
        .items_center()
        .child(kicker(palette, i18n.t("about-maintainer")).self_start())
        .child(view().min_h(px(6.0)).flex_1())
        .child(
            external(name, PROFILE)
                .w(px(82.0))
                .h(px(82.0))
                .rounded(px(41.0))
                .overflow_hidden()
                .border_2()
                .border_color(rgba((palette.accent << 8) | 0xb0))
                .bg(rgb(0x28a193))
                .test_id("toolkit-maintainer")
                .child(label("E", 30.0, 850, 0xffffff).accessibility_elements_hidden(true))
                .child(
                    image(AVATAR)
                        .absolute()
                        .inset_0()
                        .size_full()
                        .pointer_events(PointerEvents::None)
                        .accessibility_elements_hidden(true),
                ),
        )
        .child(title(palette, "LambdaEd1th".into()).text_center())
        .child(
            label(
                i18n.t("about-maintainer-role"),
                11.0,
                700,
                palette.accent_text,
            )
            .text_center(),
        )
        .child(label(i18n.t("about-maintainer-tagline"), 11.0, 510, palette.faint).text_center())
        .child(view().min_h(px(6.0)).flex_1())
}

fn stack(palette: Palette, i18n: I18n, narrow: bool) -> View {
    let technologies: [SharedString; 6] = [
        "Rust".into(),
        format!("Native Shell {}", nsh_core::element::description::VERSION).into(),
        "WGPU 30".into(),
        "WebAssembly".into(),
        "Serde".into(),
        "WebGPU".into(),
    ];
    panel(palette, narrow)
        .min_h(px(if narrow { 205.0 } else { 250.0 }))
        .child(kicker(palette, i18n.t("about-tech-stack")))
        .child(title(palette, i18n.t("about-tech-title")))
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap(px(7.0))
                .children(technologies.map(|label| chip(palette, label, true))),
        )
        .child(view().flex_1())
        .child(body(palette, i18n.t("about-tech-body")))
}

fn external(name: String, url: &'static str) -> View {
    button(name, move || drop(open_url(url)))
        .role(AccessibilityRole::Link)
        .focusable(true)
}

fn credits(palette: Palette, i18n: I18n, narrow: bool) -> View {
    let reference = view()
        .min_w(px(0.0))
        .gap(px(8.0))
        .child(label(
            i18n.t("about-research-title").to_uppercase(),
            11.0,
            750,
            palette.faint,
        ))
        .children(CREDITS.map(|(name, url, key)| {
            view()
                .gap(px(3.0))
                .child(
                    external(name.into(), url)
                        .self_start()
                        .gap(px(5.0))
                        .hover(move |s| s.bg(rgb(palette.accent_soft)))
                        .rounded(px(4.0))
                        .child(label(name, 12.0, 715, palette.ink))
                        .child(label("↗", 12.0, 690, palette.accent_text)),
                )
                .child(body(palette, i18n.t(key)))
        }));
    let license_caption = i18n.t("github-repository");
    let license = view()
        .min_w(px(0.0))
        .gap(px(8.0))
        .child(label(
            i18n.t("about-license-title").to_uppercase(),
            11.0,
            750,
            palette.faint,
        ))
        .child(body(
            palette,
            format!(
                "{} AGPL-3.0-or-later{}",
                i18n.t("about-license-prefix"),
                i18n.t("about-license-suffix")
            ),
        ))
        .child(
            external(license_caption.clone(), REPOSITORY)
                .self_start()
                .h(px(34.0))
                .px(px(11.0))
                .rounded(px(11.0))
                .border_1()
                .bg(rgb(palette.control))
                .border_color(rgb(palette.border))
                .hover(move |s| s.bg(rgb(palette.accent_soft)))
                .test_id("toolkit-repository")
                .child(label(license_caption, 11.0, 750, palette.ink))
                .child(label("↗", 12.0, 720, palette.accent_text)),
        );
    panel(palette, narrow)
        .child(title(palette, i18n.t("about-credits-title")))
        .child(
            view()
                .gap(px(18.0))
                .when(!narrow, |v| v.flex_row())
                .child(reference.when(!narrow, |v| v.flex_1()))
                .child(license.when(!narrow, |v| v.flex_1())),
        )
}

fn workspaces(palette: Palette, i18n: I18n, narrow: bool) -> View {
    let count = if narrow { 1 } else { 3 };
    panel(palette, narrow)
        .child(
            view()
                .gap(px(7.0))
                .when(!narrow, |v| v.flex_row().items_center().justify_between())
                .child(
                    view()
                        .gap(px(4.0))
                        .child(kicker(palette, i18n.t("about-workspaces-label")))
                        .child(title(palette, i18n.t("about-workspaces-title"))),
                )
                .child(view().items_start().child(chip(
                    palette,
                    i18n.t_args("about-tools-count", &[("count", TOOLS.len().to_string())]),
                    true,
                ))),
        )
        .children(TOOLS.chunks(count).map(|tools| {
            view()
                .gap(px(12.0))
                .when(!narrow, |v| v.flex_row())
                .children(tools.iter().map(|tool| {
                    workspace(palette, i18n, *tool).when(!narrow, |v| v.w(percentage(0.325)))
                }))
        }))
}

fn workspace(palette: Palette, i18n: I18n, tool: ToolDescriptor) -> View {
    let (glyph, library) = match tool.slug {
        "rsb" => ("RSB", "rsb-archive"),
        "rsb-patch" => ("⇄", "rsb-patch"),
        "pak" => ("PAK", "pak-archive"),
        "dzip" => ("◇", "dzip-archive"),
        "smf" => ("◇", "smf-container"),
        "compiled-text" => ("≋", "compiled-text"),
        "crypt-data" => ("◈", "crypt-data"),
        "rton" => ("RTON", "serde-rton"),
        "pam" => ("PAM", "pam-codec"),
        "particle" => ("✦", "particle-codec"),
        "reanim" => ("◫", "reanim-codec"),
        "wem" => ("WEM", "wem-audio"),
        "bnk" => ("BNK", "bnk-archive"),
        "newton" => ("N", "newton-manifest"),
        _ => unreachable!("about metadata for {}", tool.slug),
    };
    card(palette, 17.0)
        .p(px(15.0))
        .gap(px(8.0))
        .bg(rgb(palette.surface))
        .test_id("toolkit-about-format")
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(10.0))
                .child(
                    view()
                        .w(px(44.0))
                        .h(px(38.0))
                        .rounded(px(12.0))
                        .bg(rgb(palette.accent_soft))
                        .items_center()
                        .justify_center()
                        .flex_shrink_0()
                        .child(label(glyph, 11.0, 825, palette.accent_text)),
                )
                .child(
                    view()
                        .min_w(px(0.0))
                        .gap(px(3.0))
                        .child(label(tool.label, 13.0, 720, palette.ink))
                        .child(label(library, 10.0, 630, palette.accent_text)),
                ),
        )
        .child(body(
            palette,
            i18n.t(&format!("tool-{}-description", tool.slug)),
        ))
}

fn notice(palette: Palette, i18n: I18n, narrow: bool) -> View {
    panel(palette, narrow)
        .when(!narrow, |v| v.flex_row().items_center())
        .child(
            view()
                .gap(px(4.0))
                .child(kicker(palette, i18n.t("about-unofficial-label")))
                .child(title(palette, i18n.t("about-notice-title"))),
        )
        .child(body(palette, i18n.t("about-notice-body")).when(!narrow, |v| v.flex_1()))
}

fn footer(palette: Palette, i18n: I18n, narrow: bool) -> View {
    view()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .py(px(8.0))
        .border_t_1()
        .border_color(rgb(palette.border))
        .child(label("Ed1th's PvZ Toolkit", 11.0, 720, palette.ink))
        .child(
            view()
                .flex_1()
                .items_center()
                .child((!narrow).then(|| {
                    label(i18n.t("about-footer"), 11.0, 500, palette.muted).text_center()
                })),
        )
        .child(label("2026", 11.0, 720, palette.muted))
}
