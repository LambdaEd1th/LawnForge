//! Shared legacy confirmation chrome for discarding a tab or removing files.

use std::rc::Rc;

use nsh_core::{keymap::Keystroke, prelude::*};

use super::{CLOSE, I18n, Palette, RtonWorkspace, button, card, label};
use crate::{
    sheet_motion::LEGACY_SPRING,
    ui::{dialog::toolbar_shade, icon_with_stroke},
    workspaces::rton::workspace::FileListKey,
};

const WARNING: &str =
    "M21.73 18l-8-14a2 2 0 0 0-3.46 0l-8 14A2 2 0 0 0 4 21h16a2 2 0 0 0 1.73-3ZM12 9v4m0 4h.01";
const ENTER_MS: f32 = 220.0;
const EXIT_MS: f32 = 150.0;
const SCRIM: u32 = 0x081614;

pub(super) enum Request {
    Tab(u64),
    Files(Vec<FileListKey>),
}

impl Request {
    fn prefix(&self) -> &'static str {
        match self {
            Self::Tab(_) => "rton-unsaved",
            Self::Files(_) => "rton-files-remove",
        }
    }

    fn is_current(&self, state: RtonWorkspace) -> bool {
        match self {
            Self::Tab(id) => state
                .pending_close
                .with_untracked(|tab| tab.is_some_and(|tab| tab.id == *id)),
            Self::Files(keys) => state
                .pending_file_removal
                .with_untracked(|pending| pending.as_ref() == Some(keys)),
        }
    }

    fn resolve(&self, state: RtonWorkspace, discard: bool, i18n: I18n) {
        if !self.is_current(state) {
            return;
        }
        match (self, discard) {
            (Self::Tab(_), true) => {
                if let Some(tab) = state.pending_close.get_untracked() {
                    state.close(tab);
                }
            }
            (Self::Files(_), true) => state.confirm_remove_files(i18n),
            (Self::Tab(_), false) => state.pending_close.set(None),
            (Self::Files(_), false) => state.pending_file_removal.set(None),
        }
    }
}

pub(super) fn dialog(
    state: RtonWorkspace,
    request: Request,
    name: String,
    palette: Palette,
    i18n: I18n,
    compact: Memo<bool>,
) -> Dialog {
    let prefix = request.prefix();
    let removal = matches!(request, Request::Files(_));
    let request = Rc::new(request);
    let title = i18n.t("unsaved-changes-title");
    let message = i18n.t_args("unsaved-changes-description", &[("name", name)]);
    let close_label = i18n.t("toolbar-close-menu");
    let description = element_ref();
    let buttons = [element_ref(), element_ref(), element_ref()];
    let focused = signal(1usize);
    let closing = signal(false);
    let fade = animated_value(1.0);
    let entrance = motion().entering(
        MotionSpec::new(KeyframeTiming::new(ENTER_MS).easing(LEGACY_SPRING))
            .values(MotionChannel::Opacity, [0.0, 1.0])
            .values(MotionChannel::TranslateY, [14.0, 0.0])
            .values(MotionChannel::Scale, [0.975, 1.0]),
    );
    let close = Rc::new(move |discard: bool| {
        if closing.get_untracked()
            || !request.is_current(state)
            || (discard && removal && state.busy.get_untracked())
        {
            return;
        }
        closing.set(true);
        let request = Rc::clone(&request);
        let finish = move || {
            // The removal guard can become busy during the exit. In that
            // case keep the confirmation usable instead of leaving a
            // transparent modal in front of the workspace.
            if discard && removal && request.is_current(state) && state.busy.get_untracked() {
                fade.set(1.0);
                closing.set(false);
                after_answer(move || buttons[1].focus());
            } else {
                request.resolve(state, discard, i18n);
            }
        };
        if reduce_motion() {
            finish();
        } else {
            let finished = fade.timing(0.0, EXIT_MS, Easing::EASE);
            // The task belongs to this modal's owner, not the workspace.
            // Never apply a delayed decision to a replacement request.
            drop(spawn(async move {
                finished.await;
                finish();
            }));
        }
    });

    let for_escape = Rc::clone(&close);
    let for_backdrop = Rc::clone(&close);
    let for_close = Rc::clone(&close);
    let for_cancel = Rc::clone(&close);
    let modal = nsh_core::element::modal()
        .animation(ModalAnimation::None)
        .pointer_events(PointerEvents::Auto)
        .role(AccessibilityRole::AlertDialog)
        .label(title.clone())
        .accessibility_description(message.clone())
        .accessibility_described_by(Some(description))
        .close_on_escape(false)
        .close_on_backdrop_press(false)
        .on_cancel(move || for_escape(false))
        // Cancel is not the first control. Do not focus another action
        // while waiting for the host to finish presenting this dialog.
        .auto_focus(false)
        .on_open(move || buttons[1].focus())
        .child(
            view()
                .test_id(&format!("{prefix}-layer"))
                .absolute()
                .inset_0()
                .bind_opacity(&fade)
                .items_center()
                .style_with(move |style| {
                    if compact.get() {
                        style.justify_end()
                    } else {
                        style.justify_center().p(px(24.0))
                    }
                })
                .child(
                    view()
                        .test_id(&format!("{prefix}-backdrop"))
                        .absolute()
                        .inset_0()
                        .focusable(false)
                        .on_press(move || for_backdrop(false))
                        .child(
                            // Dioxus paints the scrim below the shell toolbar.
                            // Keep that chrome sharp without making it active
                            // while this native modal owns input.
                            view()
                                .test_id(&format!("{prefix}-scrim"))
                                .absolute()
                                .inset_0()
                                .top(move || px(crate::shell::topbar_bottom(window().width.0)))
                                .pointer_events(PointerEvents::None)
                                .bg(rgb(SCRIM).alpha(0.34))
                                .backdrop_blur(px(9.0)),
                        )
                        .child(toolbar_shade(
                            rgb(SCRIM).alpha(0.34),
                            // Some of the scrim shows through the Dioxus
                            // light toolbar's translucent surface.
                            rgb(SCRIM).alpha(if palette.dark { 0.0 } else { 0.075 }),
                        )),
                )
                .child(
                    card(palette, 28.0)
                        .test_id(&format!("{prefix}-dialog"))
                        .bind_motion(&entrance)
                        .w_full()
                        .style_with(move |style| {
                            let height = window().height.0;
                            if compact.get() {
                                style.max_h(px(height * 0.86))
                            } else {
                                style.max_w(px(520.0)).max_h(px((height * 0.82).min(760.0)))
                            }
                        })
                        .overflow_hidden()
                        .shadow(panel_shadow(palette.dark))
                        .capture_keys(KeyCapture::keys(
                            ["tab", "shift+tab", "escape"]
                                .into_iter()
                                .filter_map(|key| Keystroke::parse_with(key, false).ok()),
                        ))
                        .on_key_down({
                            let close = Rc::clone(&close);
                            move |event: &KeyEvent| match event.key.as_str() {
                                "Escape" => close(false),
                                "Tab" if !closing.get_untracked() => {
                                    let offset = if event.modifiers.shift { 2 } else { 1 };
                                    buttons[(focused.get_untracked() + offset) % buttons.len()]
                                        .focus();
                                }
                                _ => {}
                            }
                        })
                        .child(
                            view()
                                .test_id(&format!("{prefix}-header"))
                                .flex_row()
                                .items_center()
                                .flex_shrink_0()
                                .gap(px(12.0))
                                .px(px(16.0))
                                .py(px(14.0))
                                .border_b_1()
                                .border_color(rgb(palette.border))
                                .child(
                                    view()
                                        .flex_1()
                                        .min_w(px(0.0))
                                        .flex_row()
                                        .items_center()
                                        .gap(px(10.0))
                                        .child(
                                            view()
                                                .test_id(&format!("{prefix}-icon"))
                                                .size(px(34.0))
                                                .flex_shrink_0()
                                                .items_center()
                                                .justify_center()
                                                .rounded(px(11.0))
                                                .bg(rgb(palette.accent_soft))
                                                .child(icon_with_stroke(
                                                    WARNING,
                                                    palette.accent_text,
                                                    16.0,
                                                    2.0,
                                                )),
                                        )
                                        .child(
                                            label(title, 20.0, 600, palette.ink)
                                                .line_height(px(30.0))
                                                .letter_spacing(px(-0.2))
                                                .role(AccessibilityRole::Header)
                                                .accessibility_level(2)
                                                .flex_shrink(1.0),
                                        ),
                                )
                                .child(
                                    dialog_button(palette, closing, close_label, move || {
                                        for_close(false)
                                    })
                                    .test_id(&format!("{prefix}-close"))
                                    .element_ref(&buttons[0])
                                    .on_focus(move || focused.set(0))
                                    .w(px(34.0))
                                    .pl(px(16.0))
                                    .justify_start()
                                    .hover(move |style| style.bg(rgb(palette.accent_soft)))
                                    .child(icon_with_stroke(CLOSE, palette.muted, 16.0, 2.0)),
                                ),
                        )
                        .child(
                            scroll()
                                .test_id(&format!("{prefix}-content"))
                                .min_h(px(0.0))
                                .flex_shrink(1.0)
                                .child(
                                    view().p(px(14.0)).child(
                                        label(message, 13.0, 400, palette.muted)
                                            .line_height(px(19.5))
                                            .test_id(&format!("{prefix}-description"))
                                            .element_ref(&description),
                                    ),
                                ),
                        )
                        .child(
                            view()
                                .test_id(&format!("{prefix}-actions"))
                                .flex_row()
                                .flex_wrap()
                                .flex_shrink_0()
                                .justify_end()
                                .gap(px(8.0))
                                .px(px(14.0))
                                .py(px(12.0))
                                .border_t_1()
                                .border_color(rgb(palette.border))
                                .child(
                                    action(
                                        palette,
                                        closing,
                                        i18n.t("unsaved-changes-cancel"),
                                        false,
                                        move || for_cancel(false),
                                    )
                                    .test_id(&format!("{prefix}-cancel"))
                                    .element_ref(&buttons[1])
                                    .on_focus(move || focused.set(1)),
                                )
                                .child(
                                    action(
                                        palette,
                                        closing,
                                        i18n.t("unsaved-changes-discard"),
                                        true,
                                        move || close(true),
                                    )
                                    .test_id(&format!("{prefix}-discard"))
                                    .element_ref(&buttons[2])
                                    .on_focus(move || focused.set(2)),
                                ),
                        ),
                ),
        );
    if removal {
        modal.test_id("rton-files-remove-confirm")
    } else {
        modal
    }
}

fn dialog_button(
    palette: Palette,
    closing: Signal<bool>,
    title: String,
    press: impl Fn() + 'static,
) -> View {
    button(title, press)
        .focusable(true)
        .flex_shrink_0()
        .h(px(40.0))
        .rounded_full()
        .disabled(move || closing.get())
        .disabled_style(|style| style.opacity(0.46).cursor(Cursor::Default))
        .focus_visible(move |style| {
            let ring = if palette.dark {
                rgb(0x62e0d3).alpha(0.40)
            } else {
                rgb(palette.accent).alpha(0.28)
            };
            style
                .outline(px(2.0))
                .outline_offset(px(1.0))
                .outline_color(ring)
        })
}

fn action(
    palette: Palette,
    closing: Signal<bool>,
    title: String,
    discard: bool,
    press: impl Fn() + 'static,
) -> View {
    dialog_button(palette, closing, title.clone(), press)
        .px(px(16.0))
        .border_1()
        .border_color(if palette.dark {
            rgb(0x646669).alpha(0.314)
        } else {
            rgb(palette.border).alpha(0.922)
        })
        .bg(rgb(palette.control))
        .shadow(control_shadow(palette.dark))
        .group()
        .hover(move |style| style.bg(rgb(palette.control_hover)))
        .child(
            label(
                title,
                12.0,
                600,
                if discard { palette.muted } else { palette.ink },
            )
            .line_height(px(12.0))
            .group_hover(move |style| style.text_color(rgb(palette.accent_text))),
        )
}

fn control_shadow(dark: bool) -> [BoxShadow; 2] {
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
            offset_y: px(1.0),
            blur: px(2.0),
            color: ink.alpha(if dark { 0.30 } else { 0.06 }).into(),
            ..Default::default()
        },
    ]
}

fn panel_shadow(dark: bool) -> [BoxShadow; 3] {
    let ink = rgb(if dark { 0 } else { 0x141a26 });
    let ink_shadow = |y, blur, spread, alpha| BoxShadow {
        offset_y: px(y),
        blur: px(blur),
        spread: px(spread),
        color: ink.alpha(alpha).into(),
        ..Default::default()
    };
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
        ink_shadow(4.0, 8.0, -2.0, if dark { 0.35 } else { 0.10 }),
        ink_shadow(16.0, 32.0, -10.0, if dark { 0.45 } else { 0.22 }),
    ]
}
