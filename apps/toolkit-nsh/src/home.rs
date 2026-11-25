use std::{fmt::Write, sync::OnceLock};

use base64::{Engine, engine::general_purpose::STANDARD};
use nsh_core::prelude::*;

use crate::{
    i18n::I18n,
    library_registry::{LIBRARIES, LibraryDescriptor},
    navigation::AppRoute,
    shell::{Shell, available},
    tool_registry::{TOOLS, ToolDescriptor},
    ui::{Palette, button, card, label},
};

mod library_page;
pub(crate) use library_page::page as libraries;

const NARROW_MAX: f32 = 720.0;
const COMPACT_MAX: f32 = 1120.0;

pub(crate) fn dashboard(
    shell: Shell,
    palette: Palette,
    i18n: &I18n,
    content_width: f32,
    viewport_width: f32,
) -> impl IntoElement {
    let narrow = viewport_width <= NARROW_MAX;
    // Unlike the tool pages, the legacy Home scroll surface extends to the
    // screen edges while the sidebar is in overlay mode.
    let full_width = !narrow && viewport_width <= 1200.0;
    let columns = if narrow {
        1
    } else if viewport_width <= COMPACT_MAX {
        2
    } else {
        4
    };
    let available_width = if full_width {
        viewport_width
    } else {
        content_width
    };
    let frame_width = (available_width - if narrow { 12.0 } else { 32.0 }).clamp(0.0, 1040.0);
    let workspace = view()
        .gap(px(16.0))
        .children(TOOLS.chunks(columns).map(|tools| {
            view()
                .flex_row()
                .gap(px(16.0))
                .children(
                    tools
                        .iter()
                        .map(|tool| workspace_card(shell, palette, i18n, *tool, narrow)),
                )
                .children((tools.len()..columns).map(|_| view().flex_1()))
        }));

    scroll()
        .flex_1()
        .test_id("toolkit-home")
        .items_center()
        .when(full_width, |s| s.mx(px(-12.0)))
        .child(
            view()
                .w(px(frame_width))
                .pt(px(if narrow { 6.0 } else { 12.0 }))
                .pb(px(if narrow { 28.0 } else { 48.0 }))
                .gap(px(16.0))
                .child(welcome(shell, palette, i18n, frame_width, viewport_width))
                .child(
                    view()
                        .mt(px(32.0))
                        .mb(px(4.0))
                        .when(!narrow, |s| s.flex_row().items_end().justify_between())
                        .gap(px(if narrow { 10.0 } else { 36.0 }))
                        .px(px(4.0))
                        .child(
                            view()
                                .gap(px(6.0))
                                .child(kicker(palette, i18n.t("home-quick-access")))
                                .child(
                                    label(i18n.t("home-workspaces-title"), 25.0, 700, palette.ink)
                                        .letter_spacing(px(-1.0))
                                        .line_height(px(29.0)),
                                ),
                        )
                        .child(
                            label(i18n.t("home-workspaces-intro"), 11.0, 400, palette.muted)
                                .max_w(px(430.0))
                                .line_height(px(17.6))
                                .mb(px(2.0)),
                        ),
                )
                .child(workspace)
                .child(
                    view()
                        .when(!narrow, |s| s.flex_row())
                        .gap(px(16.0))
                        .child(library_panel(shell, palette, i18n))
                        .child(start_panel(palette, i18n)),
                )
                .child(
                    view()
                        .flex_row()
                        .flex_wrap()
                        .justify_between()
                        .gap(px(8.0))
                        .px(px(6.0))
                        .py(px(12.0))
                        .child(label(i18n.t("app-name"), 11.0, 750, palette.ink))
                        .child(label(i18n.t("home-footer"), 11.0, 500, palette.muted))
                        .child(label("Ed1th · 2026", 11.0, 500, palette.muted)),
                ),
        )
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PreviewLayout {
    Wide,
    Compact,
    Stacked,
    Miniature,
}

impl PreviewLayout {
    fn at_width(width: f32) -> Self {
        if width <= 480.0 {
            Self::Miniature
        } else if width <= 920.0 {
            Self::Stacked
        } else if width <= COMPACT_MAX {
            Self::Compact
        } else {
            Self::Wide
        }
    }

    fn stacked(self) -> bool {
        matches!(self, Self::Stacked | Self::Miniature)
    }
}

fn welcome(shell: Shell, palette: Palette, i18n: &I18n, width: f32, viewport_width: f32) -> View {
    // These are viewport breakpoints, independent of sidebar visibility.
    let narrow = viewport_width <= NARROW_MAX;
    let preview = PreviewLayout::at_width(viewport_width);
    let stacked = preview.stacked();
    let compact = preview == PreviewLayout::Compact;
    let (padding, top, bottom) = if narrow {
        (23.0, 30.0, 19.0)
    } else if stacked {
        (34.0, 38.0, 25.0)
    } else if compact {
        (34.0, 38.0, 38.0)
    } else {
        (42.0, 46.0, 46.0)
    };
    // The legacy compact grid has a 320 px preview track with a 4 px inset.
    let preview_width = if compact {
        316.0
    } else {
        (width - 2.0 * (padding + 1.0)).max(0.0)
    };
    let hero_size = if narrow {
        36.0
    } else {
        (viewport_width * 0.043).clamp(34.0, 54.0)
    };
    let quick_actions = [
        AppRoute::Rsb,
        AppRoute::RsbPatch,
        AppRoute::Pak,
        AppRoute::Dzip,
        AppRoute::Smf,
        AppRoute::CompiledText,
        AppRoute::Rton,
        AppRoute::Pam,
        AppRoute::Wem,
        AppRoute::Bnk,
        AppRoute::Newton,
    ];
    glass_card(palette, if narrow { 25.0 } else { 28.0 })
        .test_id("toolkit-welcome")
        .overflow_hidden()
        .px(px(padding))
        .pt(px(top))
        .pb(px(bottom))
        .gap(px(if stacked {
            6.0
        } else if compact {
            4.0
        } else {
            22.0
        }))
        .when(!stacked, |s| s.flex_row().items_center())
        .child(
            // The Dioxus hero's first wash is centered at 12% along the top
            // edge and fades to transparent at 28rem (448 logical pixels).
            view()
                .absolute()
                .top(px(-448.0))
                .left(px(width * 0.12 - 448.0))
                .size(px(896.0))
                .pointer_events(PointerEvents::None)
                .bg_radial()
                .gradient_from(rgba((palette.accent << 8) | 0x1a))
                .gradient_to(rgba(palette.accent << 8))
                .gradient_to_position(percentage(std::f32::consts::FRAC_1_SQRT_2)),
        )
        .child(
            view()
                .absolute()
                .top(px(-144.0))
                .right(px(-64.0))
                .size(px(432.0))
                .pointer_events(PointerEvents::None)
                .bg_radial()
                .gradient_from(rgba(0x3dccba2e))
                .gradient_to(rgba(0x3dccba00))
                .gradient_to_position(percentage(0.66)),
        )
        .child(
            view()
                .min_w(px(0.0))
                .when(preview == PreviewLayout::Wide, |s| s.w(relative(0.525)))
                .when(compact, |s| s.flex_1())
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .mb(px(19.0))
                        .child(
                            view()
                                .size(px(7.0))
                                .rounded_full()
                                .bg(rgb(palette.accent))
                                .ring(px(5.0))
                                .ring_color(rgb(palette.accent_soft)),
                        )
                        .child(
                            label(
                                i18n.t("home-eyebrow").to_uppercase(),
                                11.0,
                                700,
                                palette.accent_text,
                            )
                            .letter_spacing(px(1.32)),
                        ),
                )
                .child(
                    label(i18n.t("home-title"), hero_size, 800, palette.ink)
                        .max_w(px(590.0))
                        .line_height(px(hero_size * 1.08))
                        .letter_spacing(px(-hero_size * 0.055)),
                )
                .child(
                    label(
                        i18n.t("home-description"),
                        if narrow { 12.0 } else { 14.0 },
                        400,
                        palette.muted,
                    )
                    .max_w(px(560.0))
                    .line_height(px(if narrow { 20.64 } else { 24.08 }))
                    .mt(px(19.0)),
                )
                .child(
                    view()
                        .test_id("toolkit-home-actions")
                        .when(!narrow, |s| s.flex_row().flex_wrap())
                        .gap(px(10.0))
                        .mt(px(27.0))
                        .children(
                            quick_actions
                                .iter()
                                .filter_map(|route| TOOLS.iter().find(|t| t.route == *route))
                                .map(|tool| {
                                    let action = i18n.with_tool(
                                        if tool.experimental {
                                            "home-open-experimental-tool"
                                        } else {
                                            "home-open-tool"
                                        },
                                        tool.label,
                                    );
                                    let route = tool.route;
                                    button(action.clone(), move || shell.open(route))
                                        .disabled(!available(route))
                                        .h(px(45.0))
                                        .px(px(17.0))
                                        .gap(px(9.0))
                                        .bg(rgb(palette.control_hover))
                                        .rounded(px(16.0))
                                        .border_1()
                                        .border_color(rgb(palette.border))
                                        .child(glyph_tile(
                                            palette.accent_soft,
                                            palette.accent_text,
                                            tool.glyph,
                                            21.0,
                                            7.0,
                                            11.0,
                                            !matches!(
                                                route,
                                                AppRoute::RsbPatch
                                                    | AppRoute::CompiledText
                                                    | AppRoute::Pam
                                                    | AppRoute::Wem
                                            ),
                                        ))
                                        .child(label(action, 12.0, 650, palette.ink))
                                }),
                        ),
                ),
        )
        .child(welcome_preview(palette, preview_width, preview))
}

fn welcome_preview(palette: Palette, width: f32, layout: PreviewLayout) -> View {
    let stacked = layout.stacked();
    let compact = layout == PreviewLayout::Compact;
    let miniature = layout == PreviewLayout::Miniature;
    // The legacy preview scales around its right center on tablets and its
    // top center on phones. Apply that geometry before decoding the image.
    let (height, scale, origin_x, origin_y) = match layout {
        PreviewLayout::Wide => (280.0, 1.0, 0.0, 0.0),
        PreviewLayout::Compact => (280.0, 0.9, width, 140.0),
        PreviewLayout::Stacked => (248.0, 1.0, 0.0, 0.0),
        PreviewLayout::Miniature => (210.0, 0.83, width / 2.0, 0.0),
    };
    let left = |x: f32| origin_x + (x - origin_x) * scale;
    let right = |x: f32| width - left(width - x);
    let top = |y: f32| origin_y + (y - origin_y) * scale;
    let window_width = 390.0 * scale;
    let (rsb_left, rton_right) = if miniature {
        (width / 2.0 - 190.0, width / 2.0 - 200.0)
    } else if stacked {
        (width / 2.0 - 205.0, width / 2.0 - 215.0)
    } else {
        (0.0, -12.0)
    };
    view()
        .h(px(height))
        .pointer_events(PointerEvents::None)
        .when(layout == PreviewLayout::Wide, |s| s.flex_1())
        .when(compact, |s| s.w(px(width)).flex_shrink_0())
        .child(
            preview_window(palette, scale)
                .absolute()
                .top(px(top(if stacked { 21.0 } else { 40.0 })))
                .w(px(window_width))
                .when(stacked, |s| s.left(px((width - window_width) / 2.0)))
                .when(!stacked, |s| {
                    s.right(px(right(if compact { -55.0 } else { -62.0 })))
                        .rotate(deg(1.5))
                })
                .when(stacked && !miniature, |s| s.rotate(deg(1.0))),
        )
        .child(
            format_badge(palette, "RSB", "Archive", "▤", scale)
                .absolute()
                .left(px(left(rsb_left)))
                .top(px(top(13.0))),
        )
        .child(
            format_badge(palette, "RTON", "Data", "{ }", scale)
                .absolute()
                .right(px(right(rton_right)))
                .top(px(top(height - 49.0 + 12.0))),
        )
        .child(
            format_badge(palette, "PAM", "Animation", "▶", scale)
                .absolute()
                .right(px(right(-4.0)))
                .top(px(top(73.0))),
        )
        .child(
            format_badge(palette, "WEM", "Audio", "♫", scale)
                .absolute()
                .left(px(left(-8.0)))
                .top(px(top(height - 49.0 - 15.0))),
        )
}

fn preview_window(palette: Palette, scale: f32) -> View {
    static SUNFLOWER: OnceLock<String> = OnceLock::new();
    let src = SUNFLOWER.get_or_init(|| {
        let bytes = include_bytes!("../assets/home/sunflower-pam.webp");
        format!("data:image/webp;base64,{}", STANDARD.encode(bytes))
    });
    let strong = if palette.dark {
        palette.control
    } else {
        palette.card
    };
    // NSH decodes at the layout size, before transforms. Lay out the
    // square WebP at its displayed size instead of scaling a thumbnail.
    let sunflower_side = 403.2 * scale;
    card(palette, 24.0 * scale)
        .bg(rgba(if palette.dark { 0x182321f0 } else { 0xf1f8f6eb }))
        .border_color(rgba(if palette.dark { 0xffffff17 } else { 0xffffffcc }))
        .shadow([shadow(25.0 * scale, 65.0 * scale, 0.0, 0x1a635a2e)])
        .overflow_hidden()
        .h(px(240.0 * scale))
        .child(
            view()
                .flex_row()
                .flex_shrink_0()
                .items_center()
                .gap(px(5.0 * scale))
                .h(px(35.0 * scale))
                .px(px(12.0 * scale))
                .bg(rgb(strong))
                .border_b_1()
                .border_color(rgb(palette.border))
                .children(
                    [0x2cb7aab3, 0x6787823b, 0x6787823b]
                        .map(|color| view().size(px(6.0 * scale)).rounded_full().bg(rgba(color))),
                )
                .child(
                    label("TOOLKIT", 6.0 * scale, 700, palette.faint)
                        .ml(px(8.0 * scale))
                        .letter_spacing(px(0.72 * scale)),
                ),
        )
        .child(
            view()
                .flex_row()
                .flex_1()
                .child(
                    view()
                        .w(px(46.0 * scale))
                        .flex_shrink_0()
                        .gap(px(11.0 * scale))
                        .items_center()
                        .pt(px(15.0 * scale))
                        .bg(rgb(palette.control))
                        .border_r_1()
                        .border_color(rgb(palette.border))
                        .children((0..4).map(|index| {
                            view()
                                .size(px(22.0 * scale))
                                .flex_shrink_0()
                                .rounded(px(7.0 * scale))
                                .bg(rgba(if index == 0 {
                                    (palette.accent_soft << 8) | 0xff
                                } else {
                                    0x5b807a17
                                }))
                                .when(index == 0, |row| {
                                    row.shadow([BoxShadow {
                                        offset_x: px(2.0 * scale),
                                        color: rgb(palette.accent).into(),
                                        inset: true,
                                        ..Default::default()
                                    }])
                                })
                        })),
                )
                .child(
                    view()
                        .test_id("toolkit-home-preview-stage")
                        .overflow_hidden()
                        .flex_1()
                        .min_w(px(0.0))
                        .items_center()
                        .justify_center()
                        .child(
                            svg(checkerboard_source())
                                .absolute()
                                .inset_0()
                                .w_full()
                                .h_full()
                                .object_fit(ResizeMode::Stretch),
                        )
                        .child(
                            image(src.clone())
                                .test_id("toolkit-home-sunflower")
                                .absolute()
                                .left(percentage(0.5))
                                .top(percentage(0.5))
                                .ml(px(-sunflower_side / 2.0))
                                .mt(px(-sunflower_side / 2.0))
                                .size(px(sunflower_side))
                                .object_fit(ResizeMode::Contain)
                                .pointer_events(PointerEvents::None),
                        ),
                )
                .child(
                    view()
                        .w(px(76.0 * scale))
                        .flex_shrink_0()
                        .gap(px(11.0 * scale))
                        .px(px(10.0 * scale))
                        .pt(px(16.0 * scale))
                        .bg(rgb(palette.control))
                        .border_l_1()
                        .border_color(rgb(palette.border))
                        .children([7.0, 7.0, 35.0, 7.0].into_iter().enumerate().map(
                            |(index, height)| {
                                view()
                                    .h(px(height * scale))
                                    .flex_shrink_0()
                                    .bg(rgba(0x5776711f))
                                    .rounded(px(7.0 * scale))
                                    .when(index == 1, |line| line.w(relative(0.75)))
                            },
                        )),
                ),
        )
}

fn checkerboard_source() -> &'static str {
    static SOURCE: OnceLock<String> = OnceLock::new();
    SOURCE.get_or_init(|| {
        // Native SVG backends can draw a filled path without needing pattern support.
        let mut path = String::new();
        for row in 0..26 {
            for column in ((row % 2)..34).step_by(2) {
                write!(path, "M{} {}h8v8h-8z", column * 8, row * 8).expect("write to String");
            }
        }
        let svg = format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="266" height="203"><path d="{path}" fill="#466a63" fill-opacity=".05"/></svg>"##
        );
        format!("data:image/svg+xml;base64,{}", STANDARD.encode(svg))
    })
}

fn format_badge(
    palette: Palette,
    title: &'static str,
    kind: &'static str,
    glyph: &'static str,
    scale: f32,
) -> View {
    card(palette, 14.0 * scale)
        .bg(rgb(if palette.dark {
            palette.control
        } else {
            palette.card
        }))
        .border_color(rgb(if palette.dark {
            0x44474a
        } else {
            palette.control_hover
        }))
        .shadow([shadow(13.0 * scale, 32.0 * scale, 0.0, 0x1c4f4926)])
        .flex_row()
        .items_center()
        .gap(px(9.0 * scale))
        .px(px(11.0 * scale))
        .min_w(px(110.0 * scale))
        .h(px(49.0 * scale))
        .child(glyph_tile(
            palette.accent_soft,
            palette.accent_text,
            glyph,
            29.0 * scale,
            9.0 * scale,
            11.0 * scale,
            true,
        ))
        .child(
            view()
                .gap(px(scale))
                .child(label(title, 11.0 * scale, 700, palette.ink).line_height(px(12.0 * scale)))
                .child(label(kind, 7.0 * scale, 400, palette.faint).line_height(px(8.0 * scale))),
        )
}

fn workspace_card(
    shell: Shell,
    palette: Palette,
    i18n: &I18n,
    tool: ToolDescriptor,
    narrow: bool,
) -> View {
    let description = i18n.t(&format!("tool-{}-description", tool.slug));
    let action = i18n.t(&format!("tool-{}-action", tool.slug));
    let primary = if palette.dark {
        palette.accent
    } else {
        palette.accent_text
    };
    let (experimental_fill, experimental_border) = if palette.dark {
        (0x2e2a1e, 0x715f30)
    } else {
        (0xf3f0e8, 0xbfb39a)
    };
    glass_card(palette, 16.0)
        .test_id(&format!("toolkit-home-workspace-card-{}", tool.slug))
        .min_h(px(if narrow { 286.0 } else { 296.0 }))
        .flex_1()
        .overflow_hidden()
        .p(px(23.0))
        .hover(|s| s.shadow(card_shadow(palette, true)))
        .child(
            view()
                .absolute()
                .top(px(-96.0))
                .right(px(-80.0))
                .size(px(240.0))
                .rounded_full()
                .bg(rgba((palette.accent << 8) | 0x0b))
                .pointer_events(PointerEvents::None),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .child(glyph_tile(
                    palette.accent_soft,
                    primary,
                    tool.glyph,
                    48.0,
                    16.0,
                    13.0,
                    true,
                ))
                .child(if tool.experimental {
                    view()
                        .px(px(8.0))
                        .py(px(5.0))
                        .rounded_full()
                        .border_1()
                        .border_color(rgb(experimental_border))
                        .bg(rgb(experimental_fill))
                        .child(
                            label(
                                i18n.t("experimental").to_uppercase(),
                                7.0,
                                850,
                                palette.warning,
                            )
                            .letter_spacing(px(0.56)),
                        )
                        .into_element()
                } else {
                    view()
                        .size(px(8.0))
                        .rounded_full()
                        .bg(rgb(0x55b579))
                        .ring(px(5.0))
                        .ring_color(rgba(0x55b5791a))
                        .into_element()
                }),
        )
        .child(
            label(tool.label, 21.0, 700, palette.ink)
                .letter_spacing(px(-0.735))
                .line_height(px(24.0))
                .mt(px(18.0))
                .mb(px(7.0)),
        )
        .child(label(description, 11.0, 400, palette.muted).line_height(px(17.6)))
        .child(
            view()
                .mt(px(15.0))
                .mb(px(14.0))
                .flex_row()
                .flex_wrap()
                .gap(px(6.0))
                .children(tool.tags.map(|tag| chip(palette, tag))),
        )
        .child(view().flex_1())
        .child(
            button(action.clone(), move || shell.open(tool.route))
                .disabled(!available(tool.route))
                .h(px(40.0))
                .rounded(px(8.0))
                .px(px(14.0))
                .justify_between()
                .bg(rgb(palette.control))
                .border_1()
                .border_color(rgb(palette.border))
                .hover(|s| s.bg(rgb(palette.control_hover)))
                .child(label(action, 11.0, 650, palette.ink))
                .child(label("→", 14.0, 750, palette.ink)),
        )
}

fn glyph_tile(
    bg: u32,
    ink: u32,
    glyph: &'static str,
    size: f32,
    radius: f32,
    font: f32,
    monospace: bool,
) -> View {
    view()
        .size(px(size))
        .flex_shrink_0()
        .justify_center()
        .items_center()
        .rounded(px(radius))
        .bg(rgb(bg))
        .child(
            label(glyph, font, 800, ink)
                .when(monospace, |s| s.font_family("monospace"))
                .number_of_lines(1),
        )
}

fn kicker(palette: Palette, title: String) -> Text {
    label(title.to_uppercase(), 11.0, 800, palette.accent_text)
        .letter_spacing(px(1.43))
        .line_height(px(13.0))
}

fn glass_card(palette: Palette, radius: f32) -> View {
    card(palette, radius).shadow(card_shadow(palette, false))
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

fn card_shadow(palette: Palette, raised: bool) -> [BoxShadow; 3] {
    let (edge, contact, ambient) = match (palette.dark, raised) {
        (true, true) => (0xffffff14, 0x00000059, 0x00000073),
        (true, false) => (0xffffff14, 0x0000004d, 0x00000066),
        (false, true) => (0x141a260f, 0x141a261a, 0x141a2638),
        (false, false) => (0x141a260f, 0x141a260f, 0x141a2629),
    };
    let (contact_y, contact_blur, contact_spread, ambient_y, ambient_blur, ambient_spread) =
        if raised {
            (4.0, 8.0, -2.0, 16.0, 32.0, -10.0)
        } else {
            (1.0, 2.0, 0.0, 4.0, 12.0, -4.0)
        };
    [
        shadow(0.0, 0.0, 1.0, edge),
        shadow(contact_y, contact_blur, contact_spread, contact),
        shadow(ambient_y, ambient_blur, ambient_spread, ambient),
    ]
}

fn chip(palette: Palette, tag: &'static str) -> View {
    view()
        .bg(rgb(palette.control))
        .rounded(px(8.0))
        .border_1()
        .border_color(rgb(palette.border))
        .px(px(8.0))
        .py(px(5.0))
        .child(
            label(tag.to_ascii_uppercase(), 11.0, 700, palette.faint)
                .letter_spacing(px(0.33))
                .line_height(px(13.0)),
        )
}

fn library_panel(shell: Shell, palette: Palette, i18n: &I18n) -> View {
    glass_card(palette, 16.0)
        .flex_1()
        .p(px(24.0))
        .gap(px(12.0))
        .child(kicker(palette, i18n.t("home-for-developers")))
        .child(
            view()
                .flex_row()
                .justify_between()
                .items_center()
                .child(label(
                    i18n.t("home-libraries-title"),
                    20.0,
                    800,
                    palette.ink,
                ))
                .child(
                    button(i18n.t("nav-libraries"), move || {
                        shell.open(AppRoute::Libraries)
                    })
                    .child(label(
                        format!("{} crates →", LIBRARIES.len()),
                        11.0,
                        700,
                        palette.accent_text,
                    )),
                ),
        )
        .child(label(
            i18n.t("home-libraries-intro"),
            12.0,
            500,
            palette.muted,
        ))
        .children(LIBRARIES.map(|library| library_row(palette, library)))
}

fn library_row(palette: Palette, library: LibraryDescriptor) -> View {
    button(library.name, move || {
        drop(open_url(library.repository));
    })
    .justify_between()
    .flex_wrap()
    .p(px(9.0))
    .rounded(px(8.0))
    .bg(rgb(palette.surface))
    .child(label(library.name, 13.0, 700, palette.ink))
    .child(label(
        format!("{} · {}", library.family, library.version),
        10.0,
        600,
        palette.muted,
    ))
    .child(
        view()
            .flex_row()
            .flex_wrap()
            .gap(px(4.0))
            .children(library.tags.iter().map(|tag| chip(palette, tag))),
    )
}

fn start_panel(palette: Palette, i18n: &I18n) -> View {
    glass_card(palette, 16.0)
        .flex_1()
        .p(px(24.0))
        .gap(px(14.0))
        .child(kicker(palette, i18n.t("home-getting-started")))
        .child(label(i18n.t("home-start-title"), 20.0, 800, palette.ink))
        .children(
            ["one", "two", "three"]
                .iter()
                .enumerate()
                .map(|(index, key)| {
                    view()
                        .flex_row()
                        .gap(px(10.0))
                        .child(label(
                            (index + 1).to_string(),
                            13.0,
                            800,
                            palette.accent_text,
                        ))
                        .child(
                            view()
                                .flex_1()
                                .gap(px(4.0))
                                .child(label(
                                    i18n.t(&format!("home-step-{key}-title")),
                                    13.0,
                                    750,
                                    palette.ink,
                                ))
                                .child(label(
                                    i18n.t(&format!("home-step-{key}-body")),
                                    12.0,
                                    500,
                                    palette.muted,
                                )),
                        )
                }),
        )
        .child(label(
            i18n.t("home-growth-title"),
            13.0,
            750,
            palette.accent_text,
        ))
        .child(label(i18n.t("home-growth-body"), 12.0, 500, palette.muted))
}
