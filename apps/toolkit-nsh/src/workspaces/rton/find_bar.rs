//! Shared appearance of the legacy text and byte search rails.

use nsh_base::{checkbox, input};
use nsh_core::prelude::*;

use crate::ui::{Palette, button, icon_with_stroke, label};

pub(super) fn rail(palette: Palette) -> View {
    view()
        .flex_shrink_0()
        .min_w(px(0.0))
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(px(6.0))
        .px(px(10.0))
        .py(px(8.0))
        .bg(rgb(if palette.dark {
            palette.control
        } else {
            palette.card
        }))
        .border_t_1()
        .border_color(rgb(palette.border))
}

pub(super) fn focus_color(palette: Palette) -> u32 {
    if palette.dark {
        palette.accent
    } else {
        palette.accent_text
    }
}

pub(super) fn field(
    palette: Palette,
    hint: impl Fn() -> String + Copy + 'static,
    value: Signal<String>,
) -> Input {
    input()
        .label(move || SharedString::from(hint()))
        .placeholder(hint)
        .submit_behavior(SubmitBehavior::Submit)
        .value(move || value.get())
        .on_change(move |text: &str| value.set(text.to_owned()))
        .min_w(px(110.0))
        .max_w(px(260.0))
        .flex_grow(1.0)
        .flex_shrink(1.0)
        .px(px(8.0))
        .text_color(rgb(palette.ink))
        .placeholder_color(rgb(palette.faint))
        .text_size(px(13.0))
        .line_height(px(26.0))
}

pub(super) fn filled_field(
    palette: Palette,
    hint: impl Fn() -> String + Copy + 'static,
    value: Signal<String>,
    basis: f32,
) -> Input {
    field(palette, hint, value)
        .h(px(40.0))
        .basis(px(basis))
        .bg(rgb(palette.card))
        .rounded(px(12.0))
        .border_1()
        .border_color(rgb(palette.faint))
        .focus_visible(move |style| {
            style
                .outline(px(2.0))
                .outline_offset(px(1.0))
                .outline_color(rgb(focus_color(palette)))
        })
}

pub(super) fn button_border(palette: Palette) -> AdaptiveColor {
    rgba(if palette.dark { 0x94a3b83d } else { 0x334f4c33 }).into()
}

pub(super) fn button_background(palette: Palette) -> u32 {
    if palette.dark {
        palette.control
    } else {
        palette.card
    }
}

pub(super) fn action_frame(palette: Palette, title: String, run: impl Fn() + 'static) -> View {
    button(title, run)
        .focusable(true)
        .h(px(28.0))
        .flex_shrink_0()
        .px(px(10.0))
        .rounded(px(4.0))
        .border_1()
        .border_color(button_border(palette))
        .bg(rgb(button_background(palette)))
        .hover(move |style| style.bg(rgb(palette.control_hover)))
        .disabled_style(|style| style.opacity(0.48).cursor(Cursor::NotAllowed))
}

pub(super) fn action(palette: Palette, title: String, run: impl Fn() + 'static) -> View {
    action_frame(palette, title.clone(), run).child(caption(title, palette.ink))
}

pub(super) fn case_toggle(
    palette: Palette,
    title: String,
    checked: Signal<bool>,
    enabled: impl Fn() -> bool + Copy + 'static,
    test_id: &'static str,
) -> impl IntoElement {
    checkbox()
        .test_id(test_id)
        .accessibility_label(title.clone())
        .checked(move || checked.get())
        .disabled(move || !enabled())
        .on_change(move |is_checked: &bool| checked.set(*is_checked))
        .h(px(28.0))
        .flex_row()
        .items_center()
        .gap(px(5.0))
        .flex_shrink_0()
        .cursor(Cursor::Pointer)
        .disabled_style(|style| style.cursor(Cursor::Default))
        .indicator_class(move || {
            let (border, selected) = if enabled() {
                (palette.faint, palette.accent)
            } else {
                let neutral = if palette.dark { 0x67696b } else { 0xc8cacb };
                (neutral, neutral)
            };
            Some(SharedString::from(format!(
                "border-[#{border:06x}] checked:border-[#{selected:06x}] checked:bg-[#{selected:06x}] disabled:opacity-[0.45]"
            )))
        })
        .indicator_style(|style| {
            style
                .size(px(14.0))
                .rounded(px(3.0))
                .border_1()
                .items_center()
                .justify_center()
        })
        .indicator(when(
            move || checked.get(),
            move || {
                icon_with_stroke(
                    "m5 12 4 4L19 6",
                    if palette.dark { 0x151618 } else { 0xffffff },
                    11.0,
                    2.5,
                )
            },
        ))
        .child(caption(title, palette.muted))
}

pub(super) fn close(palette: Palette, title: String, run: impl Fn() + 'static) -> View {
    button(title, run)
        .ml(auto())
        .size(px(28.0))
        .flex_shrink_0()
        .focusable(true)
        .rounded(px(4.0))
        .border_1()
        .border_color(rgba(0))
        .hover(move |style| {
            style
                .bg(rgb(palette.control_hover))
                .border_color(rgb(palette.border))
        })
        .child(label("×", 18.0, 400, palette.muted).line_height(px(18.0)))
}

pub(super) fn caption(value: String, ink: u32) -> Text {
    label(value, 13.0, 400, ink)
        .line_height(px(13.0))
        .number_of_lines(1)
}
