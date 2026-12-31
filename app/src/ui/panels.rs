//! Workspaces share the same bounded, keyboard-accessible dividers. A
//! narrower window may constrain a panel without overwriting its preference.
use nsh_core::{AccessibilityActionDef, AccessibilityValue, keymap::Keystroke, prelude::*};

use super::{Palette, studio};
use crate::preferences::{self, Preference};

pub(crate) const HANDLE: f32 = 12.0;
const STEP: f32 = 16.0;
pub(crate) const DETAILS: &str = "M4 5h16v14H4ZM15 5v14M7 9h5m-5 4h3";

#[derive(Clone, Copy)]
pub(crate) struct Panel {
    pref: Preference,
    preferred: Signal<Option<f32>>,
    min: f32,
    max: f32,
}

fn parse_width(value: &str) -> Option<f32> {
    value
        .trim()
        .parse::<u16>()
        .ok()
        .filter(|n| *n > 0)
        .map(f32::from)
}

impl Panel {
    pub fn new(path: &'static str, min: f32, max: f32) -> Self {
        let pref = Preference::PanelWidth(path);
        let value = preferences::read_with(pref, parse_width);
        Self {
            pref,
            preferred: signal(value),
            min,
            max,
        }
    }

    pub fn request(self, automatic: f32) -> Request {
        Request {
            min: self.min,
            max: self.max,
            width: self.preferred.get().unwrap_or(automatic.round()),
        }
    }

    fn commit(self) {
        let value = self
            .preferred
            .get_untracked()
            .map_or_else(|| "auto".to_owned(), |w| w.to_string());
        preferences::save(self.pref, &value);
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Request {
    min: f32,
    max: f32,
    width: f32,
}

#[derive(Clone, Copy, Default, Debug, PartialEq)]
struct Span {
    width: f32,
    max: f32,
    // Space reserved in the row, including the handle. A departing dock
    // keeps its contents at full width while its visible slot shrinks.
    space: f32,
}

impl Span {
    fn between(self, other: Self, t: f32) -> Self {
        let mix = |a: f32, b: f32| (a + (b - a) * t).round();
        let space = mix(self.space, other.space);
        if self.width == 0.0 {
            return Self { space, ..other };
        }
        if other.width == 0.0 {
            return Self { space, ..self };
        }
        Self {
            width: mix(self.width, other.width),
            max: mix(self.max, other.max),
            space,
        }
    }
}

fn fit(available: f32, center: f32, left: Option<Request>, right: Option<Request>) -> (Span, Span) {
    let handles = u8::from(left.is_some()) + u8::from(right.is_some());
    let budget = (available - center - f32::from(handles) * HANDLE).floor();
    let allocate = |request: Option<Request>, remaining: f32| {
        request.map_or(Span::default(), |r| {
            let max = remaining.clamp(r.min, r.max);
            let width = r.width.clamp(r.min, max);
            Span {
                width,
                max,
                space: width + HANDLE,
            }
        })
    };
    let mut end = allocate(right, budget - left.map_or(0.0, |r| r.min));
    let start = allocate(left, budget - end.width);
    if let Some(r) = right {
        end.max = (budget - start.width).clamp(r.min, r.max);
    }
    (start, end)
}

/// A desktop drawer can cross a dock breakpoint in a single slide. Fit both
/// resting layouts, then share the drawer's progress instead of starting
/// another animation or collapsing a panel halfway through the transition.
#[derive(Clone, Copy)]
pub(crate) struct Frame {
    pub width: Memo<f32>,
    inset: Memo<f32>,
    travel: f32,
}

impl Frame {
    pub fn new(width: Memo<f32>, inset: Memo<f32>, travel: f32) -> Self {
        Self {
            width,
            inset,
            travel,
        }
    }

    pub fn with_width(self, width: Memo<f32>) -> Self {
        Self { width, ..self }
    }

    pub fn padded(self, inset: impl Fn() -> f32 + 'static) -> Self {
        self.with_width(computed(move || {
            (self.width.get() - 2.0 * inset()).max(0.0)
        }))
    }

    /// Keep a dock mounted until the last visible part has slid out.
    pub fn widest(self) -> f32 {
        self.interpolate(|w| w, |full, _, _| full)
    }

    pub fn reveal(self, visible: impl Fn(f32) -> bool + 'static) -> Memo<f32> {
        computed(move || self.interpolate(|w| f32::from(visible(w)), |a, b, t| a + (b - a) * t))
    }

    fn interpolate<T>(self, measure: impl Fn(f32) -> T, mix: impl Fn(T, T, f32) -> T) -> T {
        let offset = self.inset.get();
        let width = self.width.get();
        if offset <= 0.0 || offset >= self.travel {
            return measure(width);
        }
        let full = width + offset;
        mix(
            measure(full),
            measure(full - self.travel),
            offset / self.travel,
        )
    }

    pub fn layout(
        self,
        center: impl Fn(f32) -> f32 + 'static,
        left: impl Fn(f32) -> Option<Request> + 'static,
        right: impl Fn(f32) -> Option<Request> + 'static,
    ) -> Layout {
        Layout::from_spans(computed(move || {
            self.interpolate(
                |w| fit(w, center(w), left(w), right(w)),
                |(a, b), (c, d), t| (a.between(c, t), b.between(d, t)),
            )
        }))
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Layout {
    left: Memo<Span>,
    right: Memo<Span>,
}

impl Layout {
    /// Only request visible panels. Use a compact layout below the sum
    /// of the minimum widths, including the dividers.
    pub fn responsive(
        available: impl Fn() -> f32 + 'static,
        center: impl Fn() -> f32 + 'static,
        left: impl Fn() -> Option<Request> + 'static,
        right: impl Fn() -> Option<Request> + 'static,
    ) -> Self {
        Self::from_spans(computed(move || {
            fit(available(), center(), left(), right())
        }))
    }

    fn from_spans(spans: Memo<(Span, Span)>) -> Self {
        Self {
            left: computed(move || spans.get().0),
            right: computed(move || spans.get().1),
        }
    }

    pub fn left(self, panel: Panel) -> Splitter {
        Splitter {
            panel,
            direction: 1.0,
            span: self.left,
        }
    }

    pub fn right(self, panel: Panel) -> Splitter {
        Splitter {
            panel,
            direction: -1.0,
            span: self.right,
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Splitter {
    panel: Panel,
    direction: f32,
    span: Memo<Span>,
}

impl Splitter {
    pub fn width(self) -> f32 {
        self.span.get().width
    }

    pub fn space(self) -> f32 {
        self.span.get().space
    }

    pub fn dock(self, body: impl IntoElement) -> View {
        view()
            .flex_row()
            .flex_shrink_0()
            .min_h(px(0.0))
            .min_w(px(0.0))
            .w(move || px((self.space() - HANDLE).max(0.0)))
            .when(self.direction > 0.0, |s| s.justify_end())
            .style_when(move || self.width() == 0.0, |s| s.hidden())
            .style_when(
                move || self.space() < self.width() + HANDLE,
                |s| s.overflow_hidden(),
            )
            .child(
                view()
                    .w(move || px(self.width()))
                    .flex_shrink_0()
                    .min_h(px(0.0))
                    .child(body),
            )
    }

    pub fn divider(self, p: Palette, id: &'static str) -> View {
        let label = if self.direction > 0.0 {
            nsh_core::t!("desk-resize-left")
        } else {
            nsh_core::t!("desk-resize-right")
        };
        self.handle(p, id, label)
            .style_when(move || self.width() == 0.0, |s| s.hidden())
    }

    fn resize(self, width: f32) {
        let span = self.span.get_untracked();
        if span.max < self.panel.min {
            return;
        }
        let next = width.round().clamp(self.panel.min, span.max);
        if span.width != next {
            self.panel.preferred.set(Some(next));
        }
    }

    pub fn handle(self, p: Palette, id: &'static str, label: impl Into<SharedString>) -> View {
        let drag = signal(None::<f32>);
        let resize = move |event: &ResponderEvent| {
            if let Some(start) = drag.get_untracked() {
                self.resize(start + self.direction * event.gesture.delta.x.0);
            }
        };
        view()
            .test_id(id)
            .role(AccessibilityRole::Adjustable)
            .label(label.into())
            .accessibility_value(move || {
                let span = self.span.get();
                if span.width == 0.0 {
                    return None;
                }
                Some(AccessibilityValue {
                    min: Some(self.panel.min),
                    now: Some(span.width),
                    max: Some(span.max),
                    ..Default::default()
                })
            })
            .accessibility_actions(
                ["increment", "decrement"]
                    .map(|name| AccessibilityActionDef {
                        name: name.into(),
                        label: None,
                    })
                    .to_vec(),
            )
            .on_accessibility_action(move |action: &str| {
                let delta = match action {
                    "increment" => STEP,
                    "decrement" => -STEP,
                    _ => return,
                };
                self.resize(self.span.get_untracked().width + delta);
                self.panel.commit();
            })
            .focusable(true)
            .capture_keys(KeyCapture::keys(
                ["left", "right", "home", "end", "enter"]
                    .into_iter()
                    .filter_map(|key| Keystroke::parse_with(key, false).ok()),
            ))
            .on_key_down(move |event: &KeyEvent| {
                let span = self.span.get_untracked();
                let step = self.direction * STEP;
                match event.key.as_str() {
                    "ArrowLeft" => self.resize(span.width - step),
                    "ArrowRight" => self.resize(span.width + step),
                    "Home" => self.resize(self.panel.min),
                    "End" => self.resize(span.max),
                    "Enter" => self.panel.preferred.set(None),
                    _ => return,
                }
                self.panel.commit();
            })
            .relative()
            .self_stretch()
            .w(move || px(self.space().min(HANDLE)))
            .min_w(px(0.0))
            .min_h(px(0.0))
            .flex_shrink_0()
            .cursor(Cursor::ColResize)
            .select_none()
            .group()
            .items_center()
            .justify_center()
            .rounded_full()
            .focus_visible(move |style| {
                style
                    .inset_ring(px(2.0))
                    .inset_ring_color(rgb(p.accent_text))
            })
            .claim_touches(TouchClaim::on_start().ask(move |request: &ClaimRequest| {
                if request.event.gesture.active_touches == 1 {
                    request.claim();
                }
            }))
            .keep_touches(true)
            .on_responder_grant(move |_: &ResponderEvent| {
                drag.set(Some(self.span.get_untracked().width))
            })
            .on_responder_move(resize)
            .on_responder_release(move |event: &ResponderEvent| {
                resize(event);
                if drag
                    .get_untracked()
                    .is_some_and(|start| start != self.span.get_untracked().width)
                {
                    self.panel.commit();
                }
                drag.set(None);
            })
            .on_responder_terminate(move |_: &ResponderEvent| drag.set(None))
            .child(
                view()
                    .w(px(4.0))
                    .h(px(48.0))
                    .rounded_full()
                    .bg(move || {
                        rgb(if drag.get().is_some() {
                            p.accent
                        } else {
                            p.faint
                        })
                    })
                    .group_hover(move |s| s.bg(rgb(p.accent_text)))
                    .pointer_events(PointerEvents::None),
            )
    }
}

pub(crate) fn toggle(
    p: Palette,
    id: &'static str,
    title: impl Into<SharedString>,
    icon: &'static str,
    flag: Signal<bool>,
) -> View {
    studio::toggle(
        p,
        title,
        icon,
        move || flag.get(),
        move || flag.update(|v| *v = !*v),
    )
    .test_id(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_only_valid_panel_preferences() {
        assert_eq!(parse_width("310\n"), Some(310.0));
        assert_eq!(parse_width("auto"), None);
        for bad in ["", "0", "-1", "inf", "1.2", "99999"] {
            assert_eq!(parse_width(bad), None);
        }
    }

    #[test]
    fn either_side_can_use_the_available_space_after_closing_its_neighbor() {
        let request = Some(Request {
            min: 210.0,
            max: 520.0,
            width: 508.0,
        });
        let (a, b) = fit(1000.0, 400.0, request, request);
        assert_eq!(a.width + b.width + 2.0 * HANDLE, 600.0);
        assert_eq!(a.max, a.width);
        assert_eq!(b.max, b.width);
        for (left, right) in [(request, None), (None, request)] {
            let (a, b) = fit(1000.0, 400.0, left, right);
            assert_eq!(a.width + b.width, 508.0);
            assert_eq!(a.max + b.max, 520.0);
        }
    }

    #[test]
    fn a_departing_dock_releases_its_handle_without_squeezing_the_contents() {
        let dock = Span {
            width: 320.0,
            max: 560.0,
            space: 320.0 + HANDLE,
        };
        let gone = Span::default();
        for step in 1..268 {
            let t = step as f32 / 268.0;
            let leaving = dock.between(gone, t);
            assert_eq!(leaving, gone.between(dock, 1.0 - t));
            assert_eq!(leaving.width, dock.width);
            assert_eq!(leaving.space, (dock.space * (1.0 - t)).round());
        }
    }

    #[test]
    fn a_persistent_dock_resizes_between_its_two_fitted_widths() {
        let info = Some(Request {
            min: 276.0,
            max: 550.0,
            width: 510.0,
        });
        let (_, wide) = fit(1200.0, 428.0, None, info);
        let (_, narrow) = fit(932.0, 428.0, None, info);
        let middle = wide.between(narrow, 0.5);
        assert_eq!(middle.width, (wide.width + narrow.width) / 2.0);
        assert_eq!(middle.space, middle.width + HANDLE);
    }

    #[test]
    fn both_dividers_leave_room_for_the_document() {
        for width in [980.0, 1000.0, 1120.0, 1320.0, 1440.0, 2560.0] {
            for min in [304.0, 220.0] {
                for left in [120.0, 320.0, 560.0] {
                    for right in [120.0, 380.0, 620.0] {
                        let (a, b) = fit(
                            width,
                            360.0,
                            Some(Request {
                                min: 280.0,
                                max: 560.0,
                                width: left,
                            }),
                            Some(Request {
                                min,
                                max: 620.0,
                                width: right,
                            }),
                        );
                        assert!((280.0..=a.max).contains(&a.width));
                        assert!((min..=b.max).contains(&b.width));
                        assert!(width - a.max - b.width - 2.0 * HANDLE >= 360.0);
                        assert!(width - b.max - a.width - 2.0 * HANDLE >= 360.0);
                    }
                }
            }
        }
    }

    #[test]
    fn hidden_panels_take_no_space_and_byte_info_keeps_its_limits() {
        assert_eq!(
            fit(400.0, 360.0, None, None),
            (Span::default(), Span::default())
        );
        for (request, width) in [(0.0, 220.0), (310.0, 310.0), (960.0, 620.0)] {
            let (left, bytes) = fit(
                1420.0,
                360.0,
                None,
                Some(Request {
                    min: 220.0,
                    max: 620.0,
                    width: request,
                }),
            );
            assert_eq!(left.width, 0.0);
            assert_eq!(bytes.width, width);
        }
    }
}
