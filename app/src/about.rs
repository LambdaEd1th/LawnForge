use nsh_core::{StyleKey, StyleValue, element::Style, prelude::*};

use crate::{
    i18n::I18n,
    tool_registry::{TOOLS, ToolDescriptor},
    ui::{
        Palette, PortalText, button, card, label, mix, portal_kicker, workspace::document_shadow,
    },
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

pub(crate) fn page(palette: Palette, i18n: I18n, host_width: f32) -> View {
    let viewport = untracked(window).width.0;
    let narrow = host_width <= 590.0;
    let phone = viewport <= 720.0;
    let title_size = if phone {
        34.0
    } else {
        (viewport * 0.042).clamp(32.0, 48.0)
    };
    let columns = if narrow {
        1u16
    } else if host_width <= 820.0 {
        2
    } else {
        3
    };
    let track = match columns {
        1 => "minmax(0, 1fr)",
        2 => "repeat(2, minmax(0, 1fr))",
        _ => "repeat(3, minmax(0, 1fr))",
    };
    let about = view()
        .w_full()
        .max_w(px(1040.0))
        .min_w(px(0.0))
        .test_id("toolkit-about-content")
        .child(
            view()
                .test_id("toolkit-about-hero")
                .px(px(if phone { 15.0 } else { 8.0 }))
                .pt(px(if phone { 20.0 } else { 18.0 }))
                .pb(px(if phone { 24.0 } else { 30.0 }))
                .child(
                    portal_kicker(i18n.t("about-kicker"), palette.accent_text)
                        .test_id("toolkit-about-kicker"),
                )
                .child(
                    label(i18n.t("about-title"), title_size, 850, palette.ink)
                        .line_height(px(title_size * 1.08))
                        .letter_spacing(px(title_size * -0.045))
                        .mt(px(8.0))
                        .role(AccessibilityRole::Header)
                        .accessibility_level(1),
                )
                .child(
                    label(i18n.t("about-intro"), 14.0, 500, palette.muted)
                        .test_id("toolkit-about-intro")
                        .max_w(px(720.0))
                        .mt(px(13.0))
                        .line_height(px(24.5)),
                ),
        )
        .child(
            view()
                .grid()
                .grid_template_columns(track)
                .gap(px(16.0))
                .child(mission(palette, i18n, narrow).col_span(columns.min(2)))
                .child(maintainer(palette, i18n, narrow, columns == 3))
                .child(stack(palette, i18n, narrow))
                .child(credits(palette, i18n, narrow).col_span(columns.min(2)))
                .child(workspaces(palette, i18n, narrow).col_span_full())
                .child(notice(palette, i18n, narrow).col_span_full()),
        )
        .child(footer(palette, i18n, phone));
    view()
        .flex_1()
        .min_h(px(0.0))
        .test_id("toolkit-about")
        .child(
            scroll().flex_1().min_h(px(0.0)).w_full().child(
                view()
                    .items_center()
                    .w_full()
                    .px(px(if phone { 7.0 } else { 22.0 }))
                    .pt(px(if phone { 8.0 } else { 22.0 }))
                    .pb(px(if phone { 28.0 } else { 48.0 }))
                    .child(about),
            ),
        )
}

fn panel(palette: Palette, narrow: bool) -> View {
    card(palette, if narrow { 21.0 } else { 16.0 })
        .p(px(if narrow { 20.0 } else { 24.0 }))
        .shadow(document_shadow(palette.dark))
        .bg(rgb(palette.card))
        .hover(move |s| {
            s.border_color(rgb(mix(palette.border, palette.accent, 28)))
                .shadow(raised_shadow(palette))
        })
        .transition()
        .duration(220.0)
        .style_when(reduce_motion, |style| style.transition_none())
}

fn kicker(palette: Palette, text: String) -> nsh_core::element::Text {
    portal_kicker(text, palette.faint)
}

fn title(palette: Palette, text: String) -> nsh_core::element::Text {
    PortalText::CardTitle
        .label(text, 800, palette.ink)
        .letter_spacing(px(-0.34))
        .role(AccessibilityRole::Header)
        .accessibility_level(2)
}

fn body(palette: Palette, text: String) -> nsh_core::element::Text {
    label(text, 12.0, 400, palette.muted).line_height(px(21.0))
}

fn chip(palette: Palette, value: impl Into<SharedString>, strong: bool) -> View {
    view()
        .rounded_full()
        .px(px(9.0))
        .h(px(if strong { 25.0 } else { 27.0 }))
        .justify_center()
        .flex_shrink_0()
        .when(!strong, |view| {
            view.border_1().border_color(rgb(palette.border))
        })
        .bg(rgb(if strong {
            palette.accent_soft
        } else {
            palette.control
        }))
        .child(
            label(
                value,
                11.0,
                750,
                if strong {
                    palette.accent_text
                } else {
                    palette.muted
                },
            )
            .line_height(px(13.0)),
        )
}

fn shadow(y: f32, blur: f32, spread: f32, color: u32) -> BoxShadow {
    BoxShadow {
        offset_y: px(y),
        blur: px(blur),
        spread: px(spread),
        color: rgba(color).into(),
        ..Default::default()
    }
}

fn raised_shadow(palette: Palette) -> [BoxShadow; 3] {
    let [edge, contact, ambient] = if palette.dark {
        [0xffffff14, 0x00000059, 0x00000073]
    } else {
        [0x141a260f, 0x141a261a, 0x141a2638]
    };
    [
        shadow(0.0, 0.0, 1.0, edge),
        shadow(4.0, 8.0, -2.0, contact),
        shadow(16.0, 32.0, -10.0, ambient),
    ]
}

fn mission(palette: Palette, i18n: I18n, narrow: bool) -> View {
    panel(palette, narrow)
        .test_id("toolkit-about-mission")
        .child(
            view()
                .gap(px(16.0))
                .when(!narrow, |v| v.flex_row().items_start().justify_between())
                .child(
                    view()
                        .min_w(px(0.0))
                        .gap(px(4.0))
                        .child(title(palette, i18n.t("about-mission-title")))
                        .child(
                            PortalText::Caption
                                .label(
                                    i18n.t("about-mission-kicker").to_uppercase(),
                                    750,
                                    palette.faint,
                                )
                                .letter_spacing(px(0.88)),
                        ),
                )
                .child(
                    chip(palette, concat!("v", env!("CARGO_PKG_VERSION")), false)
                        .self_start()
                        .test_id("toolkit-about-version"),
                ),
        )
        .child(
            view()
                .w_full()
                .h(px(1.0))
                .my(px(17.0))
                .bg(rgb(palette.border))
                .test_id("toolkit-about-divider"),
        )
        .child(
            body(palette, i18n.t("about-mission-body-one"))
                .max_w(px(720.0))
                .test_id("toolkit-about-mission-text"),
        )
        .child(
            body(palette, i18n.t("about-mission-body-two"))
                .max_w(px(720.0))
                .mt(px(14.0)),
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap(px(7.0))
                .mt(px(18.0))
                .test_id("toolkit-about-principles")
                .children(
                    [
                        "about-principle-local",
                        "about-principle-libraries",
                        "about-principle-workspace",
                    ]
                    .map(|key| chip(palette, i18n.t(key), true)),
                ),
        )
}

fn maintainer(palette: Palette, i18n: I18n, narrow: bool, wide: bool) -> View {
    let name = i18n.t("about-maintainer-link");
    let border = mix(palette.border, palette.accent, 22);
    let mark_border = mix(palette.card, palette.accent, 52);
    let glow = "radial-gradient(circle at 50% 18%, rgba(51, 204, 187, 0.16), transparent 44%)";
    let key = StyleKey::BackgroundImage;
    panel(palette, narrow)
        .test_id("toolkit-about-maintainer-card")
        .min_h(px(if wide { 278.0 } else { 250.0 }))
        .border_color(rgb(border))
        .inline_style(Style::default().with(
            key,
            key.parse_value(StyleValue::Str(glow)).expect("About glow"),
        ))
        .hover(move |style| style.border_color(rgb(mix(palette.border, palette.accent, 40))))
        .items_center()
        .justify_center()
        .child(
            kicker(palette, i18n.t("about-maintainer"))
                .self_start()
                .mb(px(18.0)),
        )
        .child(
            external(name, PROFILE)
                .relative()
                .w(px(82.0))
                .h(px(82.0))
                .rounded_full()
                .flex_shrink_0()
                .overflow_hidden()
                .border(px(3.0))
                .border_color(rgb(mark_border))
                .bg_linear(deg(145.0))
                .gradient_from(rgb(0x49cdbd))
                .gradient_to(rgb(0x238e83))
                .shadow([shadow(18.0, 35.0, 0.0, 0x2abead3d)])
                .hover(move |style| {
                    style
                        .border_color(rgb(mix(palette.card, palette.accent, 78)))
                        .translate_y(px(-2.0))
                        .shadow([shadow(20.0, 40.0, 0.0, 0x2abead52)])
                })
                .focus_visible(|style| {
                    style
                        .outline(px(2.0))
                        .outline_offset(px(3.0))
                        .outline_color(rgb(0x65ded0))
                })
                .transition()
                .duration(180.0)
                .style_when(reduce_motion, |style| style.transition_none())
                .mb(px(15.0))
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
        .child(
            label("LambdaEd1th", 21.0, 800, palette.ink)
                .line_height(px(25.0))
                .letter_spacing(px(-0.42))
                .role(AccessibilityRole::Header)
                .accessibility_level(2)
                .text_center(),
        )
        .child(
            label(
                i18n.t("about-maintainer-role"),
                11.0,
                700,
                palette.accent_text,
            )
            .mt(px(4.0))
            .line_height(px(19.25))
            .text_center(),
        )
        .child(
            PortalText::Caption
                .label(i18n.t("about-maintainer-tagline"), 400, palette.faint)
                .mt(px(19.0))
                .text_center(),
        )
}

fn stack(palette: Palette, i18n: I18n, narrow: bool) -> View {
    let technologies: [SharedString; 6] = [
        "Rust".into(),
        format!("Native Shell {}", nsh_core::element::description::VERSION).into(),
        "WGPU 31".into(),
        "WebAssembly".into(),
        "Serde".into(),
        "WebGPU".into(),
    ];
    panel(palette, narrow)
        .test_id("toolkit-about-stack")
        .min_h(px(250.0))
        .child(kicker(palette, i18n.t("about-tech-stack")))
        .child(title(palette, i18n.t("about-tech-title")).mt(px(8.0)))
        .child(
            view()
                .flex_1()
                .flex_row()
                .flex_wrap()
                .content_start()
                .gap(px(7.0))
                .mt(px(18.0))
                .children(technologies.map(|label| chip(palette, label, true))),
        )
        .child(
            view()
                .border_t_1()
                .border_color(rgb(palette.border))
                .pt(px(15.0))
                .child(
                    label(i18n.t("about-tech-body"), 11.0, 400, palette.faint)
                        .line_height(px(19.25)),
                ),
        )
}

fn external(name: String, url: &'static str) -> View {
    button(name, move || drop(open_url(url)))
        .role(AccessibilityRole::Link)
        .focusable(true)
}

fn credits(palette: Palette, i18n: I18n, narrow: bool) -> View {
    let reference = view()
        .min_w(px(0.0))
        .child(credits_heading(palette, i18n.t("about-research-title")))
        .child(
            view()
                .gap(px(11.0))
                .mt(px(14.0))
                .children(CREDITS.map(|(name, url, key)| {
                    view()
                        .flex_row()
                        .items_start()
                        .gap(px(8.0))
                        .child(
                            view()
                                .w(px(7.0))
                                .flex_shrink_0()
                                .pt(px(6.0))
                                .child(view().size(px(5.0)).rounded_full().bg(rgb(palette.accent))),
                        )
                        .child(
                            view()
                                .min_w(px(0.0))
                                .flex_1()
                                .child(
                                    external(name.into(), url)
                                        .self_start()
                                        .gap(px(5.0))
                                        .rounded(px(4.0))
                                        .focus_visible(move |style| {
                                            style
                                                .outline(px(2.0))
                                                .outline_offset(px(3.0))
                                                .outline_color(rgba((palette.accent << 8) | 0x61))
                                        })
                                        .child(
                                            label(name, 11.0, 700, palette.ink)
                                                .line_height(px(18.7)),
                                        )
                                        .child(
                                            label("↗", 11.0, 700, palette.accent_text)
                                                .line_height(px(18.7)),
                                        ),
                                )
                                .child(
                                    label(i18n.t(key), 11.0, 400, palette.muted)
                                        .line_height(px(18.7)),
                                ),
                        )
                })),
        );
    let license_caption = i18n.t("github-repository");
    let license = view()
        .min_w(px(0.0))
        .child(credits_heading(palette, i18n.t("about-license-title")))
        .child(
            label(
                format!(
                    "{} AGPL-3.0-or-later{}",
                    i18n.t("about-license-prefix"),
                    i18n.t("about-license-suffix")
                ),
                11.0,
                400,
                palette.muted,
            )
            .line_height(px(18.7))
            .mt(px(14.0)),
        )
        .child(
            external(license_caption.clone(), REPOSITORY)
                .self_start()
                .h(px(34.0))
                .mt(px(14.0))
                .px(px(11.0))
                .rounded(px(11.0))
                .border_1()
                .bg(rgb(palette.control))
                .border_color(rgb(palette.border))
                .hover(move |s| {
                    s.border_color(rgb(mix(palette.border, palette.accent, 38)))
                        .translate_y(px(-1.0))
                })
                .transition()
                .duration(160.0)
                .style_when(reduce_motion, |style| style.transition_none())
                .test_id("toolkit-repository")
                .child(label(license_caption, 11.0, 750, palette.ink))
                .child(label("↗", 12.0, 720, palette.ink)),
        );
    panel(palette, narrow)
        .test_id("toolkit-about-credits")
        .child(title(palette, i18n.t("about-credits-title")))
        .child(
            view()
                .gap(px(26.0))
                .when(!narrow, |v| v.flex_row())
                .child(reference.when(!narrow, |v| v.flex_1()))
                .child(license.when(!narrow, |v| v.flex_1())),
        )
}

fn credits_heading(palette: Palette, title: String) -> View {
    view()
        .border_b_1()
        .border_color(rgb(mix(palette.border, palette.accent, 22)))
        .pb(px(8.0))
        .child(
            PortalText::Caption
                .label(title.to_uppercase(), 800, palette.accent_text)
                .letter_spacing(px(0.88)),
        )
}

fn workspaces(palette: Palette, i18n: I18n, narrow: bool) -> View {
    panel(palette, narrow)
        .test_id("toolkit-about-formats")
        .child(
            view()
                .gap(px(16.0))
                .when(!narrow, |v| v.flex_row().items_start().justify_between())
                .child(
                    view()
                        .child(kicker(palette, i18n.t("about-workspaces-label")))
                        .child(title(palette, i18n.t("about-workspaces-title"))),
                )
                .child(
                    chip(
                        palette,
                        i18n.t_args("about-tools-count", &[("count", TOOLS.len().to_string())]),
                        false,
                    )
                    .self_start(),
                ),
        )
        .child(
            view()
                .grid()
                .mt(px(19.0))
                .gap(px(12.0))
                .grid_template_columns(if narrow {
                    "minmax(0, 1fr)"
                } else {
                    "repeat(3, minmax(0, 1fr))"
                })
                .children(TOOLS.iter().map(|tool| workspace(palette, i18n, *tool))),
        )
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
    let badge_colors = match tool.slug {
        "rsb" => Some((0x3ca58f, 0x298c78)),
        "rsb-patch" => Some((0x4f9fc4, 0x4f9fc4)),
        "dzip" => Some((0x637db4, 0x637db4)),
        "smf" => Some((0xc96f99, 0xc96f99)),
        "compiled-text" => Some((0xa682d8, 0x936ec7)),
        "crypt-data" => Some((0x5faac2, 0x4d9db5)),
        "rton" => Some((0x708eb3, 0x617fa7)),
        "particle" => Some((0xe39755, 0xd48543)),
        "reanim" => Some((0x8a77e8, 0x7965dc)),
        "wem" => Some((0x9d70c4, 0x9666bd)),
        "newton" => Some((0x4699ab, 0x34879a)),
        _ => None,
    };
    let (fill, ink) = badge_colors.map_or(
        (rgb(palette.accent_soft), palette.accent_text),
        |(fill, ink)| (rgb(fill).alpha(0.13), ink),
    );
    card(palette, 17.0)
        .p(px(17.0))
        .bg(rgb(palette.control))
        .test_id("toolkit-about-format")
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(12.0))
                .child(
                    view()
                        .test_id("toolkit-about-format-badge")
                        .min_w(px(44.0))
                        .h(px(38.0))
                        .rounded(px(12.0))
                        .bg(fill)
                        .items_center()
                        .justify_center()
                        .flex_shrink_0()
                        .accessibility_elements_hidden(true)
                        .child(label(glyph, 11.0, 850, ink).line_height(px(13.0))),
                )
                .child(
                    view()
                        .min_w(px(0.0))
                        .gap(px(3.0))
                        .child(label(tool.label, 12.0, 800, palette.ink).line_height(px(14.0)))
                        .child(
                            label(library, 11.0, 700, palette.faint)
                                .font_family("monospace")
                                .line_height(px(14.0)),
                        ),
                ),
        )
        .child(
            label(
                i18n.t(&format!("tool-{}-description", tool.slug)),
                11.0,
                400,
                palette.muted,
            )
            .line_height(px(18.7))
            .mt(px(13.0)),
        )
}

fn notice(palette: Palette, i18n: I18n, narrow: bool) -> View {
    panel(palette, narrow)
        .grid()
        .grid_template_columns(if narrow {
            "minmax(0, 1fr)"
        } else {
            "minmax(220px, 0.35fr) minmax(0, 1fr)"
        })
        .items_center()
        .gap(px(if narrow { 8.0 } else { 28.0 }))
        .child(
            view()
                .gap(px(6.0))
                .child(kicker(palette, i18n.t("about-unofficial-label")))
                .child(title(palette, i18n.t("about-notice-title"))),
        )
        .child(body(palette, i18n.t("about-notice-body")))
}

fn footer(palette: Palette, i18n: I18n, phone: bool) -> View {
    view()
        .test_id("toolkit-about-footer")
        .flex_row()
        .items_center()
        .justify_between()
        .gap(px(18.0))
        .px(px(8.0))
        .pt(px(26.0))
        .pb(px(4.0))
        .child(label("Ed1th's PvZ Toolkit", 11.0, 750, palette.muted).line_height(px(13.0)))
        .child(
            (!phone).then(|| {
                label(i18n.t("about-footer"), 11.0, 400, palette.faint).line_height(px(13.0))
            }),
        )
        .child(label("2026", 11.0, 600, palette.faint).line_height(px(13.0)))
}
