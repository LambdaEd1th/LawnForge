#[cfg(target_arch = "wasm32")]
mod browser_files;
mod crypt_page;
mod home;
mod i18n;
mod shell;
mod ui;

#[path = "../../toolkit/src/library_registry.rs"]
mod library_registry;
#[path = "../../toolkit/src/routes.rs"]
mod navigation;
#[path = "../../toolkit/src/tool_registry.rs"]
mod tool_registry;

use nsh_core::prelude::*;

#[native_module("pvz-toolkit/native")]
fn native(registry: &mut Registry) {
    registry.register::<App>();
}

#[component]
pub fn App() -> impl IntoElement {
    shell::shell()
}
