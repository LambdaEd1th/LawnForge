//! Shared PAK and DZip workspace. Format-specific readers and writers stay in
//! their own crates; this owns the archive browser and document lifecycle.

mod entries;
mod forms;
mod io;
mod model;
mod page;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
mod workspace;

pub(crate) use model::Kind;
pub(crate) use page::page;
pub(crate) use workspace::Workspace;
