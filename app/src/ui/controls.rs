use nsh_core::prelude::*;

use super::{Palette, button, icon};

pub(crate) fn icon_action(
    palette: Palette,
    title: impl Into<SharedString>,
    glyph: &'static str,
    run: impl Fn() + 'static,
) -> View {
    button(title, run)
        .w(px(30.0))
        .h(px(30.0))
        .rounded_full()
        .flex_shrink_0()
        .focusable(true)
        .hover(move |style| style.bg(rgb(palette.control_hover)))
        .disabled_style(|style| style.opacity(0.4))
        .child(icon(glyph, palette.muted, 17.0))
}
