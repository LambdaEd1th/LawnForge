//! Surfaces shared by the tools. Each editor owns its layout, including
//! which controls remain visible when the window gets narrow.
use nsh_core::prelude::*;

use super::{Palette, button, checked, expressive::Edge, icon, icons, label, mix};
use lawnforge_handoff::ToolKind;

pub(crate) const FILTER: &str = "M3 5h18m-15 7h12m-9 7h6";
pub(crate) const STATS: &str = "M4 4v16h16M8 16v-5m5 5V5m5 11V9";
pub(crate) const PREVIEW: &str = "M2 12Q12-3 22 12 12 27 2 12ZM15 12a3 3 0 1 1-6 0 3 3 0 1 1 6 0";
pub(crate) const GRID: &str = "M3 3h7v7H3zM14 3h7v7h-7zM3 14h7v7H3zM14 14h7v7h-7z";
pub(crate) const LIST: &str = "M8 5h13M8 12h13M8 19h13M3 5h.6M3 12h.6M3 19h.6";
pub(crate) const UNDO: &str = "M9 5 3 11l6 6M3 11h11c4 0 6 2 6 6v2";
pub(crate) const NEXT: &str = "m9 6 6 6-6 6";
pub(crate) const PREV: &str = "m15 6-6 6 6 6";

pub(crate) fn surface(p: Palette) -> View {
    view()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .rounded(px(22.0))
        .bg(rgb(p.tool_surface()))
}

pub(crate) fn panel(p: Palette) -> View {
    surface(p).p(|| {
        px(if window().width.0 <= 520.0 {
            13.0
        } else {
            18.0
        })
    })
}

pub(crate) fn heading(p: Palette, glyph: &str, title: impl Into<SharedString>) -> View {
    view()
        .flex_row()
        .min_w(px(0.0))
        .items_center()
        .flex_shrink_0()
        .gap(px(9.0))
        .child(icon(glyph, p.accent_text, 19.0))
        .child(
            label(title, 16.0, 640, p.ink)
                .role(AccessibilityRole::Header)
                .truncate(),
        )
}

pub(crate) fn badge(p: Palette, name: impl Into<SharedString>) -> View {
    view()
        .min_w(px(0.0))
        .px(px(10.0))
        .h(px(26.0))
        .justify_center()
        .rounded(px(9.0))
        .bg(rgb(p.accent_soft))
        .child(label(name, 12.0, 610, p.on_soft).truncate())
}

pub(crate) fn identity(
    p: Palette,
    kind: ToolKind,
    id: &'static str,
    name: String,
    description: impl Into<SharedString>,
) -> View {
    let tool = crate::tool_registry::ToolDescriptor::for_kind(kind);
    let (color, fill) = crate::home::family_colors(tool.family, p);
    view()
        .min_w(px(0.0))
        .flex_row()
        .items_center()
        .gap(px(12.0))
        .child(
            view()
                .size(px(46.0))
                .rounded(px(16.0))
                .bg(rgb(fill))
                .items_center()
                .justify_center()
                .flex_shrink_0()
                .child(icon(icons::tool(kind), color, 23.0)),
        )
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .gap(px(1.0))
                .child(
                    label(name.clone(), 20.0, 660, p.ink)
                        .text_size(|| px(if window().width.0 < 520.0 { 17.0 } else { 20.0 }))
                        .line_height(px(26.0))
                        .test_id(id)
                        .role(AccessibilityRole::Header)
                        .tooltip(crate::ui::tooltip(name))
                        .truncate(),
                )
                .child(label(description, 12.0, 480, p.muted).truncate()),
        )
}

pub(crate) fn bar(p: Palette) -> View {
    surface(p)
        .flex_shrink_0()
        .px(|| {
            px(if window().width.0 <= 520.0 {
                12.0
            } else {
                16.0
            })
        })
        .py(px(12.0))
        .gap(px(12.0))
        .style_when(
            || window().width.0 > 720.0,
            |s| s.flex_row().items_center().justify_between(),
        )
}

const ACTION_INSET: f32 = 15.0;
const ACTION_GAP: f32 = 7.0;
const ACTION_ICON: f32 = 17.0;

/// Reserve space for a changing caption before the user selects a file.
pub(crate) fn action_width(title: &str) -> f32 {
    let text = measure_text("620 13px system-ui, sans-serif", title);
    text.0.ceil() + ACTION_ICON + ACTION_GAP + 2.0 * ACTION_INSET
}

/// Label and icon are kept together so translations with long words can
/// truncate inside a narrow row without shrinking the pointer target.
pub(crate) fn action<'a>(
    p: Palette,
    title: impl Into<SharedString>,
    glyph: impl Into<Option<&'a str>>,
    primary: bool,
    run: impl Fn() + 'static,
) -> View {
    let title = title.into();
    action_with_hint(p, title.clone(), title, glyph, primary, run)
}

/// Use one tooltip even when a short button caption needs more context.
pub(crate) fn action_with_hint<'a>(
    p: Palette,
    title: impl Into<SharedString>,
    hint: impl Into<SharedString>,
    glyph: impl Into<Option<&'a str>>,
    primary: bool,
    run: impl Fn() + 'static,
) -> View {
    let title = title.into();
    let control = button(title.clone(), run).tooltip(crate::ui::tooltip(hint.into()));
    action_style(p, control, title, glyph, primary)
}

pub(crate) fn action_style<'a>(
    p: Palette,
    control: View,
    title: SharedString,
    glyph: impl Into<Option<&'a str>>,
    primary: bool,
) -> View {
    let (bg, fg) = if primary {
        (p.accent, Palette::ON_ACCENT)
    } else {
        (p.control, p.ink)
    };
    let control = control
        .focusable(true)
        .h(px(40.0))
        .min_w(px(0.0))
        .px(px(ACTION_INSET))
        .gap(px(ACTION_GAP))
        .bg(rgb(bg))
        .hover(move |s| s.bg(rgb(mix(bg, fg, 9))))
        .disabled_style(|s| s.opacity(0.4).cursor(Cursor::Default))
        .child(glyph.into().map(|mark| icon(mark, fg, ACTION_ICON)))
        .child(
            label(title, 13.0, 620, fg)
                .flex_shrink_1()
                .text_center()
                .number_of_lines(if is_desktop() { 1 } else { 2 }),
        );
    Edge::Single.shape(control, 40.0)
}

pub(crate) fn icon_action(
    p: Palette,
    title: impl Into<SharedString>,
    glyph: &str,
    run: impl Fn() + 'static,
) -> View {
    let title = title.into();
    let control = button(title.clone(), run).tooltip(crate::ui::tooltip(title));
    icon_action_style(p, control, glyph)
}

pub(crate) fn icon_action_style(p: Palette, control: View, glyph: &str) -> View {
    control
        .focusable(true)
        .size(px(36.0))
        .rounded_full()
        .flex_shrink_0()
        .bg(rgb(p.control))
        .hover(move |s| s.bg(rgb(p.control_hover)))
        .disabled_style(|s| s.opacity(0.4).cursor(Cursor::Default))
        .child(icon(glyph, p.ink, 17.0))
}

pub(crate) fn rail(p: Palette) -> View {
    view()
        .min_w(px(0.0))
        .flex_row()
        .flex_shrink_0()
        .items_center()
        .p(px(3.0))
        .gap(px(2.0))
        .rounded_full()
        .bg(rgb(p.control))
}

/// Both labeled segments and icon-only workspace selectors use the same
/// selected shape, pressed shape and keyboard semantics.
pub(super) fn segment_control(
    p: Palette,
    title: SharedString,
    height: f32,
    primary: bool,
    active: impl Fn() -> bool + Copy + 'static,
    run: impl Fn() + 'static,
) -> View {
    let height = super::target_size(height);
    let (selected_fill, state_ink) = if primary {
        (p.accent, Palette::ON_ACCENT)
    } else {
        (p.tool_surface(), p.ink)
    };
    let control = button(title.clone(), run)
        .focusable(true)
        .tooltip(crate::ui::tooltip(title))
        .accessibility_state(move || AccessibilityState {
            pressed: Some(checked(active())),
            ..Default::default()
        })
        .min_w(px(0.0))
        .h(px(height))
        .bg(move || rgb(if active() { selected_fill } else { p.control }))
        .hover(move |s| {
            s.bg(move || {
                rgb(if active() {
                    mix(selected_fill, state_ink, 8)
                } else {
                    p.control_hover
                })
            })
        })
        .disabled_style(|s| s.opacity(0.4).cursor(Cursor::Default));
    Edge::Middle
        .shape(control, height)
        .style_when(active, move |s| {
            s.rounded_l(px(height / 2.0)).rounded_r(px(height / 2.0))
        })
}

pub(crate) fn segment(
    p: Palette,
    title: impl Into<SharedString>,
    active: impl Fn() -> bool + Copy + 'static,
    run: impl Fn() + 'static,
) -> View {
    let title = title.into();
    segment_control(p, title.clone(), 34.0, true, active, run)
        .px(px(12.0))
        .child(
            label(title, 13.0, 600, p.muted)
                .truncate()
                .text_color(move || {
                    rgb(if active() {
                        Palette::ON_ACCENT
                    } else {
                        p.muted
                    })
                }),
        )
}

/// A secondary choice inside a pane or a guide. Keep primary fills for
/// workspace navigation and the action that changes the document.
pub(crate) fn secondary_segment(
    p: Palette,
    title: impl Into<SharedString>,
    active: impl Fn() -> bool + Copy + 'static,
    run: impl Fn() + 'static,
) -> View {
    let title = title.into();
    segment_control(p, title.clone(), 34.0, false, active, run)
        .gap(px(5.0))
        .child(when(active, move || {
            icon(icons::CHECK, p.accent_text, 15.0)
        }))
        .child(
            label(title, 13.0, 600, p.muted)
                .truncate()
                .text_color(move || rgb(if active() { p.accent_text } else { p.muted })),
        )
}

pub(crate) fn fact(
    p: Palette,
    key: impl Into<SharedString>,
    value: impl Into<SharedString>,
) -> View {
    let value = value.into();
    view()
        .flex_row()
        .min_w(px(0.0))
        .items_center()
        .gap(px(12.0))
        .py(px(6.0))
        .child(label(key, 12.0, 480, p.muted).flex_shrink_0())
        .child(
            label(value.clone(), 13.0, 570, p.ink)
                .flex_1()
                .text_right()
                .truncate()
                .tooltip(crate::ui::tooltip(value)),
        )
}

/// The track always shows the same scale, including an empty input and
/// conversions that expand the data instead of reducing its size.
pub(crate) fn meter(p: Palette, value: u64, total: u64, fill: u32) -> View {
    let portion = if total == 0 {
        0.0
    } else {
        (value.min(total) as f64 / total as f64) as f32
    };
    view()
        .h(px(10.0))
        .w_full()
        .flex_shrink_0()
        .rounded_full()
        .bg(rgb(p.control))
        .child(
            view()
                .w(percentage(portion))
                .h_full()
                .rounded_full()
                .bg(rgb(fill)),
        )
}

pub(crate) const WRAP: &str = "M3 6h18M3 12h14a3 3 0 0 1 0 6h-5m3-3-3 3 3 3M3 18h4";
pub(crate) const LINES: &str =
    "M10 6h11M10 12h11M10 18h11M4 5l1-1v4m-1 5a1 1 0 1 1 2 0l-2 2h2M4 18h2l-1 1a1 1 0 0 1-1 2";

pub(crate) fn toggle(
    p: Palette,
    title: impl Into<SharedString>,
    glyph: &'static str,
    active: impl Fn() -> bool + Copy + 'static,
    run: impl Fn() + 'static,
) -> View {
    let title = title.into();
    button(title.clone(), run)
        .focusable(true)
        .tooltip(crate::ui::tooltip(title))
        .accessibility_state(move || AccessibilityState {
            pressed: Some(checked(active())),
            ..Default::default()
        })
        .size(px(36.0))
        .rounded(px(13.0))
        .active(|s| s.rounded(px(7.0)))
        .transition_all()
        .duration(165.0)
        .style_when(reduce_motion, |s| s.transition_none())
        .flex_shrink_0()
        .bg(move || rgb(if active() { p.accent_soft } else { p.control }))
        .hover(move |s| {
            s.bg(move || {
                rgb(if active() {
                    mix(p.accent_soft, p.accent, 15)
                } else {
                    p.control_hover
                })
            })
        })
        .child(dynamic(move || {
            icon(glyph, if active() { p.on_soft } else { p.muted }, 18.0)
        }))
}

/// A count is also a destination. The same control works with virtualized
/// rows and search results, so the totals never depend on mounted rows.
pub(crate) fn category(
    p: Palette,
    name: impl Into<SharedString>,
    glyph: &'static str,
    count: String,
    selected: impl Fn() -> bool + Copy + 'static,
    choose: impl Fn() + 'static,
) -> View {
    let name = name.into();
    button(name.clone(), choose)
        .focusable(true)
        .min_w(px(0.0))
        .h(|| {
            px(if window().width.0 <= 560.0 {
                super::target_size(44.0)
            } else {
                56.0
            })
        })
        .gap(|| px(if window().width.0 <= 560.0 { 6.0 } else { 10.0 }))
        .px(|| {
            px(if window().width.0 <= 560.0 {
                10.0
            } else {
                14.0
            })
        })
        .rounded(px(17.0))
        .accessibility_state(move || AccessibilityState {
            selected: selected(),
            pressed: Some(checked(selected())),
            ..Default::default()
        })
        .tooltip(crate::ui::tooltip(format!("{name}  {count}")))
        .bg(move || {
            rgb(if selected() {
                p.accent
            } else {
                p.tool_surface()
            })
        })
        .hover(move |s| {
            s.bg(move || {
                rgb(if selected() {
                    mix(p.accent, Palette::ON_ACCENT, 6)
                } else {
                    p.control_hover
                })
            })
        })
        .transition_colors()
        .duration(140.0)
        .style_when(reduce_motion, |s| s.transition_none())
        .child(dynamic(move || {
            icon(
                glyph,
                if selected() {
                    Palette::ON_ACCENT
                } else {
                    p.accent_text
                },
                18.0,
            )
        }))
        .child(
            label(name, 14.0, 610, p.ink)
                .flex_1()
                .truncate()
                .text_size(|| {
                    px(if window().width.0 <= 560.0 {
                        12.0
                    } else {
                        14.0
                    })
                })
                .text_color(move || {
                    rgb(if selected() {
                        Palette::ON_ACCENT
                    } else {
                        p.ink
                    })
                }),
        )
        .child(
            label(count, 16.0, 640, p.ink)
                .tabular_nums()
                .truncate()
                .text_size(|| {
                    px(if window().width.0 <= 560.0 {
                        13.0
                    } else {
                        16.0
                    })
                })
                .text_color(move || {
                    rgb(if selected() {
                        Palette::ON_ACCENT
                    } else {
                        p.muted
                    })
                }),
        )
}
