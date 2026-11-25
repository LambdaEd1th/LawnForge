use nsh_core::prelude::*;

pub(crate) fn dialog_layer(caption: &'static str, cancel: impl Fn() + 'static) -> Modal {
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
