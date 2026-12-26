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
    let [left, top] = crate::shell::drawer_workspace_origin(untracked(window).width.0, width);
    let dismiss = move || open.set(false);
    let sheet = view()
        .bind_motion(&motion.panel)
        .test_id("rton-inspector-sheet")
        .absolute()
        .right_0()
        .bottom_0()
        .min_h(px(0.0))
        .overflow_hidden()
        .rounded(px(28.0))
        .border_1()
        .border_color(rgb(0xdddfe2).alpha(if palette.dark { 0.12 } else { 0.90 }))
        .bg(rgb(palette.card).alpha(0.72 * 0.94))
        .shadow([BoxShadow {
            offset_x: px(if compact { 0.0 } else { -24.0 }),
            offset_y: px(if compact { -24.0 } else { 0.0 }),
            blur: px(70.0),
            color: rgb(0x0a221d)
                .alpha(if compact { 0.20 } else { 0.18 })
                .into(),
            ..Default::default()
        }])
        .backdrop_blur(px(30.0))
        .backdrop_saturate(1.45)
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
    nsh_core::element::modal()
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
                        .bg(rgb(0x0c1a17).alpha(0.22))
                        .backdrop_blur(px(5.0))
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
    use web_sys::{Document, Element, HtmlElement, KeyboardEvent};

    pub(super) struct TabScope {
        document: Document,
        listener: Closure<dyn FnMut(KeyboardEvent)>,
        focus_style: Option<Element>,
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
            // After a pointer opens the old sheet, Chromium paints the
            // programmatically focused tab. WebKit does not, even though
            // NSH's explicit focus call happens to match its pseudo-class.
            // Keep NSH's modality handling for keyboard focus on every host.
            let focus_style = (|| {
                let ua = window.navigator().user_agent().ok()?;
                if !ua.split_ascii_whitespace().any(|token| {
                    token.starts_with("Chrome/")
                        || token.starts_with("Chromium/")
                        || token.starts_with("HeadlessChrome/")
                }) {
                    return None;
                }
                let head = document.query_selector("head").ok()??;
                let style = document.create_element("style").ok()?;
                style.set_text_content(Some(
                    "[data-testid='rton-inspector-tabs'] [role='tab']:focus-visible {\
                        outline: 2px solid #33ccbb; outline-offset: 2px;\
                    }",
                ));
                head.append_child(&style).ok()?;
                Some(style)
            })();
            Some(Self {
                document,
                listener,
                focus_style,
            })
        }
    }

    impl Drop for TabScope {
        fn drop(&mut self) {
            if let Some(style) = self.focus_style.take() {
                style.remove();
            }
            let _ = self.document.remove_event_listener_with_callback_and_bool(
                "keydown",
                self.listener.as_ref().unchecked_ref(),
                true,
            );
        }
    }
}
