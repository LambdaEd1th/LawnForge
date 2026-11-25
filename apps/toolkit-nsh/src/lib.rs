mod about;
mod animation_page;
mod animation_workspace;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod archive_fixture;
mod archive_forms;
mod archive_io;
mod archive_model;
mod archive_page;
mod archive_workspace;
mod bnk_page;
mod bnk_workspace;
#[cfg(target_arch = "wasm32")]
mod browser_files;
mod compiled_page;
mod compiled_workspace;
mod converter;
mod crypt_page;
mod home;
mod i18n;
mod library_registry;
mod navigation;
mod newton_inspector;
mod newton_page;
mod newton_workspace;
mod open_in_tool;
#[cfg(target_arch = "wasm32")]
mod pam_export_web;
mod pam_page;
mod pam_stage;
mod pam_workspace;
mod particle_page;
mod preferences;
mod reanim_page;
mod reanim_workspace;
mod rsb_catalog;
mod rsb_context;
mod rsb_export;
mod rsb_file_navigation;
mod rsb_file_panes;
mod rsb_packet_ops;
mod rsb_page;
mod rsb_patch_page;
mod rsb_patch_workspace;
mod rsb_preview;
mod rsb_preview_geometry;
mod rsb_resources;
mod rsb_texture_dialog;
mod rsb_workspace;
mod rton_hex;
mod rton_hex_workspace;
mod rton_page;
mod rton_processing;
mod rton_workspace;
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

use nsh_core::prelude::*;

#[native_module("pvz-toolkit/native")]
fn native(registry: &mut Registry) {
    registry.register::<App>();
}

#[native_components(macos)]
fn register_components(components: &nsh_platform_macos::Components) {
    pam_stage::register(components);
}

#[native_components(windows)]
fn register_windows_components(components: &nsh_platform_windows::Components) {
    pam_stage::register(components);
}

#[native_components(linux)]
fn register_linux_components(components: &nsh_platform_linux::Components) {
    pam_stage::register(components);
}

#[component]
pub fn App() -> impl IntoElement {
    #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
    {
        use nsh_core::{
            desktop::QuitMode,
            element::desktop::{set_quit_mode, window},
        };

        // NSH 0.7's desktop host is invisible. Keep one real window and
        // retain the standalone app's close-to-quit behavior.
        set_quit_mode(QuitMode::LastWindowClosed);
        window()
            .id("main")
            .title("Ed1th's PvZ Toolkit")
            .default_size(size(px(1440.0), px(900.0)))
            .content(shell::shell)
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    {
        shell::shell()
    }
}
