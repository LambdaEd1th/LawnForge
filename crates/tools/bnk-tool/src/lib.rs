#[cfg(feature = "dioxus-ui")]
mod app;
pub mod model;
#[cfg(feature = "dioxus-ui")]
mod platform;
pub mod processing;

#[cfg(feature = "dioxus-ui")]
use dioxus::prelude::*;
#[cfg(feature = "dioxus-ui")]
use std::sync::Arc;
#[cfg(feature = "dioxus-ui")]
use toolkit_ui::ToolSurface;

#[cfg(feature = "dioxus-ui")]
pub use app::BnkArchivePage;

#[cfg(feature = "dioxus-ui")]
#[derive(Clone, Debug)]
pub struct BnkWemOpenRequest {
    pub name: String,
    pub bytes: Arc<[u8]>,
}

/// Mount the experimental Wwise SoundBank browser inside the Toolkit shell.
#[cfg(feature = "dioxus-ui")]
#[component]
pub fn BnkTool(
    on_open_wem: Option<EventHandler<BnkWemOpenRequest>>,
    #[props(default = true)] active: bool,
) -> Element {
    let _keep_workspace_mounted = active;

    rsx! {
        ToolSurface { namespace: "bnk",
            BnkArchivePage { on_open_wem }
        }
    }
}
