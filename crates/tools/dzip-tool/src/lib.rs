#[cfg(feature = "dioxus-ui")]
mod app;
pub mod model;
#[cfg(feature = "dioxus-ui")]
mod platform;
pub mod processing;
mod service;

#[cfg(feature = "dioxus-ui")]
use dioxus::prelude::*;
#[cfg(feature = "dioxus-ui")]
use toolkit_ui::ToolSurface;

#[cfg(feature = "dioxus-ui")]
pub use app::DzipArchivePage;
pub use service::normalize_archive_name;

/// Mount the DZip archive workspace inside the shared Toolkit shell.
#[cfg(feature = "dioxus-ui")]
#[component]
pub fn DzipTool(#[props(default = true)] active: bool) -> Element {
    let _keep_workspace_mounted = active;
    rsx! {
        ToolSurface { namespace: "dzip",
            DzipArchivePage {}
        }
    }
}
