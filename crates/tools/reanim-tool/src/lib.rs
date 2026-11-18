#[cfg(feature = "dioxus-ui")]
mod app;
pub mod model;
#[cfg(feature = "dioxus-ui")]
mod platform;

#[cfg(feature = "dioxus-ui")]
use dioxus::prelude::*;
#[cfg(feature = "dioxus-ui")]
use toolkit_ui::ToolSurface;

#[cfg(feature = "dioxus-ui")]
pub use app::ReanimPage;

/// Mount the REANIM editor inside the shared Toolkit shell.
#[cfg(feature = "dioxus-ui")]
#[component]
pub fn ReanimTool() -> Element {
    rsx! {
        ToolSurface { namespace: "reanim",
            ReanimPage {}
        }
    }
}
