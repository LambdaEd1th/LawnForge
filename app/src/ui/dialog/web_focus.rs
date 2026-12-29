use wasm_bindgen::{JsCast, closure::Closure};
use web_sys::{Document, HtmlElement, KeyboardEvent};

// An NSH modal makes the rest of the surface inert, but WebKit can
// still skip buttons and let native Tab traversal leave the page.
pub(crate) struct TabScope {
    document: Document,
    keydown: Closure<dyn FnMut(KeyboardEvent)>,
}

/// Deliver a web key dismissal inside the modal's NSH owner. When the
/// modal unmounts, the document listener and the waiting task go with it.
pub(crate) fn scoped_dismiss(selector: &'static str, dismiss: impl FnOnce() + 'static) {
    use nsh_core::prelude::{spawn, stored};
    let (notify, keys) = futures_channel::oneshot::channel();
    drop(spawn(async move {
        if keys.await.is_ok() {
            dismiss();
        }
    }));
    let notify = std::cell::RefCell::new(Some(notify));
    stored(install_with_dismiss(selector, move || {
        if let Some(notify) = notify.borrow_mut().take() {
            let _ = notify.send(());
        }
    }));
}

/// Trap keyboard traversal while letting NSH handle Escape natively.
pub(crate) fn scoped_tabs(selector: &'static str) {
    nsh_core::prelude::stored(install_impl(selector, None));
}

fn install_with_dismiss(selector: &'static str, dismiss: impl Fn() + 'static) -> Option<TabScope> {
    install_impl(selector, Some(Box::new(dismiss)))
}

fn install_impl(selector: &'static str, dismiss: Option<Box<dyn Fn()>>) -> Option<TabScope> {
    let document = web_sys::window()?.document()?;
    let target = document.clone();
    let keydown = Closure::new(move |event: KeyboardEvent| {
        if event.default_prevented()
            || event.is_composing()
            || event.alt_key()
            || event.ctrl_key()
            || event.meta_key()
        {
            return;
        }
        let escape = event.key() == "Escape" && dismiss.is_some();
        if event.key() != "Tab" && !escape {
            return;
        }
        let Some(active) = target.active_element() else {
            return;
        };
        let panel = if escape && active.tag_name() == "BODY" {
            target.query_selector(selector).ok().flatten()
        } else {
            active.closest(selector).ok().flatten()
        };
        let Some(panel) = panel else {
            return;
        };
        if panel
            .closest("[aria-modal='true']")
            .ok()
            .flatten()
            .is_none()
            || panel.closest("[inert]").ok().flatten().is_some()
        {
            return;
        }
        if escape && let Some(dismiss) = &dismiss {
            // Select/Menu popups are portalled alongside the panel. A pointer
            // can open one without moving focus from the panel's close button,
            // so check its triggers before taking Escape from the NSH host.
            if panel
                .query_selector(
                    "[aria-expanded='true'][aria-haspopup]:not([aria-haspopup='false'])",
                )
                .ok()
                .flatten()
                .is_some()
            {
                return;
            }
            // The Web host blurs a focused text input on Escape before
            // dismissing some modal configurations. A resource sheet uses
            // the first Escape to close, even with its regex field focused.
            event.prevent_default();
            event.stop_propagation();
            dismiss();
            return;
        }
        let Ok(nodes) =
            panel.query_selector_all("[tabindex], a[href], button, input, select, textarea")
        else {
            return;
        };
        let stops: Vec<_> = (0..nodes.length())
            .filter_map(|index| nodes.item(index)?.dyn_into::<HtmlElement>().ok())
            .filter(|el| {
                el.tab_index() >= 0
                    && el.get_client_rects().length() != 0
                    && el
                        .closest(":disabled, [aria-disabled='true'], [inert], [aria-hidden='true']")
                        .ok()
                        .flatten()
                        .is_none()
            })
            .collect();
        if stops.is_empty() {
            // An empty resource sheet focuses its panel. Until controls
            // appear, Tab in either direction must stay on that panel.
            if active.is_same_node(Some(&panel)) {
                event.prevent_default();
                event.stop_propagation();
            }
            return;
        }
        let index = stops.iter().position(|el| el.is_same_node(Some(&active)));
        let next = match (index, event.shift_key()) {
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
            keydown.as_ref().unchecked_ref(),
            true,
        )
        .ok()?;
    Some(TabScope { document, keydown })
}

impl Drop for TabScope {
    fn drop(&mut self) {
        let _ = self.document.remove_event_listener_with_callback_and_bool(
            "keydown",
            self.keydown.as_ref().unchecked_ref(),
            true,
        );
    }
}
