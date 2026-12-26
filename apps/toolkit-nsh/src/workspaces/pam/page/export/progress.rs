use nsh_core::{keymap::Keystroke, prelude::*};

use super::super::{Locale, Palette, PamWorkspace, button, card, label, tr};
use crate::{sheet_motion::LEGACY_SPRING, shell::topbar_bottom, ui::dialog::toolbar_shade};

pub(in crate::workspaces::pam::page) fn progress(
    state: PamWorkspace,
    palette: Palette,
    locale: Locale,
    compact: bool,
) -> impl IntoElement {
    // Only mounting/unmounting a job should restart the entrance, sweep and
    // focus. The same modal remains while a cancellation is acknowledged.
    let title = computed(move || state.export_progress());
    dynamic(move || {
        title
            .get()
            .map(|title| dialog(state, palette, locale, compact, title))
    })
}

fn dialog(
    state: PamWorkspace,
    palette: Palette,
    locale: Locale,
    compact: bool,
    title: &'static str,
) -> Dialog {
    let scrim = rgb(0x081614).alpha(0.34);
    let exporting = tr(locale, "exporting");
    let cancel = tr(locale, "cancel");
    let cancel_button = element_ref();
    let entrance = motion().entering(
        MotionSpec::new(KeyframeTiming::new(220.0).easing(LEGACY_SPRING))
            .values(MotionChannel::Opacity, [0.0, 1.0])
            .values(MotionChannel::TranslateY, [14.0, 0.0])
            .values(MotionChannel::Scale, [0.975, 1.0]),
    );

    nsh_core::element::modal()
        .animation(ModalAnimation::None)
        .pointer_events(PointerEvents::Auto)
        .role(AccessibilityRole::Dialog)
        .label(title)
        .accessibility_description(exporting.clone())
        .accessibility_state(AccessibilityState {
            busy: true,
            ..Default::default()
        })
        .close_on_escape(false)
        .close_on_backdrop_press(false)
        .child(
            view()
                .test_id("pam-export-progress-layer")
                .absolute()
                .inset_0()
                .items_center()
                .when(compact, |v| v.justify_end())
                .when(!compact, |v| v.justify_center().p(px(24.0)))
                .child(
                    view()
                        .test_id("pam-export-progress-scrim")
                        .absolute()
                        .inset_0()
                        .top(move || px(topbar_bottom(window().width.0)))
                        .pointer_events(PointerEvents::None)
                        .bg(scrim)
                        .backdrop_blur(px(9.0)),
                )
                .child(toolbar_shade(
                    scrim,
                    rgb(0x081614).alpha(if palette.dark { 0.0 } else { 0.075 }),
                ))
                .child(
                    card(palette, 28.0)
                        .test_id("pam-export-progress")
                        .w_full()
                        .when(!compact, |v| v.max_w(px(420.0)))
                        .p(px(20.0))
                        .overflow_hidden()
                        .backdrop_blur(px(28.0))
                        .backdrop_saturate(2.0)
                        .shadow(legacy_shadow(palette.dark))
                        .bind_motion(&entrance)
                        .capture_keys(KeyCapture::keys(
                            ["tab", "shift+tab", "escape"]
                                .into_iter()
                                .filter_map(|key| Keystroke::parse_with(key, false).ok()),
                        ))
                        .on_key_down(move |event: &KeyEvent| {
                            if event.key.as_str() == "Tab" && state.can_cancel_export() {
                                cancel_button.focus();
                            }
                        })
                        .child(
                            label(title, 16.0, 800, palette.ink)
                                .line_height(px(18.0))
                                .test_id("pam-export-progress-title"),
                        )
                        .child(
                            text({
                                let cancel = cancel.clone();
                                move || {
                                    SharedString::from(if state.export_cancel_requested() {
                                        cancel.clone()
                                    } else {
                                        exporting.clone()
                                    })
                                }
                            })
                            .text_size(px(12.0))
                            .line_height(px(15.0))
                            .text_color(rgb(palette.muted))
                            .mt(px(5.0))
                            .test_id("pam-export-progress-detail"),
                        )
                        .child(track(palette, tr(locale, "exporting")))
                        .child(
                            cancel_action(state, palette, cancel)
                                .test_id("pam-export-progress-cancel")
                                .element_ref(&cancel_button),
                        ),
                ),
        )
}

fn track(palette: Palette, caption: String) -> View {
    let phase = animated_value(0.33);
    let width = animated_value(0.0);
    effect(move || {
        if reduce_motion() {
            phase.set(0.33);
            return;
        }
        // Dioxus translates from -115% to 340% of the 34%-wide fill.
        let start = -1.15 * 0.34;
        let end = 3.40 * 0.34;
        phase.set(start);
        let sweep = Animation::keyframes(
            &phase,
            [start, end].map(Keyframe::new),
            KeyframeTiming::new(1_100.0)
                .easing(Easing::EaseInOut)
                .infinite(),
        );
        let _ = sweep.start();
        cleanup(move || sweep.stop());
    });
    view()
        .test_id("pam-export-progress-track")
        .role(AccessibilityRole::Progressbar)
        .label(caption)
        .h(px(8.0))
        .my(px(18.0))
        .flex_shrink_0()
        .rounded_full()
        .overflow_hidden()
        .bg(rgb(palette.control))
        .on_layout(move |bounds: &Bounds<Points>| width.set(bounds.size.width.0))
        .child(
            view()
                .test_id("pam-export-progress-fill")
                .w(percentage(0.34))
                .h_full()
                .rounded_full()
                .bg(rgb(palette.accent))
                .bind_translate_x(&phase.mul(&width)),
        )
}

fn cancel_action(state: PamWorkspace, palette: Palette, title: String) -> View {
    button(title.clone(), move || state.cancel_export())
        .focusable(true)
        .disabled(move || !state.can_cancel_export())
        .disabled_style(|style| style.opacity(0.46).cursor(Cursor::Default))
        .h(px(40.0))
        .flex_shrink_0()
        .rounded_full()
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
            legacy_edge(palette.dark),
            BoxShadow {
                offset_y: px(1.0),
                blur: px(2.0),
                color: rgb(if palette.dark { 0 } else { 0x141a26 })
                    .alpha(if palette.dark { 0.30 } else { 0.06 })
                    .into(),
                ..Default::default()
            },
        ])
        .hover(move |style| style.bg(rgb(palette.control_hover)))
        .focus(move |style| {
            style
                .outline(px(2.0))
                .outline_offset(px(2.0))
                .outline_color(rgb(palette.accent))
        })
        .child(label(title, 12.0, 600, palette.ink).line_height(px(12.0)))
}

fn legacy_edge(dark: bool) -> BoxShadow {
    BoxShadow {
        spread: px(1.0),
        color: if dark {
            rgb(0xffffff).alpha(0.08)
        } else {
            rgb(0x141a26).alpha(0.06)
        }
        .into(),
        ..Default::default()
    }
}

fn legacy_shadow(dark: bool) -> [BoxShadow; 3] {
    let ink = rgb(if dark { 0 } else { 0x141a26 });
    let shadow = |y, blur, spread, alpha| BoxShadow {
        offset_y: px(y),
        blur: px(blur),
        spread: px(spread),
        color: ink.alpha(alpha).into(),
        ..Default::default()
    };
    [
        legacy_edge(dark),
        shadow(4.0, 8.0, -2.0, if dark { 0.35 } else { 0.10 }),
        shadow(16.0, 32.0, -10.0, if dark { 0.45 } else { 0.22 }),
    ]
}
