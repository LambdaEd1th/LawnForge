//! Connected controls for related operations. The rounded ends identify a
//! group, a selection stands on its own, and a press tightens the corners.
use nsh_core::{Checked, prelude::*};

use super::{Palette, button, checked, icon, icons, label, mix};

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

/// One NSH switch for settings rows and denser inspector / playback controls.
/// The label is part of the target. The mark travels with the thumb, so the
/// two states are distinguishable without relying on the accent color.
#[derive(Clone, Copy)]
pub(crate) enum SwitchSize {
    Regular,
    Compact,
}

pub(crate) fn switch_row(
    p: Palette,
    title: impl Into<SharedString>,
    size: SwitchSize,
    on: impl Fn() -> bool + Copy + 'static,
) -> nsh_base::SwitchElement {
    let title = title.into();
    let (width, height, thumb, row, font) = match size {
        SwitchSize::Regular => (52, 32, 24, 44.0, 14.0),
        SwitchSize::Compact => (40, 24, 18, 36.0, 13.0),
    };
    let inset = (height - thumb) / 2 - 2;
    let travel = width - height;
    nsh_base::switch()
        .accessibility_label(title.clone())
        .checked(on)
        .flex_row_reverse()
        .items_center()
        .justify_between()
        .cursor(Cursor::Pointer)
        .min_h(px(row))
        .px(px(8.0))
        .gap(px(8.0))
        .rounded(px(12.0))
        .hover(move |s| s.bg(rgb(p.control_hover)))
        .focus_visible(move |s| s.outline(px(2.0)).outline_color(rgb(p.accent_text)))
        .disabled_style(|s| s.opacity(0.38).cursor(Cursor::Default))
        .track_class(format!(
            "bg-[#{:06x}] border-[#{:06x}] checked:bg-[#{:06x}] checked:border-[#{:06x}]",
            p.control_hover, p.faint, p.accent, p.accent,
        ))
        .track_style(move |s| {
            s.w(px(width as f32))
                .h(px(height as f32))
                .flex_shrink_0()
                .rounded_full()
                .border(px(2.0))
                .p(px(inset as f32))
                .transition_colors()
                .duration(150.0)
                .style_when(reduce_motion, |s| s.transition_none())
        })
        .thumb_class(format!(
            "bg-[#{:06x}] checked:bg-[#{:06x}] checked:translate-x-[{travel}px]",
            p.muted,
            Palette::ON_ACCENT
        ))
        .thumb_style(move |s| {
            s.size(px(thumb as f32))
                .items_center()
                .justify_center()
                .rounded_full()
                .transition_all()
                .duration(170.0)
                .ease_bezier(0.34, 1.1, 0.3, 1.0)
                .style_when(reduce_motion, |s| s.transition_none())
        })
        .thumb(dynamic(move || {
            let (glyph, ink) = if on() {
                (icons::CHECK, p.accent)
            } else {
                (icons::CLOSE, p.control_hover)
            };
            super::icon_with_stroke(glyph, ink, thumb as f32 - 6.0, 2.4)
        }))
        .child(label(title, font, 560, p.ink).flex_1().truncate())
}

fn check_control(p: Palette, state: impl Fn() -> Checked + 'static) -> nsh_base::CheckboxElement {
    let state = computed(state);
    nsh_base::checkbox()
        .checked(move || state.get() == Checked::True)
        .indeterminate(move || state.get() == Checked::Mixed)
        .flex_shrink_0()
        .flex_row()
        .items_center()
        .cursor(Cursor::Pointer)
        .rounded(px(5.0))
        .disabled_style(|s| s.opacity(0.4).cursor(Cursor::Default))
        .focus_visible(move |s| {
            s.outline(px(2.0))
                .outline_offset(px(2.0))
                .outline_color(rgb(p.accent_text))
        })
        .indicator(dynamic(move || {
            let glyph = match state.get() {
                Checked::False => None,
                Checked::True => Some(icons::CHECK),
                Checked::Mixed => Some("M5 12h14"),
            };
            view()
                .size(px(18.0))
                .rounded(px(5.0))
                .items_center()
                .justify_center()
                .border(px(1.5))
                .border_color(rgb(if glyph.is_some() { p.accent } else { p.faint }))
                .bg(if glyph.is_some() {
                    rgb(p.accent)
                } else {
                    rgba(0)
                })
                .child(glyph.map(|mark| icon(mark, Palette::ON_ACCENT, 14.0)))
        }))
}

/// The mark stays compact in a list. Reserve the surrounding 32px for
/// selection, leaving the adjacent row button responsible for opening.
pub(crate) fn selection_box(
    p: Palette,
    state: impl Fn() -> Checked + 'static,
) -> nsh_base::CheckboxElement {
    check_control(p, state)
        .size(px(18.0))
        .justify_center()
        .hit_slop(Edges::all(px(7.0)))
}

pub(crate) fn check_row(
    p: Palette,
    title: impl Into<SharedString>,
    on: impl Fn() -> bool + 'static,
) -> nsh_base::CheckboxElement {
    let title = title.into();
    check_control(p, move || checked(on()))
        .accessibility_label(title.clone())
        .gap(px(8.0))
        .min_h(px(36.0))
        .px(px(6.0))
        .rounded(px(12.0))
        .hover(move |s| s.bg(rgb(p.control_hover)))
        .child(label(title, 13.0, 560, p.ink).truncate())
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
