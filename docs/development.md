# Developing LawnForge

Run the commands below from the repository root after [installing NSH](../README.md#run).

## Prerequisites

Use stable Rust. The CLI in [scripts/install-nsh.sh](../scripts/install-nsh.sh),
[app/nsh.json](../app/nsh.json) and the NSH crates in [Cargo.toml](../Cargo.toml)
pin the same version. Update them together.

The NSH crates use the 0.11.0 commit that includes
[AppKit test input isolation](https://github.com/longbridge/nsh/pull/7748).
The release CLI reports the different commit IDs and builds with the pinned
crates. Keep this fix when updating NSH so clicks in other apps cannot close
menus during macOS tests.

- On **macOS**, install Xcode Command Line Tools. The Apple silicon release
  targets macOS 14 and newer.
- On **Windows**, use Git Bash, the MSVC C++ build tools and the Windows SDK.
  Check `rustc -vV` for `x86_64-pc-windows-msvc` or `aarch64-pc-windows-msvc`.
- On **Linux**, the Debian package requires GTK 4.14+ and glibc 2.39+. WEM
  playback uses GStreamer's base and good plugins. For a local build on
  Ubuntu 24.04, install the following packages.

```sh
sudo apt-get install build-essential pkg-config libgtk-4-dev \
  libgstreamer1.0-dev libgstreamer-plugins-base1.0-dev \
  gstreamer1.0-plugins-base gstreamer1.0-plugins-good
```

PAM preview and rendered export need a GPU and driver supported by WGPU.
For [Web builds](../README.md#web), keep the native build dependencies
installed. NSH compiles a native description of the app before building Wasm.
If macOS lacks `llvm-ar`, run `rustup component add llvm-tools` and set
`AR_wasm32_unknown_unknown="$(rustc --print target-libdir)/../bin/llvm-ar"`
in the Web build command.

## Project layout

| Path | Responsibility |
| --- | --- |
| [app/src](../app/src) | Navigation, file routing, preferences, session state and logs |
| [app/src/ui](../app/src/ui) | NSH controls shared by desktop and Web |
| [app/src/workspaces](../app/src/workspaces) | Archive, PAM, RSB and RTON views |
| [crates/formats](../crates/formats) | Source checkouts for format library development and [test fixtures](testing.md#rust-and-native-ui) |
| [crates/runtime](../crates/runtime) | Editor cores, rendering, file handoff, Web Workers and their clients |
| [crates/tools](../crates/tools) | Document models and processing services for each tool |
| [scripts/ui-tests](../scripts/ui-tests) | Browser tests, package launch checks and fixture generation |

Desktop and Web share a MoeSekai-inspired NSH interface. Each workspace owns
its documents. The shell uses `Session` to list and activate tabs and read
their modification flags. `lawnforge-handoff` passes files between tools
using the Rust standard library. Keep the format crates independent of
the app, runtime and tool crates.

Cargo fetches the 14 format libraries from GitHub at the revisions in
`[workspace.dependencies]`. Local submodule edits do not change the app build.
When upgrading a library, push its commit first, then update its `rev`,
version, submodule pointer and `Cargo.lock` together. Keep the `smf-container`
and `rsb-archive` revisions aligned with `compiled-text` and `rsb-patch`
respectively so Cargo uses one copy of each library.

The JSON highlighter distinguishes keys from string values. NSH loads YAML
and TOML grammars from `two-face` on demand using `syntect`.

### Reusing the format libraries

Choose the crates you need in your own `Cargo.toml`. Enable the optional
`crypto` feature of `serde-rton` for encrypted PvZ2 RTON files.

```toml
[dependencies]
bnk-archive = { git = "https://github.com/LambdaEd1th/bnk-archive.git" }
compiled-text = { git = "https://github.com/LambdaEd1th/compiled-text.git" }
crypt-data = { git = "https://github.com/LambdaEd1th/crypt-data.git" }
dzip = { git = "https://github.com/LambdaEd1th/dzip-archive.git" }
newton-manifest = { git = "https://github.com/LambdaEd1th/newton-manifest.git" }
pak-archive = { git = "https://github.com/LambdaEd1th/pak-archive.git" }
pam-codec = { git = "https://github.com/LambdaEd1th/pam-codec.git" }
particle-codec = { git = "https://github.com/LambdaEd1th/particle-codec.git" }
reanim-codec = { git = "https://github.com/LambdaEd1th/reanim-codec.git" }
rsb-archive = { git = "https://github.com/LambdaEd1th/rsb-archive.git" }
rsb-patch = { git = "https://github.com/LambdaEd1th/rsb-patch.git" }
serde-rton = { git = "https://github.com/LambdaEd1th/serde-rton.git" }
smf-container = { git = "https://github.com/LambdaEd1th/smf-container.git" }
wem-audio = { git = "https://github.com/LambdaEd1th/wem-audio.git" }
```

## Localization and preferences

Edit [app/locales](../app/locales) directly. NSH bundles the English,
Spanish, French, Russian and Simplified Chinese TOML files at build time.
Keep shared strings at the top level and editor strings under `[rton]` and
`[pam]`. Preserve placeholders such as `%{tool}`. Missing translations
fall back to English. PAM has English and Simplified Chinese strings.

The app detects the system language on first launch and saves the language
chosen in Settings. If no LawnForge preference exists, it can import the old
PvZ Toolkit profile, including legacy desktop appearance and PAM/RTON
preferences. Browser settings are limited to the same origin. Changes go to
LawnForge's own storage.

Use an absolute `LAWNFORGE_CONFIG_DIR` for isolated desktop profiles. The
older `PVZ_TOOLKIT_CONFIG_DIR` is accepted when the new variable is unset.
Both disable imports from the host profile.

## Releases

The [Release And Pages workflow](../.github/workflows/release-pages.yml)
accepts a version such as `v0.2.0`. A manual run builds and tests artifacts
without publishing. Pushing a `v*` tag also publishes the GitHub Release
and deploys the Web build to Pages after the desktop and Web builds pass.

The [NSH wrapper](../scripts/package-nsh-app.sh) seeds NSH's generated
Rust project with the workspace lockfile. Use the desktop script on a
matching build host. Choose one command and replace the version as needed.

```bash
bash scripts/package-nsh-desktop.sh linux lawnforge-linux-x86_64 v0.2.0 target/nsh-release
bash scripts/package-nsh-desktop.sh macos lawnforge-macos-aarch64 v0.2.0 target/nsh-release
bash scripts/package-nsh-desktop.sh windows lawnforge-windows-x86_64 v0.2.0 target/nsh-release
```

For Linux or Windows on ARM64, use `aarch64` in the artifact name and
`arm64` when installing NSH. The script prints the final archive path on
standard output. The workflow uses that path for launch checks and uploads.
To repeat packaging checks without recompiling, set `NSH_DESKTOP_BUNDLE_DIR`
to the directory containing NSH's original `.deb`, `.app` or portable ZIP.

- On **Linux**, NSH generates the `.deb` with `--format deb`. Its launcher
  points into `/usr/lib/io.github.lambdaed1th.lawnforge/`. The release adds a
  lowercase `lawnforge` command and the license, and sets the Rust runner's
  [runtime dependencies](../scripts/debian/runtime). CI installs the package,
  checks the WEM plugins and opens the app under Xvfb.
- On **macOS**, NSH signs the `.app` ad hoc with `--sign -`. The script verifies
  the signature, bundle ID and version before archiving it with `ditto`.
- On **Windows**, the portable ZIP comes directly from NSH. Extract the entire
  folder so `LawnForge.exe` can find its sibling `nsh` directory. CI checks
  the PE architecture, app ID and version, then starts the extracted app.
- For the **Web**, [the site script](../scripts/package-nsh-web.sh) builds the
  Workers, runs `nsh package --target web`, applies a retry for failed loader
  prefetches and stages the assets at relative URLs. The Web ZIP and Pages
  use the same site directory. Set `NSH_WEB_VERSION=0.2.0` to override the
  version without the tag's `v` prefix.

See [Testing](testing.md) for local checks.
