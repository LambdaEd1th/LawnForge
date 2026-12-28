use nsh_core::{keymap::Keystroke, prelude::*};

use super::{Locale, Palette, PamWorkspace, label, tr};
use crate::ui::dialog::{self, Action};
use crate::workspaces::pam::workspace::CloseTarget;

pub(super) fn dialog(
    state: PamWorkspace,
    target: CloseTarget,
    palette: Palette,
    locale: Locale,
) -> Dialog {
    let message = tr(locale, "discard_question");
    let cancel = move || state.cancel_close(target);
    #[cfg(target_arch = "wasm32")]
    if target == CloseTarget::All {
        crate::web_modal_focus::scoped_dismiss("[data-testid='pam-close-dialog']", cancel);
    }
    let actions = [element_ref(), element_ref()];
    let focused = signal(0usize);
    crate::ui::dialog::workspace_modal()
        .test_id("pam-close-confirmation")
        .animation(ModalAnimation::None)
        .pointer_events(PointerEvents::Auto)
        .role(AccessibilityRole::AlertDialog)
        .label(message.clone())
        .close_on_escape(false)
        .close_on_backdrop_press(false)
        .on_cancel(cancel)
        .child(
            view()
                .test_id("pam-close-layer")
                .absolute()
                .inset_0()
                .items_center()
                .justify_center()
                .px(px(16.0))
                .child(dialog::workspace_scrim().test_id("pam-close-scrim"))
                .child(dialog::toolbar_shade().test_id("pam-close-toolbar-shade"))
                .child(
                    dialog::panel(palette)
                        .test_id("pam-close-dialog")
                        .w(px(360.0))
                        .max_w(percentage(1.0))
                        .p(px(24.0))
                        .gap(px(20.0))
                        .capture_keys(KeyCapture::keys(
                            ["tab", "shift+tab", "escape"]
                                .into_iter()
                                .filter_map(|key| Keystroke::parse_with(key, false).ok()),
                        ))
                        .on_key_down(move |event: &KeyEvent| match event.key.as_str() {
                            "Escape" => cancel(),
                            "Tab" => actions[1 - focused.get_untracked()].focus(),
                            _ => {}
                        })
                        .child(
                            label(message, 14.0, 450, palette.ink)
                                .line_height(px(20.0))
                                .test_id("pam-close-description"),
                        )
                        .child(
                            view()
                                .flex_row()
                                .flex_wrap()
                                .justify_end()
                                .gap(px(8.0))
                                .child(
                                    dialog::action(
                                        palette,
                                        tr(locale, "cancel"),
                                        Action::Cancel,
                                        cancel,
                                    )
                                    .test_id("pam-close-cancel")
                                    .element_ref(&actions[0])
                                    .on_focus(move || focused.set(0)),
                                )
                                .child(
                                    dialog::action(
                                        palette,
                                        tr(locale, "discard"),
                                        Action::Destructive,
                                        move || {
                                            state.confirm_close(target);
                                        },
                                    )
                                    .test_id("pam-close-discard")
                                    .element_ref(&actions[1])
                                    .on_focus(move || focused.set(1)),
                                ),
                        ),
                ),
        )
}
