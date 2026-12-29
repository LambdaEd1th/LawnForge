use nsh_core::{keymap::Keystroke, prelude::*};

use crate::{sheet_motion::SheetMotion, ui::Palette};

pub(super) fn overlay(
    palette: Palette,
    (width, motion): (f32, SheetMotion),
    (title, close_label): (String, String),
    open: Signal<bool>,
    compact_height: impl Fn() -> f32 + 'static,
    body: impl IntoElement,
) -> Dialog {
    let compact = width <= 720.0;
    let [left, top] = crate::shell::workspace_origin(untracked(window).width.0, width);
    let dismiss = move || open.set(false);
    let sheet = crate::ui::expressive::sheet(palette)
        .bind_motion(&motion.panel)
        .test_id("rton-inspector-sheet")
        .absolute()
        .right_0()
        .bottom_0()
        .rounded(px(28.0))
        .style_with(move |style| {
            if compact {
                style
                    .w_full()
                    .h(px(compact_height().min(640.0)))
                    .max_h(percentage(0.78))
                    .rounded_b(px(0.0))
                    .pt(px(9.0))
            } else {
                style
                    .top_0()
                    .w(px((width - 44.0).clamp(0.0, 390.0)))
                    .rounded_r(px(0.0))
            }
        })
        .child(compact.then(|| {
            view()
                .test_id("rton-inspector-grabber")
                .self_center()
                .w(px(38.0))
                .h(px(4.0))
                .mb(px(2.0))
                .flex_shrink_0()
                .rounded_full()
                .bg(rgb(palette.faint))
        }))
        .child(body);
    crate::ui::dialog::workspace_modal()
        .animation(ModalAnimation::None)
        .pointer_events(PointerEvents::Auto)
        .role(AccessibilityRole::Dialog)
        .label(title)
        .capture_keys(KeyCapture::keys(
            Keystroke::parse_with("escape", false).ok(),
        ))
        .close_on_escape(true)
        .on_cancel(dismiss)
        .child(
            view()
                .absolute()
                .left(px(left))
                .right(px(if compact { 0.0 } else { 12.0 }))
                .top(px(top))
                .bottom(px(if compact { 7.0 } else { 12.0 }))
                .child(
                    view()
                        .bind_motion(&motion.backdrop)
                        .test_id("rton-inspector-backdrop")
                        .absolute()
                        .inset_0()
                        .rounded(px(16.0))
                        .bg(crate::ui::dialog::scrim())
                        .role(AccessibilityRole::Button)
                        .label(close_label)
                        .focusable(false)
                        .on_press(dismiss),
                )
                .child(sheet),
        )
}
