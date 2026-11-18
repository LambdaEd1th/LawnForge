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
pub use app::CompiledTextPage;

#[cfg(all(target_arch = "wasm32", feature = "dioxus-ui"))]
pub(crate) const COMPILED_TEXT_ASSETS: Asset =
    asset!("/assets/compiled-text", AssetOptions::folder());

/// Mount the Compiled Text editor inside the shared Toolkit shell.
#[cfg(feature = "dioxus-ui")]
#[component]
pub fn CompiledTextTool() -> Element {
    rsx! {
        ToolSurface { namespace: "compiled-text",
            CompiledTextPage {}
        }
    }
}
