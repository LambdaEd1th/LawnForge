//! The floating tool panel shared by tool workspaces.
use nsh_core::prelude::*;

use crate::ui::{Palette, button, icon, island, label};

const SLIDERS: &str = "M4 5h7m4 0h5M4 12h3m4 0h9M4 19h12m4 0h1M11 3v4m-4 3v4m9 3v4";
const NEXT: &str = "m9 6 6 6-6 6";
const PREVIOUS: &str = "m15 6-6 6 6 6";
const CLOSE: &str = "m6 6 12 12M18 6 6 18";
const DOCK_BREAKPOINT: f32 = 1024.0;
const DOCK_INSET: f32 = 346.0;

#[derive(Clone, Copy)]
pub(crate) struct ToolDrawer {
    pub open: Signal<bool>,
    top: Signal<Option<f32>>,
    handle: ElementRef,
    close_button: ElementRef,
    owner: Owner,
}

impl ToolDrawer {
    pub(crate) fn new() -> Self {
        Self::at(28.0)
    }

    pub(crate) fn at(top: f32) -> Self {
        Self::with_top(Some(top))
    }

    pub(crate) fn centered() -> Self {
        Self::with_top(None)
    }

    fn with_top(top: Option<f32>) -> Self {
        Self {
            open: signal(false),
            top: signal(top),
            handle: element_ref(),
            close_button: element_ref(),
            owner: Owner::current(),
        }
    }

    pub(crate) fn content_padding(self, width: f32, resting: f32, drawer_origin: f32) -> Points {
        px(if width >= DOCK_BREAKPOINT && self.open.get() {
            DOCK_INSET + drawer_origin
        } else {
            resting
        })
    }

    fn default_top() -> f32 {
        ((window().height.0 - 218.0) / 2.0).max(0.0)
    }

    fn toggle(self) {
        if self.open.get_untracked() {
            self.dismiss();
        } else {
            self.handle.focus();
            self.open.set(true);
        }
    }

    fn dismiss(self) {
        if !self.open.get_untracked() {
            return;
        }
        self.open.set(false);
        self.owner.run(|| {
            after_answer(move || {
                if !self.open.get_untracked() {
                    self.handle.focus();
                }
            });
        });
    }

    fn panel(self, palette: Palette, actions: impl IntoElement) -> View {
        island(palette)
            .test_id("tool-drawer-panel")
            .min_h(px(0.0))
            .child(
                view()
                    .flex_row()
                    .flex_shrink_0()
                    .items_center()
                    .justify_between()
                    .pl(px(16.0))
                    .pr(px(12.0))
                    .py(px(10.0))
                    .border_b_1()
                    .border_color(rgb(palette.border))
                    .child(dynamic(move || {
                        label(
                            nsh_core::t!("toolbar-label").to_uppercase(),
                            12.0,
                            650,
                            palette.muted,
                        )
                    }))
                    .child(
                        button("", move || self.dismiss())
                            .label(move || SharedString::from(nsh_core::t!("toolbar-collapse")))
                            .element_ref(&self.close_button)
                            .test_id("tool-drawer-close")
                            .focusable(true)
                            .w(px(30.0))
                            .h(px(30.0))
                            .rounded_full()
                            .hover(move |style| style.bg(rgb(palette.control_hover)))
                            .child(icon(CLOSE, palette.muted, 15.0)),
                    ),
            )
            .child(
                scroll()
                    .flex_1()
                    .min_h(px(0.0))
                    .w_full()
                    .child(view().w_full().p(px(16.0)).child(actions)),
            )
    }

    fn modal(self, palette: Palette, width: f32, actions: impl IntoElement) -> Modal {
        #[cfg(target_arch = "wasm32")]
        let _tab_scope = stored(web_tab_scope::install());
        let narrow = width <= 720.0;
        let [left, top] = crate::shell::drawer_workspace_origin(window().width.0, width);
        let pane_width = if narrow {
            (width - 24.0).max(0.0)
        } else {
            (width - 76.0).clamp(120.0, 320.0)
        };
        nsh_core::element::modal()
            .animation(ModalAnimation::None)
            // Although presented in its own layer, NSH inherits pointer
            // behavior from the source, whose inline overlay passes clicks through.
            .pointer_events(PointerEvents::Auto)
            .label(move || SharedString::from(nsh_core::t!("toolbar-label")))
            .close_on_escape(true)
            .on_cancel(move || self.dismiss())
            .on_open(move || self.close_button.focus())
            .child(
                view()
                    .absolute()
                    .left(px(left))
                    .right_0()
                    .top(px(top))
                    .bottom(px(12.0))
                    .bg(rgba(0x00000059))
                    .backdrop_blur(px(8.0))
                    .focusable(false)
                    .test_id("tool-drawer-backdrop")
                    .on_press(move || self.dismiss()),
            )
            .child(
                self.panel(palette, actions)
                    .absolute()
                    .left(px(left + 12.0))
                    .top(px(top + 48.0))
                    .bottom(px(if narrow { 17.0 } else { 24.0 }))
                    .w(px(pane_width)),
            )
    }

    pub(crate) fn overlay<E: IntoElement + 'static>(
        self,
        palette: Palette,
        width: f32,
        actions: impl Fn() -> E + 'static,
    ) -> impl IntoElement {
        let docked = width >= DOCK_BREAKPOINT;
        // These are siblings, not a fullscreen hit target around the
        // collapsed handle. Canvas and timeline remain directly interactive.
        view()
            .absolute()
            .inset_0()
            .pointer_events(PointerEvents::None)
            .child(when(
                move || self.open.get(),
                move || {
                    if docked {
                        self.panel(palette, actions())
                            .absolute()
                            .left(px(12.0))
                            .top_0()
                            .bottom(px(12.0))
                            .w(px(320.0))
                            .pointer_events(PointerEvents::Auto)
                            .on_key_down(move |event: &KeyEvent| {
                                if event.key.as_str() == "Escape" {
                                    self.dismiss();
                                }
                            })
                            .into_element()
                    } else {
                        self.modal(palette, width, actions()).into_element()
                    }
                },
            ))
            .child(
                button("", move || self.toggle())
                    .element_ref(&self.handle)
                    .label(move || {
                        SharedString::from(nsh_core::t!(if self.open.get() {
                            "toolbar-collapse"
                        } else {
                            "toolbar-expand"
                        }))
                    })
                    .accessibility_state(move || AccessibilityState {
                        expanded: Some(self.open.get()),
                        ..Default::default()
                    })
                    .style_with(move |style| {
                        if !docked && self.open.get() {
                            style.hidden()
                        } else {
                            style
                        }
                    })
                    .absolute()
                    .left(move || px(if self.open.get() { 332.0 } else { 0.0 }))
                    .top(move || px(self.top.get().unwrap_or_else(Self::default_top)))
                    .w(px(44.0))
                    .h(px(120.0))
                    .gap(px(3.0))
                    .flex_col()
                    .pointer_events(PointerEvents::Auto)
                    .test_id("tool-drawer-handle")
                    .rounded_r(px(18.0))
                    .border_1()
                    .border_color(rgb(palette.border))
                    .bg(rgb(palette.card))
                    .shadow_sm()
                    .focusable(true)
                    .on_key_down(move |event: &KeyEvent| {
                        if event.key.as_str() == "Escape" {
                            self.dismiss();
                        }
                    })
                    .on_pan_end(move |event: &PanEvent| {
                        let displacement = event.translation.y.0;
                        if !event.cancelled && displacement.abs() >= 4.0 {
                            self.top.update(|top| {
                                *top = Some(
                                    (top.unwrap_or_else(Self::default_top) + displacement)
                                        .clamp(0.0, (window().height.0 - 230.0).max(0.0)),
                                );
                            });
                        }
                    })
                    .child(icon(SLIDERS, palette.accent_text, 14.0))
                    .child(dynamic(move || {
                        let title = nsh_core::t!("toolbar-label");
                        if title
                            .chars()
                            .all(|ch| ('\u{4e00}'..='\u{9fff}').contains(&ch))
                        {
                            view().items_center().children(title.chars().map(|ch| {
                                label(ch.to_string(), 10.0, 600, palette.muted)
                                    .line_height(px(11.0))
                            }))
                        } else {
                            view().w(px(14.0)).h(px(82.0)).child(
                                label(title, 10.0, 650, palette.muted)
                                    .absolute()
                                    .left(px(-34.0))
                                    .top(px(34.0))
                                    .w(px(82.0))
                                    .h(px(14.0))
                                    .text_center()
                                    .number_of_lines(1)
                                    .rotate(nsh_core::geometry::Radians(
                                        std::f32::consts::FRAC_PI_2,
                                    )),
                            )
                        }
                    }))
                    .child(dynamic(move || {
                        icon(
                            if self.open.get() { PREVIOUS } else { NEXT },
                            palette.accent_text,
                            13.0,
                        )
                    })),
            )
    }
}

#[cfg(target_arch = "wasm32")]
mod web_tab_scope {
    use wasm_bindgen::{JsCast, closure::Closure};
    use web_sys::{Document, HtmlElement, KeyboardEvent};

    // The NSH modal makes the underlying surface inert. On the Web,
    // native Tab traversal can still leave the app (or skip its buttons
    // in WebKit). Keep the legacy focus cycle inside this drawer only.
    pub(super) struct TabScope {
        document: Document,
        keydown: Closure<dyn FnMut(KeyboardEvent)>,
    }

    pub(super) fn install() -> Option<TabScope> {
        let document = web_sys::window()?.document()?;
        let target = document.clone();
        let keydown = Closure::new(move |event: KeyboardEvent| {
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
            let Some(panel) = active
                .closest("[data-testid='tool-drawer-panel']")
                .ok()
                .flatten()
            else {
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
                            .closest(
                                ":disabled, [aria-disabled='true'], [inert], [aria-hidden='true']",
                            )
                            .ok()
                            .flatten()
                            .is_none()
                })
                .collect();
            if stops.is_empty() {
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
}
