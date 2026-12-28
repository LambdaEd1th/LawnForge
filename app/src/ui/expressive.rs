//! Connected controls for related operations. The rounded ends identify a
//! group, a selection stands on its own, and a press tightens the corners.
use nsh_core::prelude::*;

use super::{Palette, button, checked, icon, label, mix};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Edge {
    Single,
    First,
    Middle,
    Last,
}

impl Edge {
    pub(crate) fn at(index: usize, count: usize) -> Self {
        match (index == 0, index + 1 == count) {
            (true, true) => Self::Single,
            (true, false) => Self::First,
            (false, false) => Self::Middle,
            (false, true) => Self::Last,
        }
    }

    pub(crate) fn shape(self, control: View, height: f32) -> View {
        let full = height / 2.0;
        let start = matches!(self, Self::First | Self::Single);
        let end = matches!(self, Self::Last | Self::Single);
        control
            .rounded_l(px(if start { full } else { 8.0 }))
            .rounded_r(px(if end { full } else { 8.0 }))
            .active(move |s| {
                s.rounded_l(px(if start { 10.0 } else { 4.0 }))
                    .rounded_r(px(if end { 10.0 } else { 4.0 }))
            })
            .transition_all()
            .duration(165.0)
            .style_when(reduce_motion, |s| s.transition_none())
    }
}

pub(crate) fn connected() -> View {
    view().flex_row().items_center().min_w(px(0.0)).gap(px(2.0))
}

/// Make neighboring buttons share an outline without tying their actions
/// together. This also keeps their focus targets and disabled states intact.
pub(crate) fn pair(start: View, end: View, height: f32) -> View {
    connected()
        .child(Edge::First.shape(start, height))
        .child(Edge::Last.shape(end, height))
}

/// For controls that change the current view or value. A direct download
/// uses an action button and never announces itself as a selected option.
pub(crate) fn choice(
    p: Palette,
    title: impl Into<SharedString>,
    edge: Edge,
    selected: impl Fn() -> bool + Copy + 'static,
    choose: impl Fn() + 'static,
) -> View {
    let title = title.into();
    choice_with_hint(p, title.clone(), title, edge, selected, choose)
}

/// Use the full hint as the accessible name for compact labels such as “1:1”.
pub(crate) fn choice_with_hint(
    p: Palette,
    title: impl Into<SharedString>,
    hint: impl Into<SharedString>,
    edge: Edge,
    selected: impl Fn() -> bool + Copy + 'static,
    choose: impl Fn() + 'static,
) -> View {
    let hint = hint.into();
    let fill = mix(p.control, p.accent, if p.dark { 10 } else { 8 });
    let button = button(hint.clone(), choose)
        .focusable(true)
        .tooltip(crate::ui::tooltip(hint))
        .accessibility_state(move || AccessibilityState {
            pressed: Some(checked(selected())),
            ..Default::default()
        })
        .min_w(px(0.0))
        .h(px(36.0))
        .px(px(12.0))
        .bg(move || rgb(if selected() { p.accent } else { fill }))
        .hover(move |s| {
            s.bg(move || {
                rgb(if selected() {
                    mix(p.accent, Palette::ON_ACCENT, 8)
                } else {
                    mix(fill, p.on_soft, 9)
                })
            })
        })
        .disabled_style(|s| s.opacity(0.38).cursor(Cursor::Default))
        .child(
            label(title, 13.0, 620, p.on_soft)
                .text_color(move || {
                    rgb(if selected() {
                        Palette::ON_ACCENT
                    } else {
                        p.on_soft
                    })
                })
                .truncate(),
        );
    edge.shape(button, 36.0)
        .style_when(selected, |s| s.rounded_l(px(18.0)).rounded_r(px(18.0)))
}

/// A compact arrow distinguishes a choice of actions from an immediate one.
pub(crate) fn arrow(ink: u32, open: impl Fn() -> bool + 'static) -> impl IntoElement {
    icon("m6 9 6 6 6-6", ink, 15.0)
        .rotate(move || deg(if open() { 180.0 } else { 0.0 }))
        .transition_transform()
        .duration(170.0)
        .style_when(reduce_motion, |s| s.transition_none())
}

/// Switches change preferences in place, so the track is aligned separately
/// from the rows of download buttons. Keep the whole label clickable.
pub(crate) fn switch_row(p: Palette, title: impl Into<SharedString>) -> nsh_base::SwitchElement {
    let title = title.into();
    let off = mix(p.control, p.muted, 64);
    nsh_base::switch()
        .accessibility_label(title.clone())
        .flex_row_reverse()
        .items_center()
        .justify_between()
        .cursor(Cursor::Pointer)
        .min_h(px(40.0))
        .px(px(8.0))
        .gap(px(10.0))
        .rounded(px(12.0))
        .hover(move |s| s.bg(rgb(p.control_hover)))
        .disabled_style(|s| s.opacity(0.38).cursor(Cursor::Default))
        .track_class(format!("bg-[#{off:06x}] checked:bg-[#{:06x}]", p.accent))
        .track_style(|s| {
            s.w(px(44.0))
                .h(px(26.0))
                .rounded_full()
                .p(px(4.0))
                .transition_colors()
                .duration(150.0)
                .style_when(reduce_motion, |s| s.transition_none())
        })
        .thumb_class("checked:translate-x-[18px]")
        .thumb_style(|s| {
            s.size(px(18.0))
                .rounded_full()
                .bg(rgb(0xffffff))
                .transition_transform()
                .duration(170.0)
                .ease_bezier(0.34, 1.1, 0.3, 1.0)
                .style_when(reduce_motion, |s| s.transition_none())
        })
        .child(label(title, 14.0, 540, p.ink).flex_1().truncate())
}

/// Keep text and thumbnails legible over the canvas, even when the user
/// has a bright image or a dense document behind the sheet.
pub(crate) fn sheet(p: Palette) -> View {
    view()
        .min_h(px(0.0))
        .min_w(px(0.0))
        .overflow_hidden()
        .border_1()
        .border_color(rgb(p.border))
        .bg(rgb(p.tool_surface()))
        .shadow(super::workspace::document_shadow(p.dark))
}

/// Bulk selection controls stay in the same position with or without their
/// captions. Icon-only controls retain a tooltip and an accessible name.
pub(crate) fn bulk(
    p: Palette,
    title: String,
    glyph: &str,
    edge: Edge,
    compact: bool,
    height: f32,
    run: impl Fn() + 'static,
) -> View {
    let control = button(title.clone(), run)
        .focusable(true)
        .tooltip(crate::ui::tooltip(title.clone()))
        .h(px(height))
        .min_w(px(height + 6.0))
        .flex_shrink_0()
        .px(px(8.0))
        .gap(px(6.0))
        .bg(rgb(p.accent_soft))
        .hover(move |s| s.bg(rgb(mix(p.accent_soft, p.accent, 14))))
        .focus_visible(move |s| {
            s.outline(px(2.0))
                .outline_offset(px(1.0))
                .outline_color(rgb(p.accent_text))
        })
        .disabled_style(|s| s.opacity(0.38).cursor(Cursor::Default))
        .child(icon(glyph, p.on_soft, 16.0))
        .child((!compact).then(|| label(title, 12.0, 620, p.on_soft).number_of_lines(1)));
    edge.shape(control, height)
}
