#[cfg(feature = "dioxus-ui")]
mod app;
pub mod model;
#[cfg(feature = "dioxus-ui")]
mod platform;

#[cfg(feature = "dioxus-ui")]
use dioxus::prelude::*;
#[cfg(feature = "dioxus-ui")]
use std::sync::Arc;
#[cfg(feature = "dioxus-ui")]
use toolkit_ui::ToolSurface;

#[cfg(feature = "dioxus-ui")]
pub use app::NewtonManifestPage;

/// A NEWTON manifest supplied by another Toolkit workspace.
#[cfg(feature = "dioxus-ui")]
#[derive(Clone, Debug)]
pub struct NewtonOpenRequest {
    id: u64,
    name: String,
    bytes: Arc<[u8]>,
}

#[cfg(feature = "dioxus-ui")]
impl NewtonOpenRequest {
    pub fn new(id: u64, name: impl Into<String>, bytes: Arc<[u8]>) -> Self {
        Self {
            id,
            name: name.into(),
            bytes,
        }
    }
}

#[cfg(feature = "dioxus-ui")]
impl PartialEq for NewtonOpenRequest {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

/// Mount the NEWTON manifest editor inside the Toolkit shell.
#[cfg(feature = "dioxus-ui")]
#[component]
pub fn NewtonTool(
    open_request: Option<NewtonOpenRequest>,
    #[props(default = true)] active: bool,
) -> Element {
    rsx! {
        ToolSurface { namespace: "newton",
            NewtonManifestPage { open_request, active }
        }
    }
}
