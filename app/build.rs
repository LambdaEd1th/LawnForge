use std::{env, fs, path::PathBuf};

/// Resolve the declared revisions against Cargo's actual package versions.
/// This runs for both hosts, including when the format submodules are absent.
fn library_versions() {
    println!("cargo::rerun-if-changed=../Cargo.lock");
    println!("cargo::rerun-if-changed=../Cargo.toml");
    let manifest: toml::Table =
        toml::from_str(include_str!("../Cargo.toml")).expect("workspace manifest");
    let lock: toml::Table =
        toml::from_str(include_str!("../Cargo.lock")).expect("workspace lockfile");
    let packages = lock["package"].as_array().expect("locked packages");
    for (name, dep) in manifest["workspace"]["dependencies"]
        .as_table()
        .expect("dependencies")
    {
        let Some(url) = dep.get("git").and_then(toml::Value::as_str) else {
            continue;
        };
        let Some(repo) = url.strip_prefix("https://github.com/LambdaEd1th/") else {
            continue;
        };
        let repo = repo.trim_end_matches(".git");
        let rev = dep["rev"].as_str().expect("pinned format revision");
        let package = dep
            .get("package")
            .and_then(toml::Value::as_str)
            .unwrap_or(name);
        let version = packages
            .iter()
            .find_map(|p| {
                if p["name"].as_str()? != package {
                    return None;
                }
                let (source, commit) = p
                    .get("source")?
                    .as_str()?
                    .strip_prefix("git+")?
                    .split_once('#')?;
                if source.split('?').next()? != url || !commit.starts_with(rev) {
                    return None;
                }
                p["version"].as_str()
            })
            .unwrap_or_else(|| panic!("{package} at {rev} missing from Cargo.lock"));
        println!("cargo::rustc-env=LAWNFORGE_LIB_{repo}={version}");
    }
}

fn main() {
    library_versions();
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
