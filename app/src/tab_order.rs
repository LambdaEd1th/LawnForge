//! Reorder stable document IDs without replacing or activating their editors.

use nsh_core::{TouchEvent, TouchPhase, keymap::Keystroke, prelude::*};

use crate::ui::Palette;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Insertion {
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
pub(crate) struct TabOrder<T: Copy + 'static> {
    tabs: Signal<Vec<T>>,
    id: fn(T) -> u64,
    width: Memo<f32>,
    gap: f32,
    viewport: ElementRef,
    scroll_x: Signal<f32>,
    drag: Signal<Option<Gesture>>,
    serial: Signal<u64>,
    suppress_press: Signal<Option<u64>>,
}

impl<T: Copy + 'static> TabOrder<T> {
    pub(crate) fn new(tabs: Signal<Vec<T>>, id: fn(T) -> u64, width: Memo<f32>, gap: f32) -> Self {
        Self {
            tabs,
            id,
            width,
            gap,
            viewport: element_ref(),
            scroll_x: signal(0.0),
            drag: signal(None),
            serial: signal(0),
            suppress_press: signal(None),
        }
    }

    pub(crate) fn viewport(self, view: Scroll) -> Scroll {
        view.element_ref(&self.viewport)
            .on_scroll(move |event: &ScrollEvent| self.scroll_x.set(event.offset.x.0.max(0.0)))
    }

    pub(crate) fn dragging(self, id: u64) -> bool {
        self.drag
            .with(|drag| drag.is_some_and(|drag| drag.source == id))
    }

    pub(crate) fn allows_press(self, id: u64) -> bool {
        self.suppress_press.get_untracked() != Some(id)
    }

    pub(crate) fn handle(self, view: View, id: u64) -> View {
        let pointer = signal(false);
        view.on_press_down(move || self.suppress_press.set(None))
            .on_touch(move |event: &TouchEvent| {
                if event.phase == TouchPhase::Start {
                    pointer.set(event.points.iter().any(|point| {
                        point.changed
                            && matches!(point.pointer_type, PointerType::Mouse | PointerType::Pen)
                    }));
                    self.suppress_press.set(None);
                }
            })
            // A platform horizontal pan marks its view touch-action: pan-y on
            // Web even if rejected. Let a finger scroll the rail normally.
            .claim_touches(TouchClaim::on_move().ask(move |request: &ClaimRequest| {
                let delta = request.event.gesture.delta;
                if pointer.get_untracked() && delta.x.0.abs() >= 6.0 && delta.y.0.abs() < 18.0 {
                    self.begin(id, request);
                }
            }))
            .on_responder_move(move |event: &ResponderEvent| self.pointer(id, event.page, false))
            .on_responder_release(move |event: &ResponderEvent| self.pointer(id, event.page, true))
            .on_responder_terminate(move |_: &ResponderEvent| {
                if self
                    .drag
                    .with_untracked(|drag| drag.is_some_and(|drag| drag.source == id))
                {
                    self.drag.set(None);
                }
            })
            .capture_keys(KeyCapture::keys(
                ["alt+shift+left", "alt+shift+right"]
                    .into_iter()
                    .filter_map(|key| Keystroke::parse_with(key, false).ok()),
            ))
            .on_key_down(move |event: &KeyEvent| {
                if event.default_prevented && event.modifiers.alt && event.modifiers.shift {
                    match event.key.as_str() {
                        "ArrowLeft" => self.step(id, false),
                        "ArrowRight" => self.step(id, true),
                        _ => {}
                    }
                }
            })
    }

    pub(crate) fn insertion(self) -> Memo<Option<Insertion>> {
        computed(move || self.drag.get().and_then(|drag| self.marker(drag)))
    }

    fn begin(self, source: u64, request: &ClaimRequest) {
        if request.event.gesture.active_touches != 1
            || self.tabs.with_untracked(|tabs| tabs.len() < 2)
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

    fn marker(self, drag: Gesture) -> Option<Insertion> {
        let viewport = drag.viewport?;
        let x = drag.pointer.x.0 - viewport.origin.x.0;
        let y = drag.pointer.y.0 - viewport.origin.y.0;
        if !(0.0..viewport.size.width.0).contains(&x) || !(0.0..viewport.size.height.0).contains(&y)
        {
            return None;
        }
        let (index, after) = hit(x + self.scroll_x.get(), self.width.get(), self.gap)?;
        self.tabs.with(|tabs| {
            let id = (self.id)(*tabs.get(index)?);
            (id != drag.source).then_some(Insertion { id, after })
        })
    }

    fn commit(self, drag: Gesture) {
        self.drag.set(None);
        if let Some(target) = self.marker(drag) {
            self.reorder(drag.source, target.id, target.after);
        }
    }

    fn step(self, source: u64, after: bool) {
        let other = self.tabs.with_untracked(|tabs| {
            let at = tabs
                .iter()
                .copied()
                .position(|tab| (self.id)(tab) == source)?;
            let index = if after { at + 1 } else { at.checked_sub(1)? };
            tabs.get(index).copied().map(self.id)
        });
        if let Some(other) = other {
            self.reorder(source, other, after);
        }
    }

    fn reorder(self, source: u64, target: u64, after: bool) {
        let positions = self.tabs.with_untracked(|tabs| {
            let from = tabs
                .iter()
                .copied()
                .position(|tab| (self.id)(tab) == source)?;
            let target = tabs
                .iter()
                .copied()
                .position(|tab| (self.id)(tab) == target)?;
            reorder_index(from, target, after).map(|to| (from, to))
        });
        if let Some((from, to)) = positions {
            self.tabs.update(|tabs| {
                let tab = tabs.remove(from);
                tabs.insert(to, tab);
            });
        }
    }
}

pub(crate) fn marker(
    insertion: Memo<Option<Insertion>>,
    id: u64,
    palette: Palette,
    test_id: &'static str,
) -> impl IntoElement {
    dynamic(move || {
        insertion
            .get()
            .filter(|target| target.id == id)
            .map(|target| {
                view()
                    .absolute()
                    .top(px(3.0))
                    .bottom(px(3.0))
                    .w(px(2.0))
                    .rounded(px(1.0))
                    .bg(rgb(palette.accent))
                    .pointer_events(PointerEvents::None)
                    .test_id(test_id)
                    .when(target.after, |style| style.right_0())
                    .when(!target.after, |style| style.left_0())
            })
    })
}

fn hit(content_x: f32, width: f32, gap: f32) -> Option<(usize, bool)> {
    if !content_x.is_finite() || content_x < 0.0 {
        return None;
    }
    let stride = width + gap;
    let index = (content_x / stride).floor() as usize;
    Some((index, content_x - index as f32 * stride >= width / 2.0))
}

fn reorder_index(from: usize, target: usize, after: bool) -> Option<usize> {
    if from == target {
        return None;
    }
    let to = target + usize::from(after) - usize::from(from < target);
    (to != from).then_some(to)
}

#[cfg(test)]
mod tests {
    use super::{hit, reorder_index};

    #[test]
    fn midpoint_places_left_and_right_sides_on_stable_targets() {
        assert_eq!(hit(-1.0, 150.0, 4.0), None);
        assert_eq!(hit(0.0, 150.0, 4.0), Some((0, false)));
        assert_eq!(hit(74.0, 150.0, 4.0), Some((0, false)));
        assert_eq!(hit(75.0, 150.0, 4.0), Some((0, true)));
        assert_eq!(hit(150.0, 150.0, 4.0), Some((0, true)));
        assert_eq!(hit(154.0, 150.0, 4.0), Some((1, false)));
        assert_eq!(hit(383.0, 150.0, 4.0), Some((2, true)));
        assert_eq!(hit(151.0, 150.0, 1.0), Some((1, false)));
    }

    #[test]
    fn places_on_the_requested_side_without_removing_the_wrong_tab() {
        assert_eq!(reorder_index(0, 3, false), Some(2));
        assert_eq!(reorder_index(0, 3, true), Some(3));
        assert_eq!(reorder_index(3, 0, false), Some(0));
        assert_eq!(reorder_index(3, 0, true), Some(1));
        assert_eq!(reorder_index(1, 1, true), None);
        assert_eq!(reorder_index(1, 2, false), None);
        assert_eq!(reorder_index(2, 1, true), None);
    }
}
