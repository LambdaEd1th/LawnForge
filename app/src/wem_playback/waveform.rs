//! Drive the meter on display frames, never on transport progress notifications.
use std::time::Duration;

use nsh_core::{prelude::*, time::Instant};

use super::{BARS, Playback, spectrum::History};

pub(super) const SAMPLE_PERIOD: Duration = Duration::from_millis(30);

impl Playback {
    pub fn waveform_levels(self) -> Signal<[f32; BARS]> {
        let idle = idle_levels();
        let levels = signal(idle);
        // Reading an AnalyserNode advances its smoothing state. A seek must
        // cancel a pending window, but a time label update must not sample it.
        let session = computed(move || {
            let playing = self.state.with(|s| s.playing && !s.ended && !s.buffering);
            playing.then(|| self.seek_revision.get())
        });
        effect(move || {
            let revision = session.get();
            let mut shown = levels.get_untracked();
            if revision.is_none() && shown == idle {
                return;
            }

            let task = spawn(async move {
                let mut history = History::default();
                let mut previous = None;
                loop {
                    let at = next_frame().await;
                    let live = if revision.is_some() {
                        if previous.is_some_and(|last| at.duration_since(last) < SAMPLE_PERIOD) {
                            continue;
                        }
                        previous = Some(at);
                        self.sample(at, &mut history).await
                    } else {
                        None
                    };
                    if session.get_untracked() != revision {
                        break;
                    }
                    let next = smooth(shown, live, idle);
                    if shown != next {
                        levels.set(next);
                        shown = next;
                    }
                    if live.is_none() && shown == idle {
                        break;
                    }
                }
            });
            cleanup(move || task.cancel());
        });
        levels
    }

    async fn sample(self, frame: Instant, history: &mut History) -> Option<[f32; BARS]> {
        #[cfg(target_arch = "wasm32")]
        let position = {
            let _ = frame;
            if let Some(bands) = self.engine.with(|slot| slot.as_ref()?.player.analyser()) {
                return Some(bands);
            }
            self.engine
                .with(|slot| slot.as_ref().map(|engine| engine.player.position()))?
        };
        #[cfg(not(target_arch = "wasm32"))]
        let position = self.state.with_untracked(|state| {
            self.spectrum_clock
                .with(|clock| clock.position(frame, self.rate.get_untracked(), state))
        });

        let source = self
            .engine
            .with(|slot| slot.as_ref()?.source.waveform.clone())?;
        Some(history.update(source.at(position).await?))
    }
}

fn idle_levels() -> [f32; BARS] {
    std::array::from_fn(|index| {
        let index = index as f32;
        0.075 + ((index * 0.72).sin() * 0.035 + (index * 0.23 + 1.4).sin() * 0.025).abs()
    })
}

// Dioxus applies exactly one attack/release step per reading and eases
// toward idle on every paused frame. Never multiply a transient by the
// amount of time the renderer spent away from the screen.
fn smooth(shown: [f32; BARS], live: Option<[f32; BARS]>, idle: [f32; BARS]) -> [f32; BARS] {
    std::array::from_fn(|index| {
        let current = shown[index];
        if let Some(target) = live
            .as_ref()
            .map(|bars| bars[index])
            .filter(|v| v.is_finite())
        {
            let target = target.clamp(0.045, 1.0);
            current + (target - current) * if target > current { 0.58 } else { 0.20 }
        } else {
            let next = current + (idle[index] - current) * 0.16;
            if (next - idle[index]).abs() <= 0.004 {
                idle[index]
            } else {
                next
            }
        }
    })
}

#[test]
fn wem_waveform_attack_release_and_idle() {
    let idle = idle_levels();
    let rise = smooth([0.2; BARS], Some([0.7; BARS]), idle);
    let fall = smooth([0.7; BARS], Some([0.2; BARS]), idle);
    assert!((rise[0] - 0.49).abs() < f32::EPSILON);
    assert!((fall[0] - 0.60).abs() < f32::EPSILON);
    let settled = (0..40).fold(rise, |levels, _| smooth(levels, None, idle));
    assert_eq!(settled, idle);
    assert_eq!(smooth(idle, None, idle), idle);
}
