//! Color-only transitions on the mounted shell surfaces.

use nsh_core::prelude::*;

pub(crate) const CHROME_MS: f32 = 240.0;
pub(crate) const BACKGROUND_MS: f32 = 280.0;

pub(crate) fn ready(appearance: Signal<Appearance>) -> Memo<bool> {
    let ready = signal(false);
    let scheduled = stored(false);
    effect(move || {
        // Startup applies the saved setting after mounting. Do not animate
        // from the host's initial scheme while that override is pending.
        let applied = match appearance.get() {
            Appearance::System => true,
            Appearance::Light => !dark(),
            Appearance::Dark => dark(),
        };
        if applied && !scheduled.replace(true) {
            drop(spawn(async move {
                // Let the resolved color commit and paint with transitions
                // disabled, including when Web batches its style writes.
                next_frame().await;
                next_frame().await;
                ready.set(true);
            }));
        }
    });
    computed(move || ready.get())
}

pub(crate) fn colors<T: Styled>(view: T, duration: f32, ready: Memo<bool>) -> T {
    view.transition_colors()
        .duration(move || {
            if ready.get() && !reduce_motion() {
                duration
            } else {
                0.0
            }
        })
        .ease_bezier(0.25, 0.1, 0.25, 1.0)
}
