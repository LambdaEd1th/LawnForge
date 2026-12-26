mod about;
mod animation_page;
mod animation_workspace;
mod app_logs;
mod bnk_page;
mod bnk_workspace;
#[cfg(target_arch = "wasm32")]
mod browser_files;
mod compiled_page;
mod compiled_workspace;
mod crypt_page;
mod file_io;
mod home;
mod i18n;
mod library_registry;
mod navigation;
mod newton_inspector;
mod newton_page;
mod newton_workspace;
mod open_in_tool;
mod particle_page;
mod platform;
mod preferences;
mod reanim_page;
mod reanim_workspace;
mod rsb_patch_page;
mod rsb_patch_workspace;
mod settings;
mod sheet_motion;
mod shell;
mod smf_page;
mod tab_order;
mod tool_drawer;
mod tool_registry;
mod ui;
#[cfg(target_arch = "wasm32")]
mod web_modal_focus;
mod wem_page;
mod wem_playback;
mod wem_workspace;
mod workspaces;

use nsh_core::prelude::*;

pub const APP_NAME: &str = "LawnForge";
pub const APP_ID: &str = "io.github.lambdaed1th.lawnforge";
const REPOSITORY: &str = env!("CARGO_PKG_REPOSITORY");

#[native_module("lawnforge/native")]
fn native(registry: &mut Registry) {
    registry.register::<App>();
}

#[native_components(macos)]
fn register_components(components: &nsh_platform_macos::Components) {
    workspaces::pam::register_stage(components);
}

#[native_components(windows)]
fn register_windows_components(components: &nsh_platform_windows::Components) {
    workspaces::pam::register_stage(components);
}

#[native_components(linux)]
fn register_linux_components(components: &nsh_platform_linux::Components) {
    workspaces::pam::register_stage(components);
}

#[component]
pub fn App() -> impl IntoElement {
    ui::editor::install_scrollbars();
    #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
    {
        use nsh_core::{
            desktop::QuitMode,
            element::desktop::{set_quit_mode, window},
        };

        // NSH's desktop host is invisible. Keep one real window and
        // retain the standalone app's close-to-quit behavior.
        set_quit_mode(QuitMode::LastWindowClosed);
        window()
            .id("main")
            .title(APP_NAME)
            .default_size(size(px(1440.0), px(900.0)))
            .content(shell::shell)
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    {
        shell::shell()
    }
}
