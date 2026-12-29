//! RSB editing, resource mapping and preview services for both hosts.
pub mod archive;
pub mod platform;
pub mod preview;
pub mod processing;
pub mod resources;
#[cfg(any(target_arch = "wasm32", test))]
pub mod web;

#[cfg(all(test, not(target_arch = "wasm32")))]
mod edit_fixture;

// Keep the protocol imports stable for the separately built catalog Worker.
#[cfg(target_arch = "wasm32")]
pub use resources::{catalog, manifest_edit};
#[cfg(target_arch = "wasm32")]
pub use web::{resource_edit as web_resource_edit, zip_plan};
