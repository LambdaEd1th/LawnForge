//! Shared launch state for document workspaces. Keep file handling, busy
//! states and keyboard navigation with the workspace that owns the files.
use nsh_core::{element::StyleRefinement, prelude::*};

use super::{Palette, button, icon, icons, label, mix};
pub(crate) use crate::navigation::AppRoute;
mod art;
mod guide;

/// Use the same outer inset for every empty workspace. Once a document
/// opens, its tabs and editor regain their own responsive spacing.
pub(crate) fn frame(style: StyleRefinement) -> StyleRefinement {
    style.p(px(8.0))
}

/// Present each tool as its own file drop destination with a separate
/// action area. The composition stacks on phones and in narrow windows.
pub(crate) fn landing(p: Palette, route: AppRoute, mark: &'static str, content: View) -> View {
    landing_in(p, route, mark, || window().width.0, content)
}

/// A workspace with a docked file browser can have much less room than
/// the window. Keep the file actions mounted while the divider moves.
pub(crate) fn landing_in(
    p: Palette,
    route: AppRoute,
    mark: &'static str,
    width: impl Fn() -> f32 + Copy + 'static,
    content: View,
) -> View {
    layout(
        p,
        route,
        mark,
        svg(art::source(p, route)).w_full().h_full(),
        content,
        width,
    )
}

pub(crate) fn art_height() -> f32 {
    art_height_for(window().width.0)
}

fn art_height_for(width: f32) -> f32 {
    if window().height.0 < 610.0 {
        76.0
    } else if width >= 980.0 {
        192.0
    } else if width <= 560.0 {
        108.0
    } else {
        148.0
    }
}

// The top bar already names the tool. In a phone's landscape viewport,
// preserve space for all file actions and put the format guide below them.
fn shallow() -> bool {
    window().height.0 < 460.0
}

pub(crate) fn landing_with_art(
    p: Palette,
    route: AppRoute,
    mark: &'static str,
    art: impl IntoElement,
    content: View,
) -> View {
    layout(p, route, mark, art, content, || window().width.0)
}

fn layout(
    p: Palette,
    route: AppRoute,
    mark: &'static str,
    art: impl IntoElement,
    content: View,
    width: impl Fn() -> f32 + Copy + 'static,
) -> View {
    let tool = crate::tool_registry::TOOLS
        .into_iter()
        .find(|tool| tool.route == route)
        .expect("launch screen is registered");
    let (ink, tint) = crate::home::family_colors(tool.family, p);
    let short = || window().height.0 < 610.0;
    let wide = move || width() >= 980.0;
    let compact = move || width() <= 560.0;
    let heading = view()
        .flex_row()
        .items_center()
        .gap(px(10.0))
        .child(
            view()
                .size(px(36.0))
                .rounded(px(13.0))
                .items_center()
                .justify_center()
                .bg(rgb(tint))
                .child(icon(icons::route(route), ink, 20.0)),
        )
        .child(label(tool.label, 15.0, 630, ink))
        .style_when(move || compact() || short(), |s| s.hidden());
    let visual = view()
        .test_id("workspace-visual")
        .items_center()
        .justify_center()
        .rounded(px(26.0))
        .flex_shrink_0()
        .bg(rgb(tint))
        .gap(px(8.0))
        .style_when(wide, |s| s.w(percentage(0.44)))
        .py(move || px(if wide() { 22.0 } else { 12.0 }))
        .child(
            view()
                .test_id(mark)
                .h(move || px(art_height_for(width())))
                .w_full()
                .max_w(px(320.0))
                .px(px(6.0))
                .pointer_events(PointerEvents::None)
                .accessibility_elements_hidden(true)
                .style_when(move || !wide() && short(), |s| s.hidden())
                .child(art),
        )
        .child(guide::panel(p, tool));
    // Start with the file actions in reading and tab order. The guide follows
    // them below the fold on a small phone and alongside on a larger window.
    let panel = view()
        .test_id("workspace-launch")
        .max_w(move || px(if wide() { 1000.0 } else { 604.0 }))
        .w_full()
        .min_w(px(0.0))
        .rounded(px(32.0))
        .p(px(8.0))
        .bg(rgb(p.tool_surface()))
        .style_when(wide, |v| v.flex_row())
        .child(
            view()
                .min_w(px(0.0))
                .gap(px(18.0))
                .py(move || {
                    px(if short() {
                        8.0
                    } else if compact() {
                        16.0
                    } else {
                        24.0
                    })
                })
                .px(move || {
                    px(if compact() {
                        8.0
                    } else if wide() {
                        36.0
                    } else {
                        24.0
                    })
                })
                .justify_center()
                .style_when(wide, |v| v.flex_1())
                .child(heading)
                .child(
                    content
                        .min_w(px(0.0))
                        .gap(|| px(if shallow() { 7.0 } else { 11.0 }))
                        .items_start(),
                ),
        )
        .child(visual);
    centered_landing(
        view()
            .py(move || px(if short() || compact() { 8.0 } else { 20.0 }))
            .px(move || px(if compact() { 8.0 } else { 44.0 }))
            .child(panel),
    )
}

/// Center launch screens while there is room. On short windows let the
/// illustration and actions scroll together, with no clipped first row.
fn centered_landing(content: View) -> View {
    let viewport = element_ref();
    let previous = stored(None);
    view()
        .flex_1()
        .min_h(px(0.0))
        .justify_center()
        .items_center()
        .child(
            scroll()
                .element_ref(&viewport)
                .on_layout(move |bounds: &Bounds<Points>| {
                    // Some tools stay mounted while hidden. A guide scrolled
                    // into view in portrait can cover all file actions after
                    // rotation. Reset only the launch screen at this breakpoint.
                    if bounds.size.height.0 > 0.0 {
                        let compact = untracked(shallow);
                        if previous
                            .replace(Some(compact))
                            .is_some_and(|old| old != compact)
                        {
                            after_answer(move || viewport.scroll_to_offset(px(0.0), false));
                        }
                    }
                })
                .w_full()
                .max_h(percentage(1.0))
                .child(content.w_full().items_center()),
        )
}

pub(crate) fn title(p: Palette, caption: impl Into<SharedString>) -> Text {
    let size = || (window().width.0 * 0.027).clamp(21.0, 27.0);
    label(caption, 26.0, 650, p.ink)
        .w_full()
        .role(AccessibilityRole::Header)
        .style_when(|| window().height.0 < 360.0, |s| s.hidden())
        .text_size(move || px(size()))
        .line_height(move || px((size() * 1.32).round()))
}

pub(crate) fn description(p: Palette, copy: impl Into<SharedString>) -> Text {
    label(copy, 14.0, 400, p.muted)
        .style_when(shallow, |s| s.hidden())
        .line_height(px(22.0))
        .w_full()
}

pub(crate) fn note(p: Palette, copy: impl Into<SharedString>) -> Text {
    label(copy, 12.0, 400, p.muted)
        .line_height(px(18.0))
        .w_full()
        .mt(px(4.0))
}

pub(crate) fn actions() -> View {
    view()
        .w_full()
        .gap(px(8.0))
        .mt(|| px(if shallow() { 0.0 } else { 10.0 }))
}

pub(crate) fn action(
    p: Palette,
    title: impl Into<SharedString>,
    glyph: Option<&str>,
    primary: bool,
    press: impl Fn() + 'static,
) -> View {
    let title = title.into();
    let (fill, ink) = if primary {
        (p.accent, Palette::ON_ACCENT)
    } else {
        (p.control, p.ink)
    };
    button(title.clone(), press)
        .h(|| px(if shallow() { 44.0 } else { 52.0 }))
        .w_full()
        .gap(px(12.0))
        .px(px(19.0))
        .rounded(px(18.0))
        .flex_shrink_0()
        .focusable(true)
        .bg(rgb(fill))
        .hover(move |s| s.bg(rgb(mix(fill, ink, 9))))
        .focus_visible(move |s| {
            s.outline(px(2.0))
                .outline_color(rgb(p.accent_text))
                .outline_offset(px(2.0))
        })
        .transition_colors()
        .duration(160.0)
        .style_when(reduce_motion, |s| s.transition_none())
        .disabled_style(|s| s.opacity(0.42).cursor(Cursor::Default))
        .child(icon(glyph.unwrap_or(icons::PLUS), ink, 20.0))
        .child(label(title, 15.0, 620, ink).flex_1().truncate())
        .child(icon(icons::ARROW, ink, 18.0))
}
