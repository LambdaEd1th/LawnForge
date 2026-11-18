//! PAM workspace state used by the Toolkit editor.
mod editing;
mod preferences;
mod workspace;

pub use editing::active_sprite_mut;
pub use preferences::{Locale, Preferences, Theme};
pub use workspace::{EditorTab, FrameRange, sprite_for_document};
