//! Rust and the Web packager read the same set of Worker entry points.
use std::{env, fmt::Write, fs, path::PathBuf};

fn main() {
    println!("cargo:rerun-if-changed=assets.json");
    println!("cargo:rerun-if-env-changed=LAWNFORGE_WORKER_VERSION");
    let suffix = env::var("LAWNFORGE_WORKER_VERSION").map_or_else(
        |_| String::new(),
        |version| {
            assert!(!version.is_empty() && version.bytes().all(|b| b.is_ascii_hexdigit()));
            format!("?v={version}")
        },
    );
    let entries: serde_json::Map<_, _> = serde_json::from_str(include_str!("assets.json")).unwrap();
    let mut generated = String::new();
    for (id, entry) in entries {
        let path = entry["path"].as_str().expect("worker asset path");
        let url = format!("./assets/{path}{suffix}");
        writeln!(generated, "pub const {id}: &str = {url:?};").unwrap();
    }
    fs::write(
        PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("assets.rs"),
        generated,
    )
    .unwrap();
}
