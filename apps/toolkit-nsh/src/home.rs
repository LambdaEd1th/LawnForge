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

pub(crate) fn dashboard(
    shell: Shell,
    palette: Palette,
    i18n: &I18n,
    content_width: f32,
    narrow: bool,
) -> impl IntoElement {
    let columns = if narrow {
        1
    } else if content_width < 840.0 {
        2
    } else {
        4
    };
    let frame_width = (content_width - if narrow { 12.0 } else { 32.0 }).min(1040.0);
    let workspace = view()
        .gap(px(16.0))
        .children(TOOLS.chunks(columns).map(|tools| {
            view()
                .flex_row()
                .gap(px(16.0))
                .children(
                    tools
                        .iter()
                        .map(|tool| workspace_card(shell, palette, i18n, *tool)),
                )
                .children((tools.len()..columns).map(|_| view().flex_1()))
        }));

    scroll()
        .flex_1()
        .test_id("toolkit-home")
        .items_center()
        .child(
            view()
                .w(px(frame_width.max(0.0)))
                .pt(px(if narrow { 6.0 } else { 12.0 }))
                .pb(px(48.0))
                .gap(px(16.0))
                .child(welcome(shell, palette, i18n, frame_width, narrow))
                .child(
                    view()
                        .mt(px(30.0))
                        .mb(px(8.0))
                        .when(!narrow, |s| s.flex_row().items_end().justify_between())
                        .gap(px(8.0))
                        .child(
                            view()
                                .gap(px(6.0))
                                .child(label(
                                    i18n.t("home-quick-access"),
                                    11.0,
                                    750,
                                    palette.accent_text,
                                ))
                                .child(label(
                                    i18n.t("home-workspaces-title"),
                                    24.0,
                                    800,
                                    palette.ink,
                                )),
                        )
                        .child(label(
                            i18n.t("home-workspaces-intro"),
                            11.0,
                            500,
                            palette.muted,
                        )),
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

fn welcome(shell: Shell, palette: Palette, i18n: &I18n, width: f32, narrow: bool) -> View {
    let stacked = width < 800.0;
    let hero_size = if narrow {
        36.0
    } else {
        (width * 0.052).clamp(34.0, 54.0)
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
    card(palette, 28.0)
        .test_id("toolkit-welcome")
        .overflow_hidden()
        .p(px(if narrow { 23.0 } else { 42.0 }))
        .py(px(if narrow { 27.0 } else { 46.0 }))
        .gap(px(22.0))
        .when(!stacked, |s| s.flex_row().items_center())
        .child(
            view()
                .absolute()
                .top(px(-144.0))
                .right(px(-64.0))
                .w(px(432.0))
                .h(px(432.0))
                .bg_radial()
                .gradient_from(rgba(0x3dccba29))
                .gradient_to(rgba(0x3dccba00))
                .gradient_to_position(percentage(0.65)),
        )
        .child(
            view()
                .min_w(px(0.0))
                .when(!stacked, |s| s.w(relative(0.525)))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .mb(px(19.0))
                        .child(
                            view()
                                .w(px(8.0))
                                .h(px(8.0))
                                .rounded_full()
                                .bg(rgb(palette.accent)),
                        )
                        .child(label(
                            i18n.t("home-eyebrow"),
                            11.0,
                            700,
                            palette.accent_text,
                        )),
                )
                .child(
                    label(i18n.t("home-title"), hero_size, 800, palette.ink)
                        .line_height(px(hero_size * 1.08))
                        .letter_spacing(px(-hero_size * 0.033)),
                )
                .child(
                    label(
                        i18n.t("home-description"),
                        if narrow { 12.0 } else { 14.0 },
                        400,
                        palette.muted,
                    )
                    .line_height(px(if narrow { 21.0 } else { 24.0 }))
                    .mt(px(19.0)),
                )
                .child(
                    view()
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
                                        .bg(rgb(palette.control_hover))
                                        .rounded(px(16.0))
                                        .border_1()
                                        .border_color(rgb(palette.border))
                                        .child(tool_glyph(palette, tool.glyph, 21.0))
                                        .child(label(action, 12.0, 650, palette.ink))
                                }),
                        ),
                ),
        )
        .child(welcome_preview(palette, width, stacked))
}

fn welcome_preview(palette: Palette, width: f32, stacked: bool) -> View {
    let narrow = width < 540.0;
    let badge_offset = if narrow { 3.0 } else { 0.0 };
    view()
        .h(px(if narrow { 174.0 } else { 280.0 }))
        .when(!stacked, |s| s.flex_1())
        .child(
            preview_window(palette, narrow)
                .absolute()
                .top(px(if narrow { 19.0 } else { 40.0 }))
                .when(stacked, |s| s.right(px(0.0)).w_full())
                .when(!stacked, |s| {
                    s.right(px(-55.0)).w(px(390.0)).rotate(deg(1.5))
                }),
        )
        .child(
            format_badge(palette, "RSB", "Archive", "▤", narrow)
                .absolute()
                .left(px(badge_offset))
                .top(px(13.0)),
        )
        .child(
            format_badge(palette, "RTON", "Data", "{ }", narrow)
                .absolute()
                .right(px(badge_offset))
                .bottom(px(if narrow { 0.0 } else { -12.0 })),
        )
        .child(
            format_badge(palette, "PAM", "Animation", "▶", narrow)
                .absolute()
                .right(px(badge_offset))
                .top(px(if narrow { 42.0 } else { 73.0 })),
        )
        .child(
            format_badge(palette, "WEM", "Audio", "♫", narrow)
                .absolute()
                .left(px(if narrow { 0.0 } else { -8.0 }))
                .bottom(px(15.0)),
        )
}

fn preview_window(palette: Palette, narrow: bool) -> View {
    static SUNFLOWER: OnceLock<String> = OnceLock::new();
    let src = SUNFLOWER.get_or_init(|| {
        let bytes = include_bytes!("../../toolkit/assets/home/sunflower-pam.webp");
        format!("data:image/webp;base64,{}", STANDARD.encode(bytes))
    });
    let stage = if palette.dark { 0x1b2926 } else { 0xe5efeb };
    card(palette, 24.0)
        .bg(rgb(palette.control))
        .overflow_hidden()
        .h(px(if narrow { 152.0 } else { 240.0 }))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(5.0))
                .h(px(35.0))
                .px(px(13.0))
                .children(
                    [palette.accent, palette.border, palette.border]
                        .map(|color| view().w(px(6.0)).h(px(6.0)).rounded_full().bg(rgb(color))),
                )
                .child(label("TOOLKIT", 7.0, 850, palette.faint).ml(px(8.0))),
        )
        .child(
            view()
                .flex_row()
                .flex_1()
                .child(
                    view()
                        .w(px(if narrow { 32.0 } else { 46.0 }))
                        .gap(px(11.0))
                        .items_center()
                        .py(px(12.0))
                        .children((0..4).map(|index| {
                            view()
                                .w(px(21.0))
                                .h(px(21.0))
                                .rounded(px(6.0))
                                .bg(rgb(if index == 0 {
                                    palette.accent_soft
                                } else {
                                    palette.control_hover
                                }))
                        })),
                )
                .child(
                    view()
                        .bg(rgb(stage))
                        .overflow_hidden()
                        .flex_1()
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
                                .w(px(if narrow { 92.0 } else { 126.0 }))
                                .h(px(if narrow { 112.0 } else { 153.0 }))
                                .object_fit(ResizeMode::Contain)
                                .scale(3.2),
                        ),
                )
                .child(
                    view()
                        .w(px(if narrow { 35.0 } else { 76.0 }))
                        .gap(px(8.0))
                        .p(px(7.0))
                        .children([8.0, 9.0, 35.0, 8.0].map(|height| {
                            view()
                                .h(px(height))
                                .bg(rgb(palette.control_hover))
                                .rounded(px(4.0))
                        })),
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
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="272" height="208"><path d="{path}" fill="#466a63" fill-opacity=".08"/></svg>"##
        );
        format!("data:image/svg+xml;base64,{}", STANDARD.encode(svg))
    })
}

fn format_badge(
    palette: Palette,
    title: &'static str,
    kind: &'static str,
    glyph: &'static str,
    narrow: bool,
) -> View {
    card(palette, 14.0)
        .bg(rgb(palette.control))
        .flex_row()
        .items_center()
        .gap(px(if narrow { 6.0 } else { 9.0 }))
        .px(px(if narrow { 8.0 } else { 11.0 }))
        .min_w(px(if narrow { 76.0 } else { 110.0 }))
        .h(px(if narrow { 36.0 } else { 49.0 }))
        .child(tool_glyph(palette, glyph, if narrow { 20.0 } else { 29.0 }))
        .child(
            view()
                .child(label(
                    title,
                    if narrow { 9.0 } else { 11.0 },
                    750,
                    palette.ink,
                ))
                .child(label(kind, 8.0, 500, palette.faint)),
        )
}

fn workspace_card(shell: Shell, palette: Palette, i18n: &I18n, tool: ToolDescriptor) -> View {
    let description = i18n.t(&format!("tool-{}-description", tool.slug));
    let action = i18n.t(&format!("tool-{}-action", tool.slug));
    card(palette, 16.0)
        .min_h(px(296.0))
        .flex_1()
        .p(px(23.0))
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .child(tool_glyph(palette, tool.glyph, 48.0))
                .child(if tool.experimental {
                    label(i18n.t("experimental"), 9.0, 850, palette.warning).into_element()
                } else {
                    view()
                        .w(px(8.0))
                        .h(px(8.0))
                        .rounded_full()
                        .bg(rgb(0x55b579))
                        .into_element()
                }),
        )
        .child(
            label(tool.label, 21.0, 750, palette.ink)
                .mt(px(18.0))
                .mb(px(7.0)),
        )
        .child(label(description, 11.0, 500, palette.muted))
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
                .px(px(12.0))
                .justify_between()
                .bg(rgb(palette.control))
                .border_1()
                .border_color(rgb(palette.border))
                .hover(|s| s.bg(rgb(palette.control_hover)))
                .child(label(action, 11.0, 650, palette.ink))
                .child(label("→", 14.0, 750, palette.ink)),
        )
}

fn tool_glyph(palette: Palette, glyph: &'static str, size: f32) -> View {
    view()
        .w(px(size))
        .h(px(size))
        .flex_shrink_0()
        .justify_center()
        .items_center()
        .rounded(px(if size > 24.0 { 16.0 } else { 7.0 }))
        .bg(rgb(palette.accent_soft))
        .child(
            label(
                glyph,
                if size > 30.0 { 13.0 } else { 10.0 },
                800,
                palette.accent_text,
            )
            .font_family("monospace")
            .number_of_lines(1),
        )
}

fn chip(palette: Palette, tag: &'static str) -> View {
    view()
        .bg(rgb(palette.control))
        .rounded(px(8.0))
        .border_1()
        .border_color(rgb(palette.border))
        .px(px(8.0))
        .py(px(5.0))
        .child(label(tag.to_ascii_uppercase(), 10.0, 700, palette.faint))
}

pub(crate) fn libraries(palette: Palette, i18n: &I18n) -> impl IntoElement {
    scroll().flex_1().items_center().child(
        card(palette, 24.0)
            .w_full()
            .max_w(px(1040.0))
            .mt(px(12.0))
            .p(px(22.0))
            .gap(px(10.0))
            .child(label(
                i18n.t("home-libraries-title"),
                26.0,
                800,
                palette.ink,
            ))
            .child(label(
                i18n.t("home-libraries-intro"),
                13.0,
                500,
                palette.muted,
            ))
            .children(LIBRARIES.map(|library| library_row(palette, library))),
    )
}

fn library_panel(shell: Shell, palette: Palette, i18n: &I18n) -> View {
    card(palette, 16.0)
        .flex_1()
        .p(px(24.0))
        .gap(px(12.0))
        .child(label(
            i18n.t("home-for-developers"),
            11.0,
            750,
            palette.accent_text,
        ))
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
    card(palette, 16.0)
        .flex_1()
        .p(px(24.0))
        .gap(px(14.0))
        .child(label(
            i18n.t("home-getting-started"),
            11.0,
            750,
            palette.accent_text,
        ))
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
