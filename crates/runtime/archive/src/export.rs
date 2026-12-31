//! Shared export policy and same-directory replacement for native output files.

/// Per-ZIP cap for browser downloads and PAM companion images. Native desktop
/// exports stream to disk and are not limited by this value.
pub const MAX_EXPORT_BYTES: usize = 512 * 1024 * 1024;

/// Count the uncompressed input, including any entries queued for this part.
pub fn exceeds_limit(used: usize, next: usize) -> bool {
    used.saturating_add(next) > MAX_EXPORT_BYTES
}

mod entries;
pub use entries::Entries;

#[cfg(not(target_arch = "wasm32"))]
mod directory;
#[cfg(not(target_arch = "wasm32"))]
pub use directory::{Directory, DirectoryError, DirectoryLinks, ExistingFile};

/// Normalize a suggested export name before resolving a destination.
pub fn safe_path(path: &str, fallback: &str) -> String {
    let parts = path
        .split(['/', '\\'])
        .filter(|part| !part.is_empty() && *part != "." && *part != "..")
        .map(|part| {
            part.chars()
                .map(|ch| {
                    if ch.is_control() || ":*?\"<>|".contains(ch) {
                        '_'
                    } else {
                        ch
                    }
                })
                .collect::<String>()
        })
        .collect::<Vec<_>>();
    if parts.is_empty() {
        if fallback.is_empty() {
            "resource.bin".into()
        } else {
            safe_path(fallback, "")
        }
    } else {
        parts.join("/")
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod native;
#[cfg(not(target_arch = "wasm32"))]
pub use native::{document_target, write_atomic, write_verified};
