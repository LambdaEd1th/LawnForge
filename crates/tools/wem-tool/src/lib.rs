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
pub use app::WemAudioPage;

/// An audio file supplied by another Toolkit workspace for opening in WEM Audio.
#[derive(Clone, Debug)]
#[cfg(feature = "dioxus-ui")]
pub struct WemOpenRequest {
    id: u64,
    name: String,
    bytes: Arc<[u8]>,
}

#[cfg(feature = "dioxus-ui")]
impl WemOpenRequest {
    pub fn new(id: u64, name: impl Into<String>, bytes: Arc<[u8]>) -> Self {
        Self {
            id,
            name: name.into(),
            bytes,
        }
    }
}

#[cfg(feature = "dioxus-ui")]
impl PartialEq for WemOpenRequest {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

#[cfg(all(target_arch = "wasm32", feature = "dioxus-ui"))]
pub(crate) const WEM_ASSETS: Asset = asset!("/assets/wem", AssetOptions::folder());

/// Mount the WEM converter and player inside the Toolkit shell.
#[cfg(feature = "dioxus-ui")]
#[component]
pub fn WemTool(
    open_request: Option<WemOpenRequest>,
    #[props(default = true)] active: bool,
) -> Element {
    use_effect(use_reactive(&active, move |active| {
        if !active {
            document::eval(
                "document.querySelectorAll('[data-tool=\"wem\"] audio').forEach((audio) => audio.pause()); \
                 window.wemPlayer?.suspend?.();",
            );
        }
    }));

    rsx! {
        ToolSurface { namespace: "wem",
            WemAudioPage { open_request }
        }
    }
}
