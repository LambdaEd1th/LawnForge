use nsh_core::{keymap::Keystroke, prelude::*};

use super::{Palette, Tab, WARNING, Workspace, label};
use crate::ui::{
    dialog::{self, Action},
    icon_with_stroke,
};

pub(super) fn dialog(state: Workspace, tab: Tab, palette: Palette) -> Dialog {
    let title = nsh_core::t!("newton.close");
    let message = nsh_core::t!("newton.discard-warning");
    let cancel = move || {
        if state.discard.get_untracked() == Some(tab) {
            state.discard.set(None);
        }
    };
    let actions = [element_ref(), element_ref()];
    let focused = signal(0usize);

    crate::ui::dialog::workspace_modal()
        .animation(ModalAnimation::None)
        .role(AccessibilityRole::Dialog)
        .label(title.clone())
        .accessibility_description(message.clone())
        .close_on_escape(true)
        .close_on_backdrop_press(false)
        .on_cancel(cancel)
        .child(
            view()
                .absolute()
                .inset_0()
                .items_center()
                .justify_center()
                .px(px(20.0))
                .child(dialog::workspace_scrim().test_id("newton-discard-scrim"))
                .child(dialog::toolbar_shade())
                .child(
                    view()
                        .test_id("newton-discard-backdrop")
                        .absolute()
                        .inset_0()
                        .role(AccessibilityRole::Button)
                        .label(nsh_core::t!("newton.cancel-close"))
                        .focusable(false)
                        .on_press(cancel),
                )
                .child(
                    dialog::panel(palette)
                        .test_id("newton-discard")
                        .w(px(360.0))
                        .max_w(percentage(1.0))
                        .p(px(22.0))
                        .capture_keys(KeyCapture::keys(
                            ["tab", "shift+tab"]
                                .into_iter()
                                .filter_map(|key| Keystroke::parse_with(key, false).ok()),
                        ))
                        .on_key_down(move |event: &KeyEvent| {
                            if event.key.as_str() == "Tab" {
                                actions[1 - focused.get_untracked()].focus();
                            }
                        })
                        .child(
                            view()
                                .test_id("newton-discard-warning")
                                .self_center()
                                .w(px(44.0))
                                .h(px(44.0))
                                .mb(px(11.0))
                                .rounded(px(15.0))
                                .bg(rgb(crate::ui::mix(
                                    palette.tool_surface(),
                                    palette.warning,
                                    13,
                                )))
                                .items_center()
                                .justify_center()
                                .child(icon_with_stroke(WARNING, palette.warning, 17.0, 2.0)),
                        )
                        .child(
                            label(title, 20.0, 600, palette.ink)
                                .role(AccessibilityRole::Header)
                                .line_height(px(26.0))
                                .letter_spacing(px(-0.2))
                                .text_center(),
                        )
                        .child(
                            label(message, 14.0, 400, palette.muted)
                                .line_height(px(20.0))
                                .mt(px(7.0))
                                .mb(px(18.0))
                                .text_center(),
                        )
                        .child(
                            view()
                                .flex_row()
                                .gap(px(8.0))
                                .justify_end()
                                .child(
                                    dialog::action(
                                        palette,
                                        nsh_core::t!("studio-cancel"),
                                        Action::Cancel,
                                        cancel,
                                    )
                                    .element_ref(&actions[0])
                                    .on_focus(move || focused.set(0)),
                                )
                                .child(
                                    dialog::action(
                                        palette,
                                        nsh_core::t!("common.discard"),
                                        Action::Destructive,
                                        move || {
                                            if state.discard.get_untracked() == Some(tab) {
                                                state.close(tab);
                                            }
                                        },
                                    )
                                    .element_ref(&actions[1])
                                    .on_focus(move || focused.set(1)),
                                ),
                        ),
                ),
        )
}
