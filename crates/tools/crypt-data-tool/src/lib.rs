#[cfg(feature = "dioxus-ui")]
mod app;
pub mod model;
pub mod platform;
mod processing;

#[cfg(feature = "dioxus-ui")]
use dioxus::prelude::*;
#[cfg(feature = "dioxus-ui")]
use toolkit_ui::ToolSurface;

#[cfg(feature = "dioxus-ui")]
pub use app::CryptDataPage;

/// Mount the Crypt-Data converter inside the shared Toolkit shell.
#[cfg(feature = "dioxus-ui")]
#[component]
pub fn CryptDataTool() -> Element {
    rsx! {
        ToolSurface { namespace: "crypt-data",
            CryptDataPage {}
        }
    }
}
