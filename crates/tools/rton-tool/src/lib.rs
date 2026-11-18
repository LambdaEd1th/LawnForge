#[cfg(feature = "dioxus-ui")]
mod app_actions;
#[cfg(feature = "dioxus-ui")]
mod app_constants;
#[cfg(feature = "dioxus-ui")]
mod app_i18n;
#[cfg(all(test, feature = "dioxus-ui"))]
mod app_sample;
#[cfg(feature = "dioxus-ui")]
mod app_view;
#[cfg(feature = "dioxus-ui")]
mod application;
#[cfg(feature = "dioxus-ui")]
mod batch_export_runner;
#[cfg(feature = "dioxus-ui")]
mod components;
#[cfg(feature = "dioxus-ui")]
mod domain;
#[cfg(feature = "dioxus-ui")]
mod file_import;
pub mod file_paths;
#[cfg(feature = "dioxus-ui")]
pub mod i18n;
#[cfg(feature = "dioxus-ui")]
mod platform;
#[cfg(all(test, feature = "dioxus-ui"))]
mod tests;

#[cfg(feature = "dioxus-ui")]
use dioxus::prelude::*;
use std::sync::Arc;
#[cfg(feature = "dioxus-ui")]
use toolkit_ui::{Appearance, ToolSurface, use_appearance};

#[cfg(feature = "dioxus-ui")]
static LOG_INIT: std::sync::Once = std::sync::Once::new();

#[cfg(feature = "dioxus-ui")]
use domain::ThemePreference;

/// A file supplied by another Toolkit workspace for opening in RTON Editor.
#[derive(Clone, Debug)]
pub struct RtonOpenRequest {
    id: u64,
    name: String,
    bytes: Arc<[u8]>,
}

impl RtonOpenRequest {
    pub fn new(id: u64, name: impl Into<String>, bytes: Arc<[u8]>) -> Self {
        Self {
            id,
            name: name.into(),
            bytes,
        }
    }

    pub fn into_file(self) -> (String, Arc<[u8]>) {
        (self.name, self.bytes)
    }
}

impl PartialEq for RtonOpenRequest {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

#[cfg(feature = "dioxus-ui")]
fn rton_theme(appearance: Appearance) -> ThemePreference {
    match appearance {
        Appearance::System => ThemePreference::System,
        Appearance::Light => ThemePreference::Light,
        Appearance::Dark => ThemePreference::Dark,
    }
}

/// Mount the RTON editor inside the Toolkit shell.
#[cfg(feature = "dioxus-ui")]
#[component]
pub fn RtonTool(
    open_request: Option<RtonOpenRequest>,
    #[props(default = true)] active: bool,
    #[props(default)] locale_code: Option<String>,
) -> Element {
    use_hook(|| {
        LOG_INIT.call_once(|| {
            #[cfg(target_arch = "wasm32")]
            platform::log_buffer::init_wasm(log::LevelFilter::Debug);

            #[cfg(not(target_arch = "wasm32"))]
            platform::log_buffer::init_silent(log::LevelFilter::Debug);
        });
    });
    let appearance = use_appearance().preference();
    rsx! {
        ToolSurface { namespace: "rton",
            app_view::App {
                theme: rton_theme(appearance),
                locale_code,
                open_request,
                active,
            }
        }
    }
}
