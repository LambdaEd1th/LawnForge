//! The PAM workspace owns its views, document state, and stage presentation.

#[cfg(target_arch = "wasm32")]
mod export_web;
mod page;
mod stage;
mod workspace;

pub(crate) use page::pam_page;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) use stage::register as register_stage;
pub(crate) use workspace::PamWorkspace;
