//! Shared export policy and same-directory replacement for native output files.

/// Per-ZIP cap for browser downloads and PAM companion images. Native desktop
/// exports stream to disk and are not limited by this value.
pub const MAX_EXPORT_BYTES: usize = 512 * 1024 * 1024;

#[cfg(not(target_arch = "wasm32"))]
mod native;
#[cfg(not(target_arch = "wasm32"))]
pub use native::{document_target, write_atomic, write_verified};
