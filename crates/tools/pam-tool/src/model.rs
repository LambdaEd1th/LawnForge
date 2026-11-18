//! PAM workspace state shared by the native and legacy UI hosts.
mod editing;
mod preferences;
mod workspace;

pub use editing::active_sprite_mut;
#[cfg(feature = "dioxus-ui")]
pub(crate) use editing::refresh_tab_after_edit;
pub use preferences::{Locale, Preferences, Theme};
pub use workspace::{EditorTab, FrameRange, sprite_for_document};
