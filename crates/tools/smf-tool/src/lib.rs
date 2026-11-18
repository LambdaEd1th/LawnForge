#[cfg(feature = "dioxus-ui")]
mod app;
pub mod model;
#[cfg(feature = "dioxus-ui")]
mod platform;
pub mod processing;

#[cfg(feature = "dioxus-ui")]
use dioxus::prelude::*;
#[cfg(feature = "dioxus-ui")]
use toolkit_ui::ToolSurface;

#[cfg(feature = "dioxus-ui")]
pub use app::SmfPage;

#[cfg(all(target_arch = "wasm32", feature = "dioxus-ui"))]
pub(crate) const SMF_ASSETS: Asset = asset!("/assets/smf", AssetOptions::folder());

/// Mount the SMF compressor inside the shared Toolkit shell.
#[cfg(feature = "dioxus-ui")]
#[component]
pub fn SmfTool() -> Element {
    rsx! {
        ToolSurface { namespace: "smf",
            SmfPage {}
        }
    }
}
