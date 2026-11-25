use nsh_core::prelude::*;

use super::{Palette, button, icon, label};

pub(crate) fn action(
    palette: Palette,
    title: impl Into<SharedString>,
    run: impl Fn() + 'static,
) -> View {
    let title = title.into();
    button(title.clone(), run)
        .h(px(30.0))
        .px(px(9.0))
        .rounded(px(7.0))
        .flex_shrink_0()
        .border_1()
        .border_color(rgb(palette.border))
        .bg(rgb(palette.control))
        .focusable(true)
        .hover(move |style| style.bg(rgb(palette.control_hover)))
        .disabled_style(|style| style.opacity(0.45))
        .child(label(title, 11.0, 650, palette.ink).number_of_lines(1))
}

pub(crate) fn primary(palette: Palette, title: &'static str, run: impl Fn() + 'static) -> View {
    button(title, run)
        .h(px(34.0))
        .px(px(14.0))
        .rounded(px(8.0))
        .flex_shrink_0()
        .bg(rgb(palette.accent))
        .focusable(true)
        .disabled_style(|style| style.opacity(0.45))
        .child(label(title, 12.0, 700, 0x082620).number_of_lines(1))
}

pub(crate) fn icon_action(
    palette: Palette,
    title: &'static str,
    glyph: &'static str,
    run: impl Fn() + 'static,
) -> View {
    button(title, run)
        .w(px(30.0))
        .h(px(30.0))
        .rounded(px(5.0))
        .flex_shrink_0()
        .focusable(true)
        .hover(move |style| style.bg(rgb(palette.control_hover)))
        .disabled_style(|style| style.opacity(0.4))
        .child(icon(glyph, palette.muted, 15.0))
}
