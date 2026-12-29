//! A spatial click count can continue across a search, navigation or recycled
//! virtual row. Require both presses on the same entry before opening it.
use std::time::Duration;

use nsh_core::{element::PressEvent, time::Instant};

#[derive(Clone, Copy, PartialEq)]
struct Press {
    count: u32,
    when: Instant,
    x: f32,
    y: f32,
}

#[derive(Clone, PartialEq)]
pub(crate) struct Clicks<K> {
    pending: Option<(K, Press)>,
    previous: Option<(K, Press)>,
}

impl<K> Default for Clicks<K> {
    fn default() -> Self {
        Self {
            pending: None,
            previous: None,
        }
    }
}

impl<K: PartialEq> Clicks<K> {
    pub fn begin(&mut self, target: K, event: &PressEvent) {
        self.begin_at(
            target,
            Press {
                count: event.clicks,
                when: nsh_core::time::now(),
                x: event.page_position.x.0,
                y: event.page_position.y.0,
            },
        );
    }

    fn begin_at(&mut self, target: K, press: Press) {
        // Do not pair a completed click across an intervening cancelled press.
        if self.pending.replace((target, press)).is_some() {
            self.previous = None;
        }
    }

    pub fn press(&mut self, target: &K, count: u32) -> bool {
        self.finish(target, count, rollover_limits)
    }

    fn finish(
        &mut self,
        target: &K,
        count: u32,
        rollover: impl FnOnce() -> Option<(Duration, f32)>,
    ) -> bool {
        let previous = self.previous.take();
        let Some((row, press)) = self
            .pending
            .take()
            .filter(|(row, press)| row == target && press.count == count)
        else {
            return false;
        };
        let activate = previous.is_some_and(|(row, before)| {
            row == *target
                && ((count > 1 && before.count == count - 1)
                    // A spatial sequence can cross a virtual row replacement
                    // (e.g. RSG opens and the folder appears under the pointer).
                    // NSH Web/GTK wrap 3 -> 1, so use down time and positions
                    // to distinguish a wrap from the first click of a new pair.
                    || (before.count == 3
                        && count == 1
                        && rollover().is_some_and(|(interval, distance)| {
                            press.when.saturating_duration_since(before.when) <= interval
                                && (press.x - before.x).abs() <= distance
                                && (press.y - before.y).abs() <= distance
                        })))
        });
        self.previous = (!activate).then_some((row, press));
        activate
    }
}

#[cfg(target_arch = "wasm32")]
fn rollover_limits() -> Option<(Duration, f32)> {
    Some((Duration::from_millis(500), 5.0))
}

#[cfg(target_os = "linux")]
fn rollover_limits() -> Option<(Duration, f32)> {
    let settings = nsh_platform_linux::gtk4::Settings::default();
    let millis = settings.as_ref().map_or(400, |s| s.gtk_double_click_time());
    let points = settings
        .as_ref()
        .map_or(5, |s| s.gtk_double_click_distance());
    Some((Duration::from_millis(millis.max(0) as u64), points as f32))
}

#[cfg(not(any(target_arch = "wasm32", target_os = "linux")))]
fn rollover_limits() -> Option<(Duration, f32)> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reused_row_does_not_inherit_the_previous_target_double_click() {
        let mut clicks = Clicks::default();
        let now = nsh_core::time::now();
        let mut click = |index, count| {
            let target = index;
            clicks.begin_at(
                target,
                Press {
                    count,
                    when: now,
                    x: 20.0,
                    y: 50.0,
                },
            );
            clicks.finish(&target, count, || None)
        };
        assert!(!click(1, 1));
        assert!(!click(2, 2));
        assert!(click(2, 3));
        assert!(!click(2, 4));
    }

    #[test]
    fn rollover_matches_only_a_quick_nearby_second_press_on_the_same_target() {
        let now = nsh_core::time::now();
        let row = "data";
        let different = "other";
        let limits = || Some((Duration::from_millis(500), 5.0));
        for (target, millis, x, expected) in [
            (&row, 500, 25.0, true),
            (&row, 501, 25.0, false),
            (&row, 10, 26.0, false),
            (&different, 10, 20.0, false),
        ] {
            let mut clicks = Clicks::default();
            clicks.begin_at(
                row,
                Press {
                    count: 3,
                    when: now,
                    x: 20.0,
                    y: 50.0,
                },
            );
            assert!(!clicks.finish(&row, 3, limits));
            clicks.begin_at(
                *target,
                Press {
                    count: 1,
                    when: now + Duration::from_millis(millis),
                    x,
                    y: 50.0,
                },
            );
            assert_eq!(clicks.finish(target, 1, limits), expected);
        }
    }
}
