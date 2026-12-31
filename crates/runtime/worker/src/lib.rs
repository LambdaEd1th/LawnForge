//! Transport shared by the tool services. Each tool owns its pool or Worker
//! connection, including when to release it and how to handle cancellation.

/// Business errors survive both transports. Only connection and serialization
/// failures arrive as diagnostics without a tool-specific error variant.
#[derive(Debug)]
pub enum TaskError<E> {
    Job(E),
    Transport(String),
}

#[cfg(not(target_arch = "wasm32"))]
mod native;
#[cfg(not(target_arch = "wasm32"))]
pub use native::WorkerPool;

#[cfg(target_arch = "wasm32")]
pub mod assets {
    include!(concat!(env!("OUT_DIR"), "/assets.rs"));
}

#[cfg(target_arch = "wasm32")]
mod web;
#[cfg(target_arch = "wasm32")]
pub use web::{Connection, WorkerClient, dispatch, js_error_string, module_worker, response};
