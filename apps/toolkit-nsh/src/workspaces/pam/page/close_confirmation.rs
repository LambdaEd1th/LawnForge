use nsh_core::{keymap::Keystroke, prelude::*};

use super::{Locale, Palette, PamWorkspace, button, card, label, tr};
use crate::workspaces::pam::workspace::CloseTarget;
use crate::{shell::topbar_bottom, ui::dialog::toolbar_shade};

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
        // In compact mode the drawer is itself a modal. Consume Escape on
        // this inner confirmation before the host can also dismiss the drawer.
        crate::web_modal_focus::scoped_dismiss("[data-testid='pam-close-dialog']", cancel);
    }
    let actions = [element_ref(), element_ref()];
    let focused = signal(0usize);
    let scrim = rgba(0x00000088);
    let (card_width, line_height, message_height) = if locale == Locale::ZhCn {
        // The short localized message fits the original shrink-to-fit card.
        (284.0, 17.0, 17.0)
    } else {
        (400.0, 16.0, 32.0)
    };
    nsh_core::element::modal()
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
                .child(
                    view()
                        .test_id("pam-close-scrim")
                        .absolute()
                        .inset_0()
                        .top(move || px(topbar_bottom(window().width.0)))
                        .pointer_events(PointerEvents::None)
                        .bg(scrim),
                )
                .child(
                    // The Dioxus toolbar sits above the scrim; on its light
                    // translucent surface some shade still shows through.
                    toolbar_shade(scrim, rgb(0).alpha(if palette.dark { 0.0 } else { 0.12 }))
                        .test_id("pam-close-toolbar-shade"),
                )
                .child(
                    card(palette, 16.0)
                        .test_id("pam-close-dialog")
                        .bg(rgb(if palette.dark { 0x1f2023 } else { 0xffffff }))
                        .w(px(card_width))
                        .max_w(percentage(1.0))
                        .p(px(24.0))
                        .gap(px(20.0))
                        .shadow([BoxShadow {
                            offset_y: px(16.0),
                            blur: px(48.0),
                            color: if palette.dark {
                                rgb(0).alpha(0.42)
                            } else {
                                rgb(0x111827).alpha(0.18)
                            }
                            .into(),
                            ..Default::default()
                        }])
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
                            label(message, 13.0, 400, palette.ink)
                                .line_height(px(line_height))
                                .min_h(px(message_height))
                                .test_id("pam-close-description"),
                        )
                        .child(
                            view()
                                .flex_row()
                                .flex_wrap()
                                .gap(px(8.0))
                                .child(
                                    action(palette, tr(locale, "cancel"), cancel)
                                        .test_id("pam-close-cancel")
                                        .element_ref(&actions[0])
                                        .on_focus(move || focused.set(0)),
                                )
                                .child(
                                    action(palette, tr(locale, "discard"), move || {
                                        state.confirm_close(target);
                                    })
                                    .test_id("pam-close-discard")
                                    .element_ref(&actions[1])
                                    .on_focus(move || focused.set(1)),
                                ),
                        ),
                ),
        )
}

fn action(palette: Palette, title: String, press: impl Fn() + 'static) -> View {
    let shadow_ink = rgb(if palette.dark { 0 } else { 0x141a26 });
    button(title.clone(), press)
        .focusable(true)
        .flex_shrink_0()
        .h(px(36.0))
        .px(px(12.0))
        .rounded(px(14.0))
        .border_1()
        .border_color(if palette.dark {
            rgb(0x646669).alpha(0.314)
        } else {
            rgb(palette.border).alpha(0.922)
        })
        .bg(rgb(palette.control))
        .backdrop_blur(px(12.0))
        .backdrop_saturate(1.8)
        .shadow([
            BoxShadow {
                spread: px(1.0),
                color: if palette.dark {
                    rgb(0xffffff).alpha(0.08)
                } else {
                    shadow_ink.alpha(0.06)
                }
                .into(),
                ..Default::default()
            },
            BoxShadow {
                offset_y: px(1.0),
                blur: px(2.0),
                color: shadow_ink
                    .alpha(if palette.dark { 0.30 } else { 0.06 })
                    .into(),
                ..Default::default()
            },
        ])
        .transition()
        .duration(220.0)
        .group()
        .hover(move |style| {
            style
                .bg(rgb(palette.control_hover))
                .border_color(if palette.dark {
                    rgb(0x51cfc2).alpha(0.437)
                } else {
                    rgb(0x9cd8d3).alpha(0.936)
                })
                .translate_y(px(-1.0))
        })
        .active(|style| style.scale(0.965))
        .focus_visible(move |style| {
            style
                .outline(px(2.0))
                .outline_offset(px(2.0))
                .outline_color(rgb(palette.accent))
        })
        .child(
            label(title, 12.0, 750, palette.ink)
                .line_height(px(12.0))
                .number_of_lines(1)
                .group_hover(move |style| style.text_color(rgb(palette.accent_text))),
        )
}
