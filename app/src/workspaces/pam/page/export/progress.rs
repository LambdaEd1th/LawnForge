use nsh_core::{keymap::Keystroke, prelude::*};

use super::super::{I18n, Palette, PamWorkspace, label};
use crate::{
    sheet_motion::LEGACY_SPRING,
    ui::dialog::{self, Action},
};

pub(in crate::workspaces::pam::page) fn progress(
    state: PamWorkspace,
    palette: Palette,
    locale: I18n,
    width: Memo<f32>,
) -> impl IntoElement {
    let compact = computed(move || width.get() <= 640.0);
    // Only mounting/unmounting a job should restart the entrance, sweep and
    // focus. The same modal remains while a cancellation is acknowledged.
    let title = computed(move || state.export_progress());
    dynamic(move || {
        title
            .get()
            .map(|title| dialog(state, palette, locale, compact.get(), title))
    })
}

fn dialog(
    state: PamWorkspace,
    palette: Palette,
    locale: I18n,
    compact: bool,
    title: &'static str,
) -> Dialog {
    let exporting = locale.pam("exporting");
    let cancel = locale.pam("cancel");
    let cancel_button = element_ref();
    let entrance = motion().entering(
        MotionSpec::new(KeyframeTiming::new(220.0).easing(LEGACY_SPRING))
            .values(MotionChannel::Opacity, [0.0, 1.0])
            .values(MotionChannel::TranslateY, [14.0, 0.0])
            .values(MotionChannel::Scale, [0.975, 1.0]),
    );

    crate::ui::dialog::workspace_modal()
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
                .child(dialog::workspace_scrim().test_id("pam-export-progress-scrim"))
                .child(dialog::toolbar_shade())
                .child(
                    dialog::panel(palette)
                        .test_id("pam-export-progress")
                        .w_full()
                        .when(!compact, |v| v.max_w(px(420.0)))
                        .p(px(20.0))
                        .overflow_hidden()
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
                        .child(track(palette, locale.pam("exporting")))
                        .child(
                            dialog::action(palette, cancel, Action::Cancel, move || {
                                state.cancel_export()
                            })
                            .disabled(move || !state.can_cancel_export())
                            .focus(move |s| {
                                s.outline(px(2.0))
                                    .outline_offset(px(2.0))
                                    .outline_color(rgb(palette.accent_text))
                            })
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
