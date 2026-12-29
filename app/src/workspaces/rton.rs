//! RTON editor pages, document sessions and background processing.
mod find_bar;
mod hex;
mod hex_state;
mod page;
#[cfg(not(target_arch = "wasm32"))]
mod processing;
#[cfg(target_arch = "wasm32")]
use rton_tool::web as processing;
mod splitter;
mod workspace;

pub(crate) use hex::hex_preview;
use nsh_core::prelude::{Signal, window};
pub(crate) use page::rton_page;
pub(crate) use workspace::RtonWorkspace;

const MONO_FONT_FAMILY: &str = concat!(
    "ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, ",
    "\"Liberation Mono\", \"Courier New\", monospace",
);

// At this width two fields fit beside their connected icon actions.
const INLINE_WIDTH: f32 = 460.0;

fn short_window() -> bool {
    window().height.0 < 460.0
}

fn remember_width(width: Signal<f32>, next: f32) {
    if next.is_finite() && next > 0.0 && (next - width.get_untracked()).abs() >= 0.5 {
        width.set(next);
    }
}
