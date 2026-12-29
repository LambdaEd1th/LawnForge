//! Host-independent RTON file handling, batch state and Web Worker messaging.
pub mod batch;
pub mod file_paths;
#[cfg(target_arch = "wasm32")]
mod transport;
#[cfg(target_arch = "wasm32")]
pub mod web;
