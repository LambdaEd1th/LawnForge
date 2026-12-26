use std::{env, fs, path::PathBuf};

fn main() {
    println!("cargo::rerun-if-changed=locales");

    // NSH's Web host already bundles the catalog. Only a direct desktop
    // Cargo launch needs this fallback.
    if env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("wasm32") {
        return;
    }

    let app = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("app directory"));
    let catalog = nsh_i18n::read_translations(&app).expect("read NSH translations");
    assert!(!catalog.is_empty(), "NSH translations are missing");

    let out = PathBuf::from(env::var_os("OUT_DIR").expect("build output directory"));
    fs::write(
        out.join("nsh-translations.json"),
        nsh_i18n::translations_json(&catalog),
    )
    .expect("embed NSH translations for direct desktop builds");
}
