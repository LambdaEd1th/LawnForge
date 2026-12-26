use nsh_core::prelude::*;

pub(crate) fn dialog_layer(caption: &'static str, cancel: impl Fn() + 'static) -> Dialog {
    nsh_core::element::modal()
        .animation(ModalAnimation::None)
        .close_on_escape(true)
        .on_cancel(cancel)
        .bg(rgba(0x00000066))
        .items_center()
        .justify_center()
        .px(px(12.0))
        .label(caption)
}

/// Continue a modal scrim into the margins around the rounded shell bar.
/// The modal still owns input across the entire window; this is paint only.
/// Its caller paints the rest of the scrim below `shell::topbar_bottom`.
pub(crate) fn toolbar_shade(scrim: Rgba, toolbar_tint: Rgba) -> View {
    view()
        .absolute()
        .top_0()
        .left_0()
        .right_0()
        .h(move || px(crate::shell::topbar_bottom(window().width.0)))
        .overflow_hidden()
        .pointer_events(PointerEvents::None)
        .child(
            view()
                .absolute()
                .top(px(12.0))
                .left(px(12.0))
                .right(px(12.0))
                .bottom_0()
                .rounded(move || px(crate::shell::topbar_radius(window().width.0 <= 720.0)))
                .bg(toolbar_tint)
                .shadow([BoxShadow {
                    spread: px(80.0),
                    color: scrim.into(),
                    ..Default::default()
                }]),
        )
}
