use super::kicker;
use nsh_core::prelude::*;
use nsh_core::{
    ColorStop, Gradient, GradientKind, GradientSize, PropertyValue, StyleKey, element::Style,
};

use crate::{
    i18n::I18n,
    library_registry::{LIBRARIES, LibraryDescriptor},
    ui::{Palette, PortalText, button, card, label},
};

const REPOSITORY: &str = "https://github.com/LambdaEd1th/ed1ths-pvz-toolkit";

#[derive(Clone, Copy)]
struct Layout {
    narrow: bool,
    stacked_hero: bool,
    scroll_inset: f32,
    frame: f32,
    hero_padding: f32,
    hero_gap: f32,
    title_size: f32,
}

impl Layout {
    fn new(content_width: f32, window_width: f32) -> Self {
        // The legacy grid and the hero respond to the content container,
        // while the scroll gutters and fluid font sizes use the viewport.
        let narrow = content_width <= 590.0;
        let scroll_inset = if window_width <= 720.0 { 7.0 } else { 22.0 };
        Self {
            narrow,
            stacked_hero: content_width <= 820.0,
            scroll_inset,
            frame: (content_width - 2.0 * scroll_inset).clamp(0.0, 1120.0),
            hero_padding: (window_width * 0.05).clamp(30.0, 58.0),
            hero_gap: if narrow {
                24.0
            } else {
                (window_width * 0.06).clamp(30.0, 82.0)
            },
            title_size: if narrow {
                33.0
            } else {
                (window_width * 0.04).clamp(31.0, 48.0)
            },
        }
    }
}

pub(crate) fn page(palette: Palette, i18n: I18n, content_width: f32, window_width: f32) -> Scroll {
    let layout = Layout::new(content_width, window_width);
    scroll()
        .test_id("toolkit-libraries")
        .flex_1()
        .min_h(px(0.0))
        .child(
            view()
                .w_full()
                .items_center()
                .px(px(layout.scroll_inset))
                .pt(px(if window_width <= 720.0 { 8.0 } else { 22.0 }))
                .pb(px(if window_width <= 720.0 { 28.0 } else { 48.0 }))
                .child(
                    view()
                        .w_full()
                        .max_w(px(1120.0))
                        .min_w(px(0.0))
                        .child(hero(palette, i18n, layout))
                        .child(format_section(palette, i18n, layout))
                        .child(principles(palette, i18n, layout.narrow))
                        .child(footer(palette, i18n, layout.narrow)),
                ),
        )
}

fn strong_surface(palette: Palette, alpha: u32) -> AdaptiveColor {
    rgba(
        ((if palette.dark {
            palette.control
        } else {
            palette.card
        }) << 8)
            | alpha,
    )
    .into()
}

fn library_shadow(palette: Palette, elevated: bool) -> Vec<BoxShadow> {
    let shadow = |y, blur, spread, color| BoxShadow {
        offset_y: px(y),
        blur: px(blur),
        spread: px(spread),
        color,
        ..Default::default()
    };
    let ink = rgb(if palette.dark { 0x000000 } else { 0x141a26 });
    let edge = if palette.dark {
        rgb(0xffffff).alpha(0.08)
    } else {
        ink.alpha(0.06)
    };
    let mut layers = vec![
        shadow(0.0, 0.0, 1.0, edge.into()),
        shadow(
            1.0,
            2.0,
            0.0,
            ink.alpha(if palette.dark { 0.30 } else { 0.06 }).into(),
        ),
    ];
    if elevated {
        layers.push(shadow(
            4.0,
            12.0,
            -4.0,
            ink.alpha(if palette.dark { 0.40 } else { 0.16 }).into(),
        ));
    }
    layers
}

fn external(name: String, url: &'static str) -> View {
    button(name, move || drop(open_url(url)))
        .role(AccessibilityRole::Link)
        .focusable(true)
}

fn hero(palette: Palette, i18n: I18n, layout: Layout) -> View {
    let padding = if layout.narrow {
        22.0
    } else {
        layout.hero_padding
    };
    let sky = if palette.dark { 0x6dbeff } else { 0x0075b1 };
    let link = i18n.t("libraries-toolkit-github");
    let link_ink = if palette.dark { 0x17181a } else { 0xffffff };
    let flare = rgb(palette.accent_soft);
    let gradient = Gradient {
        kind: GradientKind::Radial {
            circle: true,
            size: GradientSize::FarthestCorner,
            x: percentage(0.82),
            y: percentage(0.18),
        },
        stops: vec![
            ColorStop {
                color: flare.into(),
                position: Some(percentage(0.0).into()),
            },
            ColorStop {
                color: flare.alpha(0.0).into(),
                position: Some(percentage(0.35).into()),
            },
        ],
        repeating: false,
    };
    let background = Style::default().with(
        StyleKey::BackgroundImage,
        PropertyValue::Gradients(vec![gradient].into()),
    );
    card(palette, if layout.narrow { 24.0 } else { 30.0 })
        .test_id("toolkit-libraries-hero")
        .bg(strong_surface(palette, 235))
        .inline_style(background)
        .shadow(library_shadow(palette, true))
        .overflow_hidden()
        .px(px(padding))
        .py(px(if layout.narrow { 26.0 } else { padding }))
        .gap(px(layout.hero_gap))
        .when(!layout.stacked_hero, |v| v.flex_row().items_center())
        .child(
            view()
                .test_id("toolkit-libraries-hero-glow")
                .absolute()
                .right(px(-90.0))
                .bottom(px(-150.0))
                .w(px(330.0))
                .h(px(330.0))
                .rounded_full()
                .pointer_events(PointerEvents::None)
                .bg(rgb(sky).alpha(0.08))
                .blur(px(20.0)),
        )
        .child(
            view()
                .min_w(px(0.0))
                .when(!layout.stacked_hero, |v| v.flex_1())
                .child(kicker(palette, i18n.t("libraries-kicker")))
                .child(
                    label(
                        i18n.t("libraries-title"),
                        layout.title_size,
                        850,
                        palette.ink,
                    )
                    .role(AccessibilityRole::Header)
                    .accessibility_level(1)
                    .line_height(px(layout.title_size * 1.08))
                    .max_w(px(670.0))
                    .letter_spacing(px(-layout.title_size * 0.045))
                    .mt(px(10.0)),
                )
                .child(
                    label(i18n.t("libraries-intro"), 13.0, 400, palette.muted)
                        .line_height(px(22.75))
                        .max_w(px(660.0))
                        .mt(px(16.0)),
                )
                .child(
                    external(link.clone(), REPOSITORY)
                        .test_id("toolkit-libraries-repository")
                        .self_start()
                        .mt(px(24.0))
                        .px(px(17.0))
                        .min_h(px(45.0))
                        .rounded(px(14.0))
                        .bg(rgb(if palette.dark {
                            palette.accent
                        } else {
                            palette.accent_text
                        }))
                        .hover(|s| s.shadow_md())
                        .focus_visible(move |s| {
                            s.outline(px(2.0))
                                .outline_offset(px(2.0))
                                .outline_color(rgb(palette.accent_text))
                        })
                        .child(label(link, 12.0, 650, link_ink))
                        .child(label("↗", 12.0, 650, link_ink).accessibility_elements_hidden(true)),
                ),
        )
        .child(summary(palette, i18n, layout))
}

fn summary(palette: Palette, i18n: I18n, layout: Layout) -> View {
    let row = layout.stacked_hero && !layout.narrow;
    view()
        .test_id("toolkit-libraries-summary")
        .role(AccessibilityRole::Group)
        .label(i18n.t("libraries-summary-label"))
        .gap(px(9.0))
        .when(row, |v| v.flex_row())
        .when(!layout.stacked_hero, |v| {
            let inner = layout.frame - 2.0 * layout.hero_padding - layout.hero_gap;
            v.flex_shrink_0().w(px((inner * 0.375).max(300.0)))
        })
        .children(
            [
                (
                    LIBRARIES.len().to_string(),
                    "libraries-independent-repositories",
                ),
                ("Rust".to_string(), "libraries-typed-apis"),
                ("No SDK".to_string(), "libraries-depend-only"),
            ]
            .map(|(value, key)| {
                card(palette, 18.0)
                    .test_id("toolkit-libraries-stat")
                    .min_h(px(68.0))
                    .px(px(15.0))
                    .py(px(10.0))
                    .bg(strong_surface(palette, 194))
                    .shadow(library_shadow(palette, false))
                    .when(row, |v| v.flex_1().justify_center().gap(px(4.0)))
                    .when(!row, |v| v.flex_row().items_center().gap(px(14.0)))
                    .child(
                        label(value, 19.0, 850, palette.accent_text)
                            .number_of_lines(1)
                            .when(!row, |v| v.min_w(px(72.0)).flex_shrink_0()),
                    )
                    .child(
                        label(i18n.t(key), 11.0, 700, palette.muted)
                            .line_height(px(15.95))
                            .when(!row, |v| v.flex_1()),
                    )
            }),
        )
}

fn format_section(palette: Palette, i18n: I18n, layout: Layout) -> View {
    let columns = if layout.narrow { 1 } else { 2 };
    let count = i18n.t_args(
        "libraries-repository-count",
        &[("count", LIBRARIES.len().to_string())],
    );
    view()
        .test_id("toolkit-libraries-catalog")
        .mt(px(34.0))
        .child(
            view()
                .px(px(7.0))
                .gap(px(20.0))
                .when(!layout.narrow, |v| {
                    v.flex_row().items_end().justify_between()
                })
                .child(
                    view()
                        .gap(px(7.0))
                        .child(kicker(palette, i18n.t("libraries-format-crates")))
                        .child(
                            PortalText::LibraryTitle
                                .label(i18n.t("libraries-section-title"), 830, palette.ink)
                                .letter_spacing(px(-0.575))
                                .role(AccessibilityRole::Header)
                                .accessibility_level(2),
                        ),
                )
                .child(
                    view()
                        .when(layout.narrow, |v| v.self_start())
                        .flex_shrink_0()
                        .px(px(9.0))
                        .py(px(6.0))
                        .rounded_full()
                        .bg(rgb(palette.accent_soft))
                        .child(
                            PortalText::Caption
                                .label(count.to_uppercase(), 700, palette.accent_text)
                                .letter_spacing(px(0.44)),
                        ),
                ),
        )
        .child(
            label(i18n.t("libraries-section-intro"), 11.0, 400, palette.muted)
                .line_height(px(18.7))
                .max_w(px(760.0))
                .mx(px(7.0))
                .mt(px(12.0))
                .mb(px(21.0)),
        )
        .child(
            view()
                .test_id("toolkit-libraries-grid")
                .gap(px(13.0))
                .children(LIBRARIES.chunks(columns).map(|row| {
                    view().flex_row().items_stretch().gap(px(13.0)).children(
                        row.iter()
                            .map(|&library| library_card(palette, i18n, library, layout.narrow)),
                    )
                })),
        )
}

fn mix(accent: u32, base: u32, percent: u32) -> u32 {
    [0, 8, 16].into_iter().fold(0, |color, shift| {
        let channel = |rgb: u32| (rgb >> shift) & 0xff;
        color
            | (((channel(accent) * percent + channel(base) * (100 - percent) + 50) / 100) << shift)
    })
}

fn library_card(palette: Palette, i18n: I18n, library: LibraryDescriptor, narrow: bool) -> View {
    let accent = match library.family {
        "archive" => 0x3ca58f,
        "patch" => 0x4f9fc4,
        "container" => 0xc96f99,
        "data" => 0x708eb3,
        "animation" => 0x8a77e8,
        "audio" => 0x9d70c4,
        "security" => 0xd48543,
        _ => palette.accent,
    };
    let marker = mix(accent, palette.ink, 82);
    let highlight = mix(accent, palette.border, 40);
    let name = i18n.t_args("github-open-library", &[("name", library.name.to_string())]);
    external(name, library.repository)
        .test_id("toolkit-library-card")
        .flex_col()
        .items_stretch()
        .justify_start()
        .gap(px(0.0))
        .min_w(px(0.0))
        .flex_1()
        .min_h(px(if narrow { 205.0 } else { 215.0 }))
        .p(px(if narrow { 19.0 } else { 21.0 }))
        .rounded(px(22.0))
        .border_1()
        .border_color(rgb(palette.border))
        .bg(strong_surface(palette, 224))
        .bg_linear(deg(145.0))
        .gradient_from(rgba((accent << 8) | 15))
        .gradient_to(rgba(accent << 8))
        .gradient_to_position(percentage(0.46))
        .shadow(library_shadow(palette, false))
        .hover(move |s| {
            s.border_color(rgb(highlight))
                .shadow(library_shadow(palette, true))
                .translate_y(px(-3.0))
        })
        .focus_visible(move |s| {
            s.border_color(rgb(highlight))
                .outline(px(2.0))
                .outline_offset(px(2.0))
                .outline_color(rgb(accent).alpha(0.34))
                .shadow(library_shadow(palette, true))
                .translate_y(px(-3.0))
        })
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .gap(px(14.0))
                .child(mark(
                    39.0,
                    13.0,
                    17.0,
                    mix(
                        accent,
                        if palette.dark {
                            palette.control
                        } else {
                            palette.card
                        },
                        15,
                    ),
                    marker,
                ))
                .child(
                    view()
                        .px(px(8.0))
                        .py(px(5.0))
                        .border_1()
                        .border_color(rgb(palette.border))
                        .rounded_full()
                        .child(
                            label(format!("v{}", library.version), 11.0, 700, palette.faint)
                                .line_height(px(13.0))
                                .font_family("monospace"),
                        ),
                ),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .gap(px(14.0))
                .mt(px(17.0))
                .child(
                    label(library.name, 14.0, 800, palette.ink)
                        .line_height(px(17.0))
                        .font_family("monospace")
                        .number_of_lines(1),
                )
                .child(
                    label("↗", 15.0, 500, marker)
                        .line_height(px(18.0))
                        .accessibility_elements_hidden(true),
                ),
        )
        .child(
            label(
                i18n.t(&format!("library-{}-overview", library.name)),
                11.0,
                400,
                palette.muted,
            )
            .line_height(px(18.7))
            .mt(px(10.0))
            .mb(px(17.0)),
        )
        .child(view().flex_1())
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap(px(6.0))
                .children(library.tags.iter().map(|&tag| {
                    view()
                        .test_id("toolkit-library-tag")
                        .px(px(8.0))
                        .py(px(5.0))
                        .rounded_full()
                        .bg(rgb(mix(accent, palette.control, 10)))
                        .child(
                            label(tag, 11.0, 750, mix(accent, palette.ink, 72))
                                .line_height(px(13.0)),
                        )
                })),
        )
}

fn mark(size: f32, radius: f32, font: f32, surface: u32, ink: u32) -> View {
    view()
        .w(px(size))
        .h(px(size))
        .items_center()
        .justify_center()
        .rounded(px(radius))
        .bg(rgb(surface))
        .accessibility_elements_hidden(true)
        .child(label("◇", font, 400, ink))
}

fn principles(palette: Palette, i18n: I18n, narrow: bool) -> View {
    card(palette, 24.0)
        .test_id("toolkit-libraries-principles")
        .shadow(library_shadow(palette, true))
        .mt(px(22.0))
        .p(px(24.0))
        .when(!narrow, |v| v.flex_row())
        .children(
            ["release", "compose", "gui"]
                .into_iter()
                .enumerate()
                .map(|(index, key)| {
                    view()
                        .min_w(px(0.0))
                        .px(px(if narrow { 4.0 } else { 22.0 }))
                        .py(px(if narrow { 18.0 } else { 3.0 }))
                        .when(!narrow, |v| v.flex_1())
                        .when(index > 0, |v| {
                            if narrow {
                                v.border_t_1()
                            } else {
                                v.border_l_1()
                            }
                            .border_color(rgb(palette.border))
                        })
                        .child(mark(
                            31.0,
                            10.0,
                            14.0,
                            palette.accent_soft,
                            palette.accent_text,
                        ))
                        .child(
                            label(
                                i18n.t(&format!("libraries-principle-{key}-title")),
                                12.0,
                                800,
                                palette.ink,
                            )
                            .line_height(px(15.0))
                            .mt(px(13.0))
                            .role(AccessibilityRole::Header)
                            .accessibility_level(2),
                        )
                        .child(
                            label(
                                i18n.t(&format!("libraries-principle-{key}-body")),
                                11.0,
                                400,
                                palette.muted,
                            )
                            .line_height(px(18.15))
                            .mt(px(7.0)),
                        )
                }),
        )
}

fn footer(palette: Palette, i18n: I18n, narrow: bool) -> View {
    view()
        .test_id("toolkit-libraries-footer")
        .flex_row()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(px(18.0))
        .px(px(8.0))
        .pt(px(28.0))
        .pb(px(4.0))
        .child(label(i18n.t("app-name"), 11.0, 750, palette.muted).line_height(px(13.0)))
        .when(!narrow, |v| {
            v.child(
                label(i18n.t("libraries-footer"), 11.0, 400, palette.faint).line_height(px(13.0)),
            )
        })
        .child(label("AGPL-3.0-or-later", 11.0, 650, palette.faint).line_height(px(13.0)))
}
