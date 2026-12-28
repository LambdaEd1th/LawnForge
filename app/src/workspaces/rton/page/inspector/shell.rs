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

#[cfg(target_arch = "wasm32")]
pub(super) fn keep_web_focus_inside() {
    let _scope = stored(web::TabScope::install());
}

#[cfg(target_arch = "wasm32")]
mod web {
    use wasm_bindgen::{JsCast, closure::Closure};
    use web_sys::{Document, HtmlElement, KeyboardEvent};

    pub(super) struct TabScope {
        document: Document,
        listener: Closure<dyn FnMut(KeyboardEvent)>,
    }

    impl TabScope {
        pub(super) fn install() -> Option<Self> {
            let window = web_sys::window()?;
            let document = window.document()?;
            let target = document.clone();
            let listener = Closure::new(move |event: KeyboardEvent| {
                if event.key() != "Tab"
                    || event.default_prevented()
                    || event.is_composing()
                    || event.alt_key()
                    || event.ctrl_key()
                    || event.meta_key()
                {
                    return;
                }
                let Some(active) = target.active_element() else {
                    return;
                };
                let Some(sheet) = active
                    .closest("[data-testid='rton-inspector-sheet']")
                    .ok()
                    .flatten()
                    .filter(|sheet| sheet.closest("[inert]").ok().flatten().is_none())
                else {
                    return;
                };
                // The host makes the page inert while its modal is open, but
                // the browser still tries to leave it at either Tab boundary.
                let Ok(nodes) = sheet.query_selector_all("[tabindex], button, input") else {
                    return;
                };
                let stops = (0..nodes.length())
                    .filter_map(|index| nodes.item(index)?.dyn_into::<HtmlElement>().ok())
                    .filter(|el| {
                        el.tab_index() >= 0
                            && el.get_client_rects().length() != 0
                            && el
                                .closest(":disabled, [aria-disabled='true'], [aria-hidden='true']")
                                .ok()
                                .flatten()
                                .is_none()
                    })
                    .collect::<Vec<_>>();
                if stops.is_empty() {
                    return;
                }
                let current = stops.iter().position(|el| el.is_same_node(Some(&active)));
                let next = match (current, event.shift_key()) {
                    (Some(index), true) => (index + stops.len() - 1) % stops.len(),
                    (Some(index), false) => (index + 1) % stops.len(),
                    (None, true) => stops.len() - 1,
                    (None, false) => 0,
                };
                event.prevent_default();
                event.stop_propagation();
                let _ = stops[next].focus();
            });
            document
                .add_event_listener_with_callback_and_bool(
                    "keydown",
                    listener.as_ref().unchecked_ref(),
                    true,
                )
                .ok()?;
            Some(Self { document, listener })
        }
    }

    impl Drop for TabScope {
        fn drop(&mut self) {
            let _ = self.document.remove_event_listener_with_callback_and_bool(
                "keydown",
                self.listener.as_ref().unchecked_ref(),
                true,
            );
        }
    }
}
