//! Shared PAK and DZip workspace. Format-specific readers and writers stay in
//! their own crates; this owns the archive browser and document lifecycle.

#[cfg(all(test, not(target_arch = "wasm32")))]
mod fixture;
mod forms;
mod io;
mod model;
mod page;
mod workspace;

pub(crate) use model::Kind;
pub(crate) use page::page;
pub(crate) use workspace::Workspace;
