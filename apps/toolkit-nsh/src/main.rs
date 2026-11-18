#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

#[cfg(target_os = "linux")]
use nsh_platform_linux as platform;
#[cfg(target_os = "macos")]
use nsh_platform_macos as platform;
#[cfg(target_os = "windows")]
use nsh_platform_windows as platform;

#[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
fn main() -> impl std::process::Termination {
    #[cfg(target_os = "linux")]
    platform::set_components(toolkit_nsh::__nsh_native_components_linux);
    #[cfg(target_os = "macos")]
    platform::set_components(toolkit_nsh::__nsh_native_components_macos);
    #[cfg(target_os = "windows")]
    platform::set_components(toolkit_nsh::__nsh_native_components_windows);
    platform::run_app(
        platform::AppSource::Rust(platform::Root::of::<toolkit_nsh::App>()),
        platform::AppOptions {
            title: "Ed1th's PvZ Toolkit".to_owned(),
            app_id: "io.github.lambdaed1th.pvz-toolkit".to_owned(),
            size: (1440, 900),
            ..Default::default()
        },
    )
}

#[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
fn main() {}
