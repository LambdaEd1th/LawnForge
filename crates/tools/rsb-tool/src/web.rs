//! Browser file access, resource jobs and streamed ZIP output.
#[cfg(target_arch = "wasm32")]
pub mod catalog;
#[cfg(target_arch = "wasm32")]
pub mod file;
#[cfg(target_arch = "wasm32")]
pub mod resource_edit;
#[cfg(target_arch = "wasm32")]
pub mod zip;
pub mod zip_plan;
