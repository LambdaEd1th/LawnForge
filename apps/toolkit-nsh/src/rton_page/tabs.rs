//! RTON tab gestures act on stable document IDs, not editor instances.
use nsh_base::{OpenChangeReason, SelectEvent, SelectItem, SelectValue, select};
use nsh_core::{TouchEvent, TouchPhase, keymap::Keystroke, prelude::*};
use rton_editor_core::WorkerEditorMode;
use rton_tool::file_paths;

use super::EDITOR_MODES;
use crate::{
    i18n::RtonI18n as I18n,
    rton_workspace::{RtonTab, RtonWorkspace, mode_name},
    ui::{Palette, button, card, icon, label},
};

const GAP: f32 = 4.0;
const TAB_HEIGHT: f32 = 32.0;
const PLUS: &str = "M12 5v14m-7-7h14";
const CHEVRON: &str = "m6 9 6 6 6-6";
const CLOSE: &str = "m6 6 12 12M18 6 6 18";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Marker {
    id: u64,
    after: bool,
}

#[derive(Clone, Copy, PartialEq)]
struct Gesture {
    serial: u64,
    source: u64,
    viewport: Option<Bounds<Points>>,
    pointer: Point<Points>,
    released: bool,
}

#[derive(Clone, Copy)]
struct Reorder {
    state: RtonWorkspace,
    tab_width: f32,
    viewport: ElementRef,
    scroll_x: Signal<f32>,
    drag: Signal<Option<Gesture>>,
    serial: Signal<u64>,
    suppress_press: Signal<Option<u64>>,
}

impl Reorder {
    fn begin(self, source: u64, request: &ClaimRequest) {
        if request.event.gesture.active_touches != 1
            || self.state.tabs.with_untracked(|tabs| tabs.len() < 2)
            || self.drag.get_untracked().is_some()
        {
            return;
        }
        let serial = self.serial.get_untracked().wrapping_add(1);
        self.serial.set(serial);
        self.suppress_press.set(Some(source));
        self.drag.set(Some(Gesture {
            serial,
            source,
            viewport: None,
            pointer: request.event.page,
            released: false,
        }));
        request.claim();
        let anchor = self.viewport.measure();
        drop(spawn(async move {
            let anchor = anchor.await;
            let Some(mut drag) = self
                .drag
                .get_untracked()
                .filter(|drag| drag.serial == serial)
            else {
                return;
            };
            if let Some(anchor) = anchor {
                drag.viewport = Some(Bounds::new(anchor.page, anchor.frame.size));
                self.drag.set(Some(drag));
                if drag.released {
                    self.commit(drag);
                }
            } else {
                self.drag.set(None);
            }
        }));
    }

    fn pointer(self, source: u64, point: Point<Points>, released: bool) {
        if let Some(mut drag) = self
            .drag
            .get_untracked()
            .filter(|drag| drag.source == source)
        {
            drag.pointer = point;
            drag.released = released;
            self.drag.set(Some(drag));
            if released && drag.viewport.is_some() {
                self.commit(drag);
            }
        }
    }

    fn cancel(self, source: u64) {
        if self
            .drag
            .with_untracked(|drag| drag.is_some_and(|drag| drag.source == source))
        {
            self.drag.set(None);
        }
    }

    fn marker(self, drag: Gesture) -> Option<Marker> {
        let viewport = drag.viewport?;
        let x = drag.pointer.x.0 - viewport.origin.x.0;
        let y = drag.pointer.y.0 - viewport.origin.y.0;
        if !(0.0..viewport.size.width.0).contains(&x) || !(0.0..viewport.size.height.0).contains(&y)
        {
            return None;
        }
        let (index, after) = hit(x + self.scroll_x.get(), self.tab_width)?;
        self.state.tabs.with(|tabs| {
            let tab = tabs.get(index)?;
            (tab.id != drag.source).then_some(Marker { id: tab.id, after })
        })
    }

    fn commit(self, drag: Gesture) {
        self.drag.set(None);
        if let Some(target) = self.marker(drag) {
            self.state.reorder_tab(drag.source, target.id, target.after);
        }
    }

    fn step(self, source: u64, after: bool) {
        let other = self.state.tabs.with_untracked(|tabs| {
            let at = tabs.iter().position(|tab| tab.id == source)?;
            let index = if after { at + 1 } else { at.checked_sub(1)? };
            tabs.get(index).map(|tab| tab.id)
        });
        if let Some(other) = other {
            self.state.reorder_tab(source, other, after);
        }
    }
}

fn hit(content_x: f32, width: f32) -> Option<(usize, bool)> {
    if !content_x.is_finite() || content_x < 0.0 {
        return None;
    }
    let stride = width + GAP;
    let index = (content_x / stride).floor() as usize;
    Some((index, content_x - index as f32 * stride >= width / 2.0))
}

pub(super) fn strip(state: RtonWorkspace, palette: Palette, i18n: I18n, width: f32) -> View {
    let reorder = Reorder {
        state,
        tab_width: (width * 0.22).clamp(150.0, 260.0),
        viewport: element_ref(),
        scroll_x: signal(0.0),
        drag: signal(None),
        serial: signal(0),
        suppress_press: signal(None),
    };
    let marker = computed(move || reorder.drag.get().and_then(|drag| reorder.marker(drag)));
    view()
        .h(px(38.0))
        .flex_shrink_0()
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .border_b_1()
        .border_color(rgb(palette.border))
        .test_id("rton-tab-strip")
        .child(
            scroll()
                .horizontal()
                .h_full()
                .flex_1()
                .min_w(px(0.0))
                .role(AccessibilityRole::Tablist)
                .label(i18n.t("tabs-open-files"))
                .element_ref(&reorder.viewport)
                .on_scroll(move |event: &ScrollEvent| {
                    reorder.scroll_x.set(event.offset.x.0.max(0.0))
                })
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(GAP))
                        .child(each(
                            state.tabs,
                            |tab| tab.id,
                            move |tab, _| {
                                header(tab.get_untracked(), reorder, marker, palette, i18n)
                            },
                        ))
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .flex_shrink_0()
                                .child(
                                    button("", move || state.new_default_document(i18n))
                                        .label(move || {
                                            SharedString::from(
                                                i18n.t_args(
                                                    "tabs-new-file",
                                                    &[(
                                                        "format",
                                                        mode_name(
                                                            state.indicated_mode().unwrap_or(
                                                                WorkerEditorMode::RtonHex,
                                                            ),
                                                        )
                                                        .to_owned(),
                                                    )],
                                                ),
                                            )
                                        })
                                        .test_id("rton-new")
                                        .w(px(32.0))
                                        .h(px(32.0))
                                        .focusable(true)
                                        .disabled(move || state.busy.get())
                                        .child(icon(PLUS, palette.muted, 15.0)),
                                )
                                .child(super::new_menu(state, palette, i18n, CHEVRON)),
                        ),
                ),
        )
        .child(mode_select(state, palette, i18n))
}

fn mode_select(state: RtonWorkspace, palette: Palette, i18n: I18n) -> View {
    let default_title = mode_name(WorkerEditorMode::RtonHex);
    let changed = stored(false);
    view().flex_shrink_0().child(
        select()
            .accessibility_label(i18n.t("toolbar-group-format"))
            .items(
                EDITOR_MODES
                    .map(|mode| SelectItem::new(mode_name(mode), mode_name(mode)))
                    .to_vec(),
            )
            .value(move || {
                SelectValue::from(
                    state
                        .indicated_mode()
                        .map(mode_name)
                        .map(SharedString::from),
                )
            })
            .placeholder(default_title)
            .disabled(move || state.busy.get())
            .cover(false)
            .align(Align::End)
            .offset(px(5.0))
            .popup_style(move |style| {
                style
                    .min_w(px(108.0))
                    .rounded(px(10.0))
                    .border_1()
                    .border_color(rgb(palette.border))
                    .bg(rgb(palette.card))
                    .shadow_lg()
            })
            .trigger(
                card(palette, 9.0)
                    .test_id("rton-mode-select")
                    .w(px(86.0))
                    .h(px(TAB_HEIGHT))
                    .px(px(9.0))
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap(px(5.0))
                    .bg(rgb(palette.control))
                    .hover(move |style| style.bg(rgb(palette.control_hover)))
                    .disabled_style(|style| style.opacity(0.55))
                    .child(dynamic(move || {
                        label(
                            state.indicated_mode().map_or(default_title, mode_name),
                            11.5,
                            700,
                            palette.ink,
                        )
                    }))
                    .child(icon(CHEVRON, palette.muted, 12.0)),
            )
            .on_change(move |selection: &Option<SharedString>| {
                if let Some(mode) = EDITOR_MODES
                    .into_iter()
                    .find(|mode| selection.as_deref() == Some(mode_name(*mode)))
                {
                    changed.replace(true);
                    state.switch(mode, i18n);
                }
            })
            .on_open_change(move |event: &SelectEvent| match event {
                SelectEvent::OpenChange(true, _) => {
                    changed.replace(false);
                }
                // NSH reports a value change before the selection closes.
                // Choosing the already visible mode still sets the user's
                // preference or cancels a background conversion to another mode.
                SelectEvent::OpenChange(false, OpenChangeReason::Select)
                    if !changed.replace(false) =>
                {
                    if let Some(mode) = untracked(|| state.indicated_mode()) {
                        state.switch(mode, i18n);
                    }
                }
                _ => {}
            }),
    )
}

fn header(
    tab: RtonTab,
    reorder: Reorder,
    marker: Memo<Option<Marker>>,
    palette: Palette,
    i18n: I18n,
) -> View {
    let pointer = signal(false);
    let activate = move || reorder.state.active.get() == Some(tab);
    let name = file_paths::leaf_display_name(&tab.name.get_untracked());
    card(palette, 10.0)
        .w(px(reorder.tab_width))
        .h(px(TAB_HEIGHT))
        .flex_shrink_0()
        .flex_row()
        .items_center()
        .px(px(8.0))
        .style_when(
            move || {
                reorder
                    .drag
                    .with(|drag| drag.is_some_and(|drag| drag.source == tab.id))
            },
            |style| style.opacity(0.5),
        )
        .bg(move || {
            rgb(if activate() {
                palette.control_hover
            } else {
                palette.control
            })
        })
        .child(
            button(name.clone(), {
                move || {
                    if reorder.suppress_press.get_untracked() != Some(tab.id) {
                        reorder.state.activate(tab);
                    }
                }
            })
            .role(AccessibilityRole::Tab)
            .test_id(&format!("rton-tab-{}", tab.id))
            .focusable(activate)
            .accessibility_state(move || AccessibilityState {
                selected: activate(),
                ..Default::default()
            })
            .flex_1()
            .min_w(px(0.0))
            .justify_start()
            .h_full()
            .px(px(4.0))
            .on_press_down(move || reorder.suppress_press.set(None))
            .on_touch(move |event: &TouchEvent| {
                if event.phase == TouchPhase::Start {
                    pointer.set(event.points.iter().any(|point| {
                        point.changed
                            && matches!(point.pointer_type, PointerType::Mouse | PointerType::Pen)
                    }));
                    reorder.suppress_press.set(None);
                }
            })
            // A platform horizontal pan marks its view touch-action: pan-y
            // on Web even when the claim is rejected. Ask on movement instead
            // so an ordinary horizontal finger swipe can scroll the strip.
            .claim_touches(TouchClaim::on_move().ask(move |request: &ClaimRequest| {
                let delta = request.event.gesture.delta;
                if pointer.get_untracked() && delta.x.0.abs() >= 6.0 && delta.y.0.abs() < 18.0 {
                    reorder.begin(tab.id, request);
                }
            }))
            .on_responder_move(move |event: &ResponderEvent| {
                reorder.pointer(tab.id, event.page, false)
            })
            .on_responder_release(move |event: &ResponderEvent| {
                reorder.pointer(tab.id, event.page, true)
            })
            .on_responder_terminate(move |_: &ResponderEvent| reorder.cancel(tab.id))
            .capture_keys(KeyCapture::keys(
                ["alt+shift+left", "alt+shift+right"]
                    .into_iter()
                    .filter_map(|key| Keystroke::parse_with(key, false).ok()),
            ))
            .on_key_down(move |event: &KeyEvent| {
                if event.default_prevented && event.modifiers.alt && event.modifiers.shift {
                    match event.key.as_str() {
                        "ArrowLeft" => reorder.step(tab.id, false),
                        "ArrowRight" => reorder.step(tab.id, true),
                        _ => {}
                    }
                }
            })
            .child(
                view()
                    .w(px(6.0))
                    .h(px(6.0))
                    .rounded(px(3.0))
                    .flex_shrink_0()
                    .bg(move || {
                        rgb(if activate() || tab.dirty.get() {
                            palette.accent
                        } else {
                            palette.faint
                        })
                    }),
            )
            .child(label(name.clone(), 12.0, 600, palette.ink).number_of_lines(1)),
        )
        .child(
            button(format!("{} {name}", i18n.t("title-close-tab")), move || {
                reorder.state.request_close(tab)
            })
            .w(px(24.0))
            .h(px(28.0))
            .child(icon(CLOSE, palette.muted, 12.0)),
        )
        .child(when(activate, move || {
            view()
                .absolute()
                .left(px(12.0))
                .right(px(12.0))
                .bottom(px(0.0))
                .h(px(2.0))
                .rounded(px(1.0))
                .bg(rgb(palette.accent))
                .pointer_events(PointerEvents::None)
        }))
        .child(dynamic(move || {
            marker
                .get()
                .filter(|marker| marker.id == tab.id)
                .map(|marker| {
                    view()
                        .absolute()
                        .top(px(3.0))
                        .bottom(px(3.0))
                        .w(px(2.0))
                        .rounded(px(1.0))
                        .bg(rgb(palette.accent))
                        .pointer_events(PointerEvents::None)
                        .test_id("rton-tab-insertion-marker")
                        .when(marker.after, |style| style.right_0())
                        .when(!marker.after, |style| style.left_0())
                })
        }))
}

#[cfg(test)]
mod tests {
    use super::hit;

    #[test]
    fn midpoint_places_left_and_right_sides_on_stable_targets() {
        assert_eq!(hit(-1.0, 150.0), None);
        assert_eq!(hit(0.0, 150.0), Some((0, false)));
        assert_eq!(hit(74.0, 150.0), Some((0, false)));
        assert_eq!(hit(75.0, 150.0), Some((0, true)));
        assert_eq!(hit(150.0, 150.0), Some((0, true)));
        assert_eq!(hit(154.0, 150.0), Some((1, false)));
        assert_eq!(hit(383.0, 150.0), Some((2, true)));
    }
}
