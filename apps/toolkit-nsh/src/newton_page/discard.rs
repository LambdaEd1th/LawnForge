use nsh_core::{element::modal, keymap::Keystroke, prelude::*};

use super::{Palette, Tab, WARNING, Workspace, button, card, label};
use crate::{
    shell::topbar_bottom,
    ui::{dialog::toolbar_shade, icon_with_stroke},
};

const TITLE: &str = "关闭已修改的清单？";
const MESSAGE: &str = "尚未导出的修改将会丢失。";

pub(super) fn dialog(state: Workspace, tab: Tab, palette: Palette) -> Dialog {
    let cancel = move || {
        if state.discard.get_untracked() == Some(tab) {
            state.discard.set(None);
        }
    };
    let actions = [element_ref(), element_ref()];
    let focused = signal(0usize);
    let scrim = rgb(0x030a12).alpha(0.46);

    modal()
        .animation(ModalAnimation::None)
        .role(AccessibilityRole::Dialog)
        .label(TITLE)
        .accessibility_description(MESSAGE)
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
                .child(
                    view()
                        .test_id("newton-discard-scrim")
                        .absolute()
                        .inset_0()
                        .top(move || px(topbar_bottom(window().width.0)))
                        .pointer_events(PointerEvents::None)
                        .bg(scrim),
                )
                // The toolbar stays above the backdrop; only its glass fill
                // picks up a little of the darker page underneath.
                .child(toolbar_shade(scrim, rgb(0x030a12).alpha(0.08)))
                .child(
                    view()
                        .test_id("newton-discard-backdrop")
                        .absolute()
                        .inset_0()
                        .role(AccessibilityRole::Button)
                        .label("取消关闭")
                        .focusable(false)
                        .on_press(cancel),
                )
                .child(
                    card(palette, 28.0)
                        .test_id("newton-discard")
                        .w(px(360.0))
                        .max_w(percentage(1.0))
                        .p(px(22.0))
                        .shadow(legacy_shadow(palette.dark))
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
                                .bg(rgb(palette.warning).alpha(0.13))
                                .items_center()
                                .justify_center()
                                .child(icon_with_stroke(WARNING, palette.warning, 17.0, 2.0)),
                        )
                        .child(
                            label(TITLE, 20.0, 600, palette.ink)
                                .role(AccessibilityRole::Header)
                                .line_height(px(26.0))
                                .letter_spacing(px(-0.2))
                                .text_center(),
                        )
                        .child(
                            label(MESSAGE, 10.0, 400, palette.muted)
                                .line_height(px(13.0))
                                .mt(px(7.0))
                                .mb(px(18.0))
                                .text_center(),
                        )
                        .child(
                            view()
                                .flex_row()
                                .gap(px(7.0))
                                .justify_end()
                                .child(
                                    action(palette, "取消", false, cancel)
                                        .element_ref(&actions[0])
                                        .on_focus(move || focused.set(0)),
                                )
                                .child(
                                    action(palette, "放弃修改", true, move || {
                                        if state.discard.get_untracked() == Some(tab) {
                                            state.close(tab);
                                        }
                                    })
                                    .element_ref(&actions[1])
                                    .on_focus(move || focused.set(1)),
                                ),
                        ),
                ),
        )
}

fn action(palette: Palette, title: &'static str, danger: bool, press: impl Fn() + 'static) -> View {
    button(title, press)
        .focusable(true)
        .h(px(35.0))
        .px(px(13.0))
        .min_w(px(if danger { 68.0 } else { 48.0 }))
        .rounded_full()
        .border_1()
        .border_color(if danger { rgba(0) } else { rgb(palette.border) })
        .bg(rgb(if danger {
            palette.error
        } else if palette.dark {
            palette.control
        } else {
            palette.card
        }))
        .focus_visible(move |style| {
            style.outline(px(1.0)).outline_color(rgb(if palette.dark {
                0x99c8ff
            } else {
                0x005fcc
            }))
        })
        .child(
            label(
                title,
                10.0,
                750,
                if danger { 0xffffff } else { palette.ink },
            )
            .line_height(px(13.0)),
        )
}

fn legacy_shadow(dark: bool) -> [BoxShadow; 3] {
    let ink = rgb(if dark { 0 } else { 0x141a26 });
    [
        BoxShadow {
            spread: px(1.0),
            color: if dark {
                rgb(0xffffff).alpha(0.08)
            } else {
                ink.alpha(0.06)
            }
            .into(),
            ..Default::default()
        },
        BoxShadow {
            offset_y: px(4.0),
            blur: px(8.0),
            spread: px(-2.0),
            color: ink.alpha(if dark { 0.35 } else { 0.1 }).into(),
            ..Default::default()
        },
        BoxShadow {
            offset_y: px(16.0),
            blur: px(32.0),
            spread: px(-10.0),
            color: ink.alpha(if dark { 0.45 } else { 0.22 }).into(),
            ..Default::default()
        },
    ]
}
