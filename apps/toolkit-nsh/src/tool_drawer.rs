//! The floating tool panel shared by tool workspaces.
use nsh_core::{keymap::Keystroke, prelude::*};

use crate::{
    preferences,
    ui::{Palette, button, icon, island, label},
};

const SLIDERS: &str = "M4 5h7m4 0h5M4 12h3m4 0h9M4 19h12m4 0h1M11 3v4m-4 3v4m9 3v4";
const NEXT: &str = "m9 6 6 6-6 6";
const PREVIOUS: &str = "m15 6-6 6 6 6";
const CLOSE: &str = "m6 6 12 12M18 6 6 18";
const DOCK_BREAKPOINT: f32 = 1024.0;
const DOCK_INSET: f32 = 346.0;
const HANDLE_TOP: f32 = 76.0;
const HANDLE_HEIGHT: f32 = 120.0;
const EDGE_INSET: f32 = 12.0;
const DRAG_THRESHOLD: f32 = 4.0;

#[derive(Clone, Copy)]
struct HandlePosition(Signal<Option<f32>>);

impl HandlePosition {
    fn new() -> Self {
        Self(signal(preferences::drawer_handle_ratio()))
    }

    fn persist(self) {
        if let Some(ratio) = self.0.get_untracked() {
            preferences::save_drawer_handle_ratio(ratio);
        }
    }
}

/// The handle moves between tools, but each tool keeps its own open state.
pub(crate) fn provide_handle_position() {
    provide_context(HandlePosition::new());
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct HandleRail {
    min: f32,
    max: f32,
}

impl HandleRail {
    fn new(height: f32, narrow: bool, dock_open: bool) -> Self {
        let last = (height - HANDLE_HEIGHT).max(0.0);
        let root_min = EDGE_INSET.min(last);
        let root_max = (last - EDGE_INSET).max(root_min);
        // Keep the handle on the straight edge, clear of rounded corners.
        let corner = if narrow && !dock_open { 22.0 } else { 28.0 };
        let dock_gap = if dock_open { EDGE_INSET } else { 0.0 };
        let min = root_min.max(corner);
        let max = root_max.min(last - corner - dock_gap);
        if min <= max {
            Self { min, max }
        } else {
            let center = ((last - dock_gap) / 2.0).clamp(root_min, root_max);
            Self {
                min: center,
                max: center,
            }
        }
    }

    fn top(self, ratio: Option<f32>) -> f32 {
        ratio.map_or_else(
            || HANDLE_TOP.clamp(self.min, self.max),
            |ratio| self.min + (self.max - self.min) * ratio,
        )
    }

    fn ratio(self, top: f32) -> Option<f32> {
        (self.max > self.min).then(|| ((top - self.min) / (self.max - self.min)).clamp(0.0, 1.0))
    }
}

#[derive(Clone, Copy, PartialEq)]
struct HandleDrag {
    top: f32,
    pointer_y: f32,
}

#[derive(Clone, Copy)]
pub(crate) struct ToolDrawer {
    pub open: Signal<bool>,
    position: HandlePosition,
    handle: ElementRef,
    close_button: ElementRef,
    owner: Owner,
}

impl ToolDrawer {
    pub(crate) fn new() -> Self {
        Self {
            open: signal(false),
            position: use_context::<HandlePosition>()
                .unwrap_or_else(|| HandlePosition(signal(None))),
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
        let [left, top] = crate::shell::drawer_workspace_origin(untracked(window).width.0, width);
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
        // `width` comes from the shell's frame-deferred browser viewport. An
        // additional immediate window subscription here would rebuild the
        // workspace during WebKit's own ResizeObserver delivery.
        let viewport = untracked(window);
        let viewport_narrow = viewport.width.0 <= 720.0;
        let [_, origin_y] = crate::shell::drawer_workspace_origin(viewport.width.0, width);
        let height = signal((viewport.height.0 - origin_y - EDGE_INSET).max(0.0));
        let rail =
            move |height| HandleRail::new(height, viewport_narrow, docked && self.open.get());
        let drag = signal(None::<HandleDrag>);
        let move_handle = move |event: &ResponderEvent| {
            if let Some(start) = drag.get_untracked()
                && let Some(ratio) = untracked(|| {
                    rail(height.get()).ratio(start.top + event.page.y.0 - start.pointer_y)
                })
            {
                self.position.0.set(Some(ratio));
            }
        };
        let finish_drag = move || {
            if drag.get_untracked().is_some() {
                drag.set(None);
                self.position.persist();
            }
        };
        // These are siblings, not a fullscreen hit target around the
        // collapsed handle. Canvas and timeline remain directly interactive.
        view()
            .absolute()
            .inset_0()
            .pointer_events(PointerEvents::None)
            .on_layout(move |bounds: &Bounds<Points>| {
                let measured = bounds.size.height.0;
                if measured != height.get_untracked() {
                    height.set(measured);
                }
                // Choose the same fresh offset as the original CSS, then
                // keep its normalized position on resize. Don't store a
                // preference until the user actually adjusts the handle.
                if self.position.0.get_untracked().is_none()
                    && !self.open.get_untracked()
                    && let Some(ratio) = rail(measured).ratio(HANDLE_TOP)
                {
                    self.position.0.set(Some(ratio));
                }
            })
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
                    .top(move || px(rail(height.get()).top(self.position.0.get())))
                    .w(px(44.0))
                    .h(px(HANDLE_HEIGHT))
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
                    .style_when(
                        move || drag.get().is_some(),
                        |style| style.cursor(Cursor::Grabbing),
                    )
                    .capture_keys(KeyCapture::keys(
                        [
                            "up",
                            "down",
                            "shift+up",
                            "shift+down",
                            "home",
                            "end",
                            "shift+home",
                            "shift+end",
                        ]
                        .into_iter()
                        .filter_map(|key| Keystroke::parse_with(key, false).ok()),
                    ))
                    .on_key_down(move |event: &KeyEvent| {
                        let key = event.key.as_str();
                        if key == "Escape" {
                            self.dismiss();
                            return;
                        }
                        if event.modifiers.ctrl || event.modifiers.cmd || event.modifiers.alt {
                            return;
                        }
                        let rail = untracked(|| rail(height.get()));
                        let top = rail.top(self.position.0.get_untracked());
                        let step = if event.modifiers.shift { 40.0 } else { 16.0 };
                        let next = match key {
                            "ArrowUp" => top - step,
                            "ArrowDown" => top + step,
                            "Home" => rail.min,
                            "End" => rail.max,
                            _ => return,
                        };
                        if let Some(ratio) = rail.ratio(next) {
                            self.position.0.set(Some(ratio));
                            self.position.persist();
                        }
                    })
                    .claim_touches(
                        TouchClaim::on_pan(PanActivation {
                            active_offset_y: Some(px(DRAG_THRESHOLD)),
                            ..Default::default()
                        })
                        .ask(move |request: &ClaimRequest| {
                            let rail = untracked(|| rail(height.get()));
                            if rail.max > rail.min && request.event.gesture.active_touches == 1 {
                                drag.set(Some(HandleDrag {
                                    top: rail.top(self.position.0.get_untracked()),
                                    pointer_y: request.event.gesture.origin.y.0,
                                }));
                                request.claim();
                            }
                        }),
                    )
                    .on_responder_move(move_handle)
                    .on_responder_release(move |event: &ResponderEvent| {
                        move_handle(event);
                        finish_drag();
                    })
                    .on_responder_terminate(move |_: &ResponderEvent| finish_drag())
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn measured_rail_keeps_the_legacy_default_and_maps_a_ratio_across_layouts() {
        let wide = HandleRail::new(860.0, false, false);
        let dock = HandleRail::new(860.0, false, true);
        let compact = HandleRail::new(750.0, true, false);
        assert_eq!(wide.top(None), 76.0);
        assert_eq!(compact.top(None), 76.0);
        let ratio = wide.ratio(216.0);
        assert_eq!(wide.top(ratio), 216.0);
        assert!(compact.top(ratio) < wide.top(ratio));
        assert!(dock.top(ratio) < wide.top(ratio));
        assert_eq!(wide.ratio(-20.0), Some(0.0));
        assert_eq!(wide.ratio(1000.0), Some(1.0));
        assert!(dock.top(Some(1.0)) + HANDLE_HEIGHT <= 860.0 - EDGE_INSET);
    }

    #[test]
    fn rails_too_short_to_move_collapse_without_overwriting_a_ratio() {
        let short = HandleRail::new(145.0, true, false);
        assert_eq!(short.top(Some(0.0)), short.top(Some(1.0)));
        assert_eq!(short.ratio(12.0), None);
        assert!(short.top(None) + HANDLE_HEIGHT <= 145.0);
        let shorter = HandleRail::new(90.0, false, true);
        assert_eq!(shorter.top(None), 0.0);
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
