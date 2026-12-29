//! Transport shared by the tool services. Each tool owns its pool or Worker
//! connection, including when to release it and how to handle cancellation.
#[cfg(not(target_arch = "wasm32"))]
mod native;
#[cfg(not(target_arch = "wasm32"))]
pub use native::WorkerPool;

#[cfg(target_arch = "wasm32")]
mod web;
#[cfg(target_arch = "wasm32")]
pub use web::{Connection, WorkerClient, js_error_string, module_worker, response};
