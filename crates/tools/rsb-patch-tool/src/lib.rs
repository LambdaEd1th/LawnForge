#[cfg(feature = "dioxus-ui")]
mod app;
#[cfg(feature = "dioxus-ui")]
mod platform;
pub mod processing;

#[cfg(feature = "dioxus-ui")]
use dioxus::prelude::*;
#[cfg(feature = "dioxus-ui")]
use toolkit_ui::ToolSurface;

#[cfg(feature = "dioxus-ui")]
pub use app::RsbPatchPage;

#[cfg(all(target_arch = "wasm32", feature = "dioxus-ui"))]
pub(crate) const RSB_PATCH_ASSETS: Asset = asset!("/assets/rsb-patch", AssetOptions::folder());

/// Mount the RSBPatch workspace inside the shared Toolkit shell.
#[component]
#[cfg(feature = "dioxus-ui")]
pub fn RsbPatchTool() -> Element {
    rsx! {
        ToolSurface { namespace: "rsb-patch",
            RsbPatchPage {}
        }
    }
}
