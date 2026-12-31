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
  Install PowerShell 7 or `unzip` to extract NSH and verify the portable ZIP.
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
| [app/src/workspaces](../app/src/workspaces) | NSH pages, tab state and actions for all 14 tools |
| [app/src/platform](../app/src/platform) | Native file dialogs, Web pickers, drag-and-drop, downloads and image clipboard access |
| [app/src/test_support](../app/src/test_support) | Test-only fixture builders |
| [crates/formats](../crates/formats) | Source checkouts for format library development and [test fixtures](testing.md#rust-and-native-ui) |
| [crates/runtime](../crates/runtime) | Editor cores, rendering, file handoff, Web Workers and their clients |
| [crates/tools](../crates/tools) | Document models and processing services for each tool |
| [scripts/ui-tests](../scripts/ui-tests) | Browser tests, package launch checks and fixture generation |

### Workspace lifetime

Keep each tool's shell entry points in `workspaces/<name>.rs`, with its
page, panels and workspace state under `workspaces/<name>/`. PAK and DZip
share `archives/`. Particle and REANIM reuse `animation/`.

Register the tool's label, slug, family and order in
[tool_registry.rs](../app/src/tool_registry.rs). Navigation uses
`AppRoute::Tool(ToolKind)`. Bind the workspace's session, file selection
and archive handoff in [shell/dispatch.rs](../app/src/shell/dispatch.rs).
The workspace decides when `Session::handoff_blocked` should reject a handoff.

RTON, Compiled Text, SMF, WEM, Particle and REANIM stay mounted when the
user switches tools. Preserve the NSH owner, focus and undo stack across
resizes. Use reactive styles and local layout breakpoints. Keep unfinished
form input separate from committed document values. Close tabs by identity
and use `session::dispose_tab` to release owners after pending UI work.

### Browsing and processing

Keep format libraries independent of the app, runtime and tool crates.
Place file operations in the corresponding tool crate. Keep selection,
localized feedback and NSH task scheduling in the workspace. Return typed
document errors with their parser diagnostics. Map them to `i18n::Message`
in the app and keep translation placeholders aligned across all locales.

Use [platform files](../app/src/platform/files.rs) for NSH save dialogs
and Web downloads. Native single-file saves stage data beside the target
and replace it after flushing and syncing. Use
[`write_verified`](../crates/runtime/archive/src/export/native.rs) to verify
a streamed archive before replacement. Resolve a user-selected file link
with `document_target`. Use [Directory](../crates/runtime/archive/src/export/directory.rs)
for extraction. PAK and DZip reject links and atomically replace writable
files after checking for duplicate names. DZip commits each volume
separately. RSB folder extraction refuses existing files and only follows
intermediate directories that resolve inside the selected root.

- `lawnforge-browser` provides sorting and selection by stable row identity.
  PAK and DZip share a catalog of immutable rows. Replace the catalog on
  edits that change paths, metadata or membership. Use
  [pak-tool](../crates/tools/pak-tool/src/editing.rs) for lossless PAK edits
  and [dzip-tool](../crates/tools/dzip-tool/src/draft.rs) for volume drafts.
- The [archive runtime](../crates/runtime/archive) shares path handling and
  atomic saves. Its Web Worker serves PAK, DZip, BNK and ZIP exports.
  MessagePack preserves raw paths and 64-bit timestamps. PAK catalogs use
  positional fields. The last DZip draft snapshot releases the source volumes.
- [PAK processing](../crates/tools/pak-tool/src/processing.rs) preflights edits
  before publication. Desktop saves reopen the selected original on demand.
  The Web Worker caches up to eight compressed originals within 128 MiB.
  A session ID travels in the task name, keeping the archive payload in
  one transferable buffer. Closing the last snapshot releases its cache entry.
  A missing source always permits a full rebuild. The format library checks
  decoded bytes before reusing zlib entries or Xbox 360 XCTD groups.
- [EntryAction](../crates/runtime/lawnforge-handoff/src/entry.rs) classifies
  archive entries. Use the path for menu labels and resolve the header on
  activation before handing bytes to another tool. PAK, DZip and RSB can
  hand a SoundBank to BNK Studio. Its DIDX entries can open in WEM Audio.
  Keep recursive banks and nested file archives blocked even if a manifest
  or filename suggests another format. The
  [shared browser](../app/src/workspaces/archive_browser) owns row gestures
  and the preview modal. Route file menus through `entry::menu` so manual
  preview choices obey the same archive checks. Pass an
  [EntryFile](../crates/runtime/lawnforge-handoff/src/entry_file.rs) to the
  viewer or exporter. It can hold a shared buffer or a view into a packet.
  Convert to `ToolFile` when the destination needs editable bytes. Reuse the
  NSH text editor, byte grid and WEM player. Keep object URLs, playback
  handles and decoder tasks scoped to the preview.
- The [handoff queue](../app/src/open_in_tool.rs) carries ordinary file
  batches or one bank with a [companion source](../crates/tools/rsb-tool/src/archive/companions.rs).
  Keep that snapshot with the bank group. Use one reader per scan so adjacent
  banks share packet decompression. Edits and closing the RSB tab must leave
  the handed-off revision readable.
- [rsb-tool](../crates/tools/rsb-tool/src) groups packets under `archive/`,
  manifests and logical edits under `resources/`, texture edits under
  `preview/` and browser adapters under `web/`. The catalog Worker has
  separate build and import paths. Rebuild the directory index when the
  catalog changes. Large queries reuse its name order and one additional
  sort order. Small results are sorted directly.
- [RSB exports](../crates/tools/rsb-tool/src/export.rs) own the selection,
  grouping, skipped-entry report and ZIP writer. Desktop exports stream to
  a temporary file. The browser splits batches at 512 MiB of payload.
  PAK and DZip require the entire Web download to fit in this budget.
- For SMF, WEM, Compiled Text and RSB Patch, keep conversion and job types
  in the tool's `codec` module. Use `processing` from the app. The
  [worker runtime](../crates/runtime/worker) preserves typed job errors
  across native pools and Web Workers. Translate them in
  [diagnostics.rs](../app/src/workspaces/diagnostics.rs) when the job
  completes. Keep transport failures separate. Retry a failed load on the
  next request without replaying the previous command.
- The [PAM stage](../app/src/workspaces/pam/stage.rs) passes its scene directly
  to the renderer. Each [Web export](../app/src/workspaces/pam/export_web.rs)
  runs in a dedicated Worker that consumes one document snapshot. Cancelling
  the export terminates its Worker without affecting the live preview.
- RTON starts a Worker per ordinary request and holds one for each
  [ZIP batch](../crates/tools/rton-tool/src/batch.rs). The active
  [Hex search](../crates/tools/rton-tool/src/web/hex_search.rs) transfers
  the raw document once per snapshot. Release it on edit, tab change or close.

### Format dependencies

Cargo fetches the 14 format libraries from GitHub at the revisions in
`[workspace.dependencies]`. Local submodule edits do not change the app build.
When upgrading a library, push its commit first, then update its `rev`,
submodule pointer and `Cargo.lock` together. [app/build.rs](../app/build.rs)
reads the locked versions for the Libraries page. Keep the `smf-container`
and `rsb-archive` revisions aligned with `compiled-text` and `rsb-patch`
respectively so Cargo uses one copy of each library.

The JSON highlighter distinguishes keys from string values. NSH loads YAML
and TOML grammars from `two-face` on demand using `syntect`.

### Reusing the format libraries

Choose the crates you need in your own `Cargo.toml`. Enable the optional
`crypto` feature of `serde-rton` for encrypted PvZ2 RTON files.

```toml
[dependencies]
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
wwise-bnk = { git = "https://github.com/LambdaEd1th/wwise-bnk.git" }
wwise-wem = { git = "https://github.com/LambdaEd1th/wwise-wem.git" }
```

## Localization and preferences

Edit [app/locales](../app/locales) directly. NSH bundles English, Spanish,
French, Russian, Simplified Chinese (`zh-CN.toml`) and Traditional Chinese
(`zh-TW.toml`) at build time.
Put launch prompts in `[launch]`, shared labels in `[common]` and tool
strings under their corresponding tables. Keep keys and placeholders such
as `%{tool}` identical across all catalogs. Use `nsh_core::t!` on the UI
thread. App models and blocking tasks can return `i18n::Message` for the
UI to resolve. Return structured outcomes from tool crates so they stay
independent of NSH. Check the catalogs with
`cargo test --locked -p lawnforge i18n::tests`.

Settings stores the selected language code in LawnForge's `locale` file
or the browser's `lawnforge-locale` key. Only codes listed in `LANGUAGES`
are valid. With no valid selection, LawnForge checks the system languages
in order, then defaults to English. For Chinese, `Hans` and `Hant` take
precedence over the region. `CN`, `SG` and `MY` select Simplified Chinese.
`TW`, `HK` and `MO` select Traditional Chinese.

LawnForge reads and writes settings only in its own profile. On the Web,
settings are scoped to the current origin.

NSH saves the desktop window's size, position and mode under the `main`
window ID. A fresh profile starts at 1440 × 900. Keep the window ID stable
so NSH can restore the saved placement before showing the window.

Set `LAWNFORGE_CONFIG_DIR` to an absolute directory to isolate desktop
preferences. A relative or empty override disables preference reads and writes.

## Releases

The [Release And Pages workflow](../.github/workflows/release-pages.yml)
accepts a version such as `v0.3.0`. A manual run builds and tests artifacts
without publishing. Pushing a `v*` tag also publishes the GitHub Release
and deploys the Web build to Pages after the desktop and Web builds pass.

The [NSH wrapper](../scripts/package-nsh-app.sh) seeds NSH's generated
Rust project with the workspace lockfile. Use the desktop script on a
matching build host. Choose one command and replace the version as needed.

```bash
bash scripts/package-nsh-desktop.sh linux lawnforge-linux-x86_64 v0.3.0 target/nsh-release
bash scripts/package-nsh-desktop.sh macos lawnforge-macos-aarch64 v0.3.0 target/nsh-release
bash scripts/package-nsh-desktop.sh windows lawnforge-windows-x86_64 v0.3.0 target/nsh-release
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
- For the **Web**, register each Worker in
  [assets.json](../crates/runtime/worker/assets.json) and use
  `lawnforge_worker::assets` in Rust. Loader templates import the shared
  runtime and use `./pkg/__MODULE__.js`. The
  [staging script](../scripts/stage-nsh-workers.py) builds each module once,
  including the module shared by RSB catalog and ZIP. It computes one
  content version for the entry URLs, imports and Wasm files.
  [The site script](../scripts/package-nsh-web.sh) passes the version to
  `nsh package --target web`, patches failed loader prefetches and stages
  relative URLs for both Pages and the Web ZIP. Set `NSH_WEB_VERSION=0.3.0`
  to override the app version without the tag's `v` prefix.

See [Testing](testing.md) for local checks.
