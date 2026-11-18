#[cfg(feature = "dioxus-ui")]
mod app;
pub mod archive_save;
pub mod domain;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod edit_fixture;
pub mod editing;
pub mod loader;
pub mod manifest_edit;
pub mod platform;
pub mod preview;
pub mod processing;
pub mod resource_actions;
pub mod resource_browser;
pub mod resource_edit;
#[cfg(feature = "dioxus-ui")]
mod resource_editor;
#[cfg(feature = "dioxus-ui")]
mod resource_explorer;
#[cfg(feature = "dioxus-ui")]
mod resource_operations;
pub mod resource_sizes;
pub mod resources;
pub mod view_model;
#[cfg(any(test, feature = "dioxus-ui"))]
mod virtual_scroll;
#[cfg(target_arch = "wasm32")]
pub mod web_file;

#[cfg(feature = "dioxus-ui")]
use dioxus::prelude::*;
use std::sync::Arc;
#[cfg(feature = "dioxus-ui")]
use toolkit_ui::ToolSurface;

#[cfg(feature = "dioxus-ui")]
pub use app::RsbArchivePage;

#[derive(Clone, Debug)]
pub struct RsbRtonOpenRequest {
    pub name: String,
    pub bytes: Arc<[u8]>,
}

#[derive(Clone, Debug)]
pub struct RsbNewtonOpenRequest {
    pub name: String,
    pub bytes: Arc<[u8]>,
}

#[derive(Clone, Debug)]
pub struct RsbWemOpenRequest {
    pub name: String,
    pub bytes: Arc<[u8]>,
}

#[cfg(all(target_arch = "wasm32", feature = "dioxus-ui"))]
pub(crate) const RSB_ASSETS: Asset = asset!("/assets/rsb", AssetOptions::folder());

/// Mount the RSB archive browser inside the Toolkit shell.
#[cfg(feature = "dioxus-ui")]
#[component]
pub fn RsbTool(
    on_open_newton: Option<EventHandler<RsbNewtonOpenRequest>>,
    on_open_rton: Option<EventHandler<RsbRtonOpenRequest>>,
    on_open_wem: Option<EventHandler<RsbWemOpenRequest>>,
) -> Element {
    rsx! {
        ToolSurface { namespace: "rsb",
            RsbArchivePage { on_open_newton, on_open_rton, on_open_wem }
        }
    }
}
