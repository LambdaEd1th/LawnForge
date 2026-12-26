# LawnForge

LawnForge (草坪工坊) is a cross-platform app by Ed1th for inspecting and
editing Plants vs. Zombies resources, backed by reusable Rust libraries
for individual file formats.

The app combines archive workspaces, the RTON editor, PAM editor/exporter,
Compiled Text editor, WEM audio converter/player, experimental BNK SoundBank
browser, and NEWTON manifest editor behind one MoeSekai-inspired home page.
More format tools can be added without turning the public libraries into an
aggregate SDK.

PAM Editor edits the native PAM document: create an animation, select a sprite
and frame, insert hold frames, edit labels and stop markers, and add/remove
instances or adjust their affine transforms and RGBA values. Editing an inherited
instance creates a keyframe on the selected frame. Frame-event JSON exposes
commands, clipping and the remaining PAM event fields. Changes support undo/redo
and unsaved-document protection. Save PAM writes the edited document; an unchanged
binary input retains its original bytes. Numeric edits follow PAM's fixed-point
precision. JSON/YAML/TOML and PNG/APNG/WebP exports remain available; PAM's former
FLA/XFL import/export is removed. This is a frame-based editor; curve-based tween
authoring and drawing new artwork are not implemented.

With Boundary enabled, drag a stage edge or corner to resize the PAM canvas
without moving the artwork on screen. A drag is one undoable edit; preset
export sizes follow the canvas, and custom export sizes remain independent.
The timeline marks keyframes and frame events and follows the playhead without
paging. Drag document tabs to reorder them without switching the active
animation or changing its playhead and undo history. Playback options remember
loop, reverse, autoplay, speed and boundary settings. Native Shell reads the old
PAM preferences if no usable new record exists; it does not rewrite the old
record or change LawnForge's language or theme.

## Project layout

```text
app/                      Native Shell application for desktop and Web
  locales/*.toml         NSH translation sources, one file per language
  src/shell*             Navigation and retained workspace routing
  src/workspaces/        PAM, RTON, RSB/RSG, and the shared PAK/DZip workspace
  src/ui/                Shared NSH controls, forms, lists, dialogs, and workspace chrome
  src/platform/         Platform file I/O; file_io.rs owns the reactive task state
  src/app_logs.rs        Bounded application log buffer for Settings
crates/formats/
  bnk-archive/            Public Wwise BNK reader/writer and embedded media API
  compiled-text/          Public Compiled Text reader/writer
  crypt-data/             Public PopCap CryptData codec
  dzip-archive/           Public DZip archive and compression codecs
  newton-manifest/        Public NEWTON resource-manifest reader/writer
  pak-archive/            Public PopCap PAK reader/writer and zlib support
  pam-codec/              Public PAM reader/writer
  particle-codec/         Public particle-effect reader/writer
  reanim-codec/           Public Reanim reader/writer
  rsb-archive/            Public RSB/RSG archive, zlib, and PTX codecs
  rsb-patch/              Public RSB patch reader/writer and applier
  serde-rton/             Public Serde RTON reader/writer
  smf-container/          Public SMF container reader/writer
  wem-audio/              Public Wwise WEM reader, writer, and transcoders
crates/runtime/           Private application runtime crates
  compiled-text/worker/   Compiled Text Web worker
  pam/                    PAM core, formats, renderer, and worker
  rsb/worker/             RSB/PTX preview worker
  rsb-patch/worker/       RSB patch worker
  rton/                   RTON editor core and worker
  smf/worker/             SMF processing worker
  lawnforge-handoff/      In-memory file payloads and routing across tools
  web-worker-client/      Shared browser request/response transport for converter Workers
  wem/worker/             WEM conversion worker
crates/tools/
  bnk-tool/               Experimental BNK/HIRC/media editor and rebuilder
  compiled-text-tool/     Compiled Text editor, encoder, and decoder
  crypt-data-tool/        CryptData encoder and decoder
  dzip-tool/              DZip archive workspace
  newton-tool/            NEWTON manifest editor feature
  pak-tool/               PAK archive workspace
  pam-tool/               PAM application feature
  particle-tool/          Particle editor feature
  reanim-tool/            Reanim editor feature
  rsb-patch-tool/         RSB patch workspace
  rsb-tool/               RSB archive editor, extractor, and PTX preview feature
  rton-tool/              RTON application feature
  smf-tool/               SMF container workspace
  wem-tool/               WEM conversion and audio playback feature
```

The dependency direction is intentionally one-way:

```text
public format crates -> private runtime crates -> tool crates ──┐
public format crates --------------------------> tool crates ──┼-> lawnforge
private runtime crates ----------------------------------------┘
```

`lawnforge-handoff` uses only the Rust standard library and defines the shared file
payload and tool routing without depending on NSH or the format crates. The app
registers tools at compile time, keeps their workspaces mounted while switching
pages, and owns application logs and the single appearance preference.
Tool-specific state never flows back into the app shell.

The `workspaces` modules own their pages and document state. Shared NSH views
belong in the app's `ui` modules rather than being imported from another tool's
page. Ordinary file pick/read/save operations are separate from the scoped UI
state and from the archive-specific range and streaming paths.

Tool pages use the same composition: a floating toolbar for primary actions and
one central workspace card for the format-specific workflow. NEWTON uses
browser-style document tabs with group, record, and inspector cards; PAM and
RTON keep their focused editor layouts. RSB uses an archive-manager layout with
an address bar, directory tree, file table, details inspector, and a compact
operation status. PTX entries can be decoded from their archive metadata and
previewed without extracting them first. None of the tools creates a second app
navigation shell.

In PAM, the floating toolbar contains the sprite, frame-label, and special
layer selectors. The playback bar offers speed presets next to its FPS input.
The Properties panel edits sprite metadata, instances, and frame labels.
Use **Frame events / advanced editing** to change the current frame's JSON,
then **Apply frame** to preview it. Applying a valid frame creates one undo step.

In RTON, use the format drop-down beside the document tabs to switch between
binary RTON, JSON, YAML, and TOML. Structured formats use the NSH code editor.
The binary view is a virtualized Hex/ASCII editor with insert and overwrite modes,
byte search and replacement, and undo/redo. Saving in binary mode writes the
edited bytes directly; switching to a structured format validates and decodes
the edited document on a background worker. Drag document tabs to reorder
them without switching editors. After **Validate**, the Inspector can search
keys, paths, and values, and jump to a result in the source text.

In PAK and DZip, right-click a file or folder to select it and open its
actions. The file list's blank area also has a menu, including when the
directory is empty or a search has no matches. PAK uses that menu to create
a folder at the current path.

In WEM, focus the playback controls to use Space or K to play and pause,
Left and Right to skip five seconds, Home and End to jump to either end, and
M to mute. Sliders and buttons keep their usual keyboard behavior. Unmuting
after setting the volume to zero restores the last audible level for that tab.

The shell and workspaces share the color, typography, button and drawer
components in `app/src/`. Both desktop and Web use these Rust
views; the legacy interface and its CSS remain available in Git history for
comparisons.

Settings → Logs includes open, edit/process and export events from the archive
tools, PAM, RTON, Compiled Text, SMF and Crypt-Data. These events omit source
paths, keys, seeds, document contents and raw error details; some events include
only the outer file name. Detailed errors remain visible in the workspace.

In the PAM tool drawer, **Load** opens an animation folder; **Load files**
opens a selection of individual files. **Clear** closes all open PAM tabs,
not the files on disk. If any tab has unsaved changes, including a background
tab, you can cancel to keep the whole session.

The PAM **Images** and **Sprites** panels keep each tab's resource visibility
and regex queries separate from the document. A query only narrows the list;
the checkboxes and bulk buttons change what the stage and rendered exports show.
Use **Activate** in Sprites to open that sprite's timeline.

The PAM toolbar exports a transparent **PNG** of the selected frame or an
**APNG / WebP** of the playback range at the current playback FPS. Use a
1×–4× preset to scale both the canvas and its content, or enter custom canvas
dimensions to keep the content at 1×. Settings are separate for each tab.
Image rendering reuses the stage's WGPU renderer; Web exports run in a
cancellable Worker. **JSON / YAML / TOML** export the animation data instead
of rendered pixels. Neither operation marks the PAM as saved.

The PAM editor's **Export all Sprites** button (left of **Save PAM**) exports the
document's loaded image assets as `<name>_sprites.zip`. PNGs retain their original
pixel dimensions and alpha, independently of timeline transforms, display scale,
and visibility filters. Image names are normalized and made safe, collisions get
numbered suffixes, and unavailable images are listed in `_missing-images.txt`.
Asset export does not change the PAM's saved/dirty state. The Web regression
suite below checks the ZIP download and unmodified PAM save on both browsers.

The RSB address bar also opens a **Resource Explorer**. It discovers
v3/v4 embedded resource descriptions and packaged `RESOURCES.RTON` / `.NEWTON`
manifests, or accepts an imported RTON, NEWTON, or resource-description JSON.
Logical paths form a file-manager-style directory tree, with breadcrumbs,
back/forward/up navigation, virtualized list/icon views, and an optional details
pane. Search covers the current folder and its descendants; group, type, and
mapping-state filters retain the matching folder hierarchy. Resource variants
remain distinct even when they share a path. Directory labels preserve manifest
path casing (preferring a lowercase source spelling when manifests disagree),
while matching and navigation remain case-insensitive. Physical file names are
not renamed. Logical IDs can be located in
the existing physical file browser. Atlas children resolve through their parent texture
and expose their crop rectangle; they are not presented as independent files.
Missing, ambiguous, program-generated, and unlisted resources are distinguished.
Matching uses complete paths, subgroup context, and file extensions, never
basename-only guesses. Pending file edits and removals are reflected in the
mapping; importing a manifest does not modify the archive or rewrite its IDs.
All discovered RTON, NEWTON and embedded manifests are merged together. Matching
definitions complement missing fields and retain every source; unique entries
and conflicting definitions are preserved rather than replaced by load order.
NEWTON's omitted zero atlas coordinates are interpreted as zero when crop sizes
are present. The footer lists all merged manifests.

On the Web, opening an RSB retains its browser `File` handle and reads only the
metadata and small packet headers. Resource browsing and exports read individual
RSG slices on demand, so multiple gigabyte-sized archives do not reside in WASM
memory. Unmodified **Save as** downloads the original file directly. Metadata is
limited to 128 MiB and individual reads to 256 MiB. Saving edits composes a new
browser File from rebuilt metadata, edited packets, and unchanged slices of the
original file, without loading the whole archive into WASM. Oversized individual
packets still require the desktop app; RSB offsets have a 4 GiB format limit.

The resource explorer supports **Replace content**, **Edit definition**, **Add
definition**, and **Delete definition**, followed by **Save RSB**. Definition
edits synchronize matching in-archive RTON/NEWTON and embedded descriptions,
retain unknown RTON fields and existing slots, and update child references when
an atlas ID changes. External imported manifests remain mapping-only. Path/group
edits affect logical definitions, not physical file placement. Deleting a
definition retains its underlying file and is blocked for referenced atlases.
New ordinary files can accompany definitions in existing RSG packets. PTX and
atlas-child replacement requires same-size PNG/WebP/JPEG images and re-encodes
the original texture format; lossy formats can affect the whole atlas. Crop
rectangles are bounds-checked. PAM, level, and script references are not rewritten.
Changes are applied atomically after validation and remain pending until saved.

Resource actions support checkbox selection, Ctrl/Cmd toggling, Shift ranges,
and select-all. Exporting a folder includes all descendants. Single selections
save directly; batches use a ZIP with logical paths, collision-safe variant
names, and an error report for skipped resources. Web batches split after
512 MiB of resource payload per part; cancellation keeps already downloaded
parts. Ordinary files preserve their original bytes; atlas children are
cropped to transparent PNGs at full resolution. Double-click an image to
preview it at fit/100–400% zoom, or double-click a supported file to open its
existing LawnForge workspace.
The **Open with** menu offers all 14 workspaces for ambiguous extensions such
as JSON/XML. Ordinary resource files are passed in memory, including nested
RSB archives, RSB patches, SMF containers and Crypt-Data files. A nested RSB
opens in its own tab; the parent keeps its filter and selection.
Opening a PAM automatically resolves image IDs, prefers the matching group,
locale, resolution and dimensions, crops its atlas children, and passes all
images to the PAM editor in memory. Equally ranked matches and missing images
are reported instead of guessed. Each batch reuses a bounded RSG/atlas cache.

The Web regression suite below uses synthetic RSBs to exercise an archive
switch from approximately 1.27 GB to 1 GB, with the explorer open. It first
rejects a separate 1 GB file without a valid RSB header and verifies that the
first archive remains browsable before retrying with a valid file. It also
checks the size of individual reads and the resulting saved archive.

Public libraries are intentionally independent:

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

Enable `serde-rton`'s optional `crypto` feature only when encrypted PvZ2 RTON
payloads are required.

## Run

The NSH macOS ARM64 package targets macOS 14 or newer. The Linux `.deb` packages
require GTK 4.14+ and glibc 2.39+. NSH's Windows backend lists Windows 10 1809+
as its minimum; LawnForge's minimum Windows version has not been verified.
PAM preview and rendered export also need a graphics device and driver
supported by WGPU.

Clone with submodules and use stable Rust. On Linux, install GTK 4 and GStreamer
development headers and `pkg-config` to build the standalone desktop application.
Linux WEM previews also use GStreamer's base and good plugin packs for
pitch-preserving playback speed. The Debian package installs both.
Then install the pinned Native Shell CLI for your host (`macos`, `linux`, or
`windows`; `arm64` or `x86_64`):

```bash
# Example: Apple silicon
export PATH="$(bash scripts/install-nsh.sh macos arm64 target/nsh-tools):$PATH"
(cd app && nsh run)
```

For native UI tests, set `LAWNFORGE_CONFIG_DIR` to a fresh absolute directory.
NSH isolates the test host data, but LawnForge uses its own directory for
preferences such as window size and toolbar position.

To build and serve the same layout used by GitHub Pages, install Python 3,
Clang and LLVM's `ar` with WebAssembly target support. On Linux, install the
desktop development dependencies above as well: NSH builds a native description
of the app before packaging it for the Web. Then run:

```bash
rustup target add wasm32-unknown-unknown
export PATH="$(bash scripts/install-nsh-web-tools.sh):$PATH"
CC_wasm32_unknown_unknown=clang AR_wasm32_unknown_unknown=llvm-ar \
  bash scripts/package-nsh-web.sh target/nsh-web-pages/LawnForge
python3 -m http.server 8097 --bind 127.0.0.1 --directory target/nsh-web-pages
```

Open `http://127.0.0.1:8097/LawnForge/`. The build compiles the
standalone Workers, including the one that scans RSB directories, syncs
resource definitions, and repacks modified RSG packets. The runtime, Workers
and assets use relative URLs. The script also verifies that NSH packaged the
matching [Postcard syntax data](vendor/README.md) for the built-in RTON editor.
Use a new output directory when building another copy of the site.
On macOS, if `llvm-ar` is not installed system-wide, pass the one provided by
`rustup component add llvm-tools`: `$(rustc --print target-libdir)/../bin/llvm-ar`.

To test the packaged Web app:

```bash
npm --prefix scripts/ui-tests ci
(cd scripts/ui-tests && npx playwright install chromium webkit)
bash scripts/ui-tests/build-nsh-fixtures.sh
dist=target/nsh-web-pages/LawnForge
bash scripts/ui-tests/test-nsh-web.sh all --dist "$dist"
```

`--dist` starts a temporary loopback server at an unused port and serves the
package under its directory name, like GitHub Pages. Omit `--dist` to use a
server that is already running; pass its package base path with a trailing `/`:

```bash
UI_TEST_URL=http://127.0.0.1:8097/LawnForge/ bash scripts/ui-tests/test-nsh-web.sh
```

The default `all` runs all suites on Chromium and WebKit. CI uses the same Web
package and fixtures on Linux Chromium (`LIBGL_ALWAYS_SOFTWARE=1`) and macOS
WebKit, where PAM export Workers can create a graphics context.
Use `smoke`, `rsb`, or `rton` for a smaller group, or pass a suite name such as
`nsh-context-menu-parity`. `--list` prints the suite groups. Set
`NSH_TEST_BROWSER=chromium` or `webkit` to use one engine (`NSH_TEST_ENGINE`
is an alias). If you generate fixtures with a custom `NSH_FIXTURE_ROOT`, pass
the same value to the test command; the default is the repository's `target/`.

The tool drawer tests cover desktop docking, the narrow-screen modal, and
keyboard focus restoration. To review the default tool and shell pages against
the Dioxus migration baseline (`7eafbb4`), serve the baseline separately and run:

```bash
LEGACY_UI_TEST_URL=http://127.0.0.1:8098/ \
UI_TEST_URL=http://127.0.0.1:8097/LawnForge/ \
NSH_SCREENSHOT_DIR=target/nsh-parity-review \
  node scripts/ui-tests/capture-nsh-parity.cjs
```

Use a fresh screenshot directory. The capture groups screenshots by browser,
viewport, theme, and app. Each group's `capture.json` records geometry and
page or asset errors. This is for visual review and does not replace the
interaction tests.
Set `NSH_PARITY_DRAWER_RATIO=0.35` to compare both builds with the same saved
tool-handle position. This avoids measuring the Dioxus startup script's
transient position as a stable layout difference.

After running `build-nsh-fixtures.sh`, set `NSH_PARITY_FIXTURES=target` (or
the `NSH_FIXTURE_ROOT` you used) to also capture all 14 workspaces with the
same sample payloads open in both apps. These comparisons use fresh browser
contexts and never modify the input files. `NSH_PARITY_LAYOUT=wide-dark`,
`wide-light`, `narrow-dark` or `narrow-light` optionally selects one layout.
Use `NSH_PARITY_LOCALE=zh-CN` to compare the Simplified Chinese UI instead
of the default `en-US`. Use a new output directory for each locale.

For the optional real-archive test, pass two existing RSB files with different
names. It drops the second file on the Resource Manager, checks that both tabs
stay browsable, and measures frame gaps and bounded reads. The test does not
write to either input or retain a downloaded copy. Set `RSB_REAL_EDIT_ID` to a
unique editable resource ID in the first archive to also rename that definition
and verify it in the rebuilt archive, entirely in the browser.

```bash
UI_TEST_URL=http://127.0.0.1:8097/LawnForge/ RSB_TEST_SCOPE=real \
  RSB_REAL_FIRST=/path/to/first.rsb RSB_REAL_SECOND=/path/to/second.rsb \
  npm --prefix scripts/ui-tests run test:nsh-rsb
```

Set `RSB_TEST_SCOPE=interaction` to exercise list and icon views, recursive
selection and ZIP export, cancellation, and locating a sprite's physical
atlas with the small generated fixture. A single selected resource is
exported directly; ZIPs for multiple resources preserve their logical paths.

In the Resource Manager, **导入清单** accepts RTON, NEWTON, or JSON. The
import applies only to that archive tab's resource mapping; it does not change
the RSB or its built-in manifests. `RSB_TEST_SCOPE=import` checks the mapping,
invalid files, tab isolation, and byte-exact Save As.

The physical RSG browser can add ordinary files and replace, rename, or delete
existing files. It validates raw PTX replacements against the current dimensions
and format, and reindexes texture metadata when deleting a PTX. These operations
leave logical manifest definitions alone; use the Resource Manager to change
those. `RSB_TEST_SCOPE=physical` exercises both browser engines through reopening
the saved archive.

File browsing has a virtualized archive tree, a click-through path bar, and an
inspector (available via **属性** on narrow screens). Single-click selects an
item without unpacking; double-click or Enter opens it. Back, Forward, and Up
restore the previous path, filter, selection, and exact scroll position. The
list also keeps its position per archive tab. For a PTX, the inspector can
preview and export an original-size PNG with the current tab's Auto, RGBA, or
Apple channel order.
`RSB_TEST_SCOPE=navigation` verifies these paths, including decoded PNG pixels.

Use the secondary button, a touch hold, or the keyboard context-menu key on Web
for actions on a specific RSG, folder, file, or PTX preview. A folder's import action
targets that folder directly. The PTX preview menu can copy the displayed
image or export a full-size PNG; browser clipboard support requires a secure
context. `RSB_TEST_SCOPE=menus-scroll` verifies menu targeting, PNG contents,
and exact history and tab restoration on long virtual lists.

The full PTX and Resource Manager image previews share the original checkerboard
viewer with fit, 1:1, pointer-centered wheel zoom and bounded drag-to-pan. Its
layout and zoom survive resizing; the display scale never changes exported PNG
dimensions. PTX detail loads in the background over the available thumbnail,
and closing the preview ignores a late result. `RSB_TEST_SCOPE=viewer` checks
these paths, the compact layout, and the cropped resource PNG.
The same 1024×4 PTX fixture measures 960×720 and 89% fit in the legacy and NSH
viewers at 1440×960. AppKit uses native glyph and font rasterization.

Resource Manager previews, PNG crops, and image replacements do their pixel
work off the UI thread. The browser passes one selected source texture, not
the RSB or a decoded RGBA atlas, to a worker owned by the operation. A batch
can render multiple crops from the same decoded atlas without uploading it
again. `RSB_TEST_SCOPE=images` uses a 3072×2048 padded PTX to check response
frames during rendering, worker cleanup when closing the preview, one atlas
upload for the batch, and the changed and unchanged pixels after a fresh reopen.

Web resource batches and physical folders pass at most 4 MiB at a time to a
dedicated ZIP worker. The worker computes checksums and writes to the site's
private temporary storage where supported; otherwise it combines Blob parts.
It returns a file-backed download on the storage path without assembling a
ZIP-sized buffer in Wasm. Cancelled jobs release their worker and scratch file.
`RSB_TEST_SCOPE=zip-worker` checks both ZIP paths, transferred data, and
cancellation during a chunk and during finalization.

An optional larger regression checks two real downloads of 512 MiB and
128 MiB of payload, including ZIP CRCs and the skipped-entry report. After
starting the packaged site as above, run with Node.js 22 or later:

```sh
RSB_ZIP_SPLIT_FIXTURE_PATH="$PWD/target/rsb-zip-split.rsb" \
  cargo test --locked -p rsb-tool --lib write_zip_split_fixture_when_requested
UI_TEST_URL=http://127.0.0.1:8097/LawnForge/ RSB_TEST_SCOPE=zip-split \
  node scripts/ui-tests/nsh-rsb.cjs
```

At the archive root, the floating toolbar can create an empty RSG, replace an
RSG, rename it, change compression, or remove it. Removing a texture packet
reindexes the global PTX table without modifying untouched payloads or logical
manifest definitions. The physical item filter and **提取** work on the current
selection (Web downloads a ZIP for a directory; desktop extracts to a chosen
folder without overwriting files). `RSB_TEST_SCOPE=packets` verifies the edits
by saving and reopening the archive in both browsers. The Web save plan runs in
a Worker and reuses unchanged file ranges, also for archives over 1 GB.

Inside an RSG, the floating toolbar can create, rename, and delete folders
recursively. Empty folders are only held in the current archive tab until a
file is added. **添加文件** lets you choose between storing the original bytes
as Part 0, adding a headerless PTX as Part 1, or encoding PNG, WebP, or JPEG
as Part 1 in the background. File properties can change the archive path and
texture metadata; edits that change the texture range reindex both following
local IDs and later packets. `RSB_TEST_SCOPE=contents` verifies the paths,
texture indexes, raw bytes, and decoded PNG pixels after reopening the RSB.

The release workflow packages Linux `.deb`, macOS `.app` ZIP, Windows portable
ZIP, and a Web ZIP. On Windows, extract the entire ZIP and launch
`LawnForge.exe` with the sibling `nsh` folder intact. The workflow
checks the launcher's PE architecture and version, then starts the extracted
app on its Windows runner before uploading it. Manually running the workflow
builds artifacts for the original matrix without publishing a release or Pages.
GitHub requires the [manual workflow trigger on the default branch](https://docs.github.com/en/actions/how-tos/manage-workflow-runs/manually-run-a-workflow)
before you can select a migration branch to run.

To build either Windows ZIP without pushing a branch, use Git Bash on a
Windows machine of that architecture, with the MSVC C++ build tools and Windows
SDK installed, and the repository's submodules initialized. Verify the `host`
from `rustc -vV`: `x86_64-pc-windows-msvc` for x64 or
`aarch64-pc-windows-msvc` for ARM64.

```bash
nsh_arch=x86_64; artifact_arch=x86_64  # ARM64: nsh_arch=arm64; artifact_arch=aarch64
export PATH="$(bash scripts/install-nsh.sh windows "$nsh_arch" target/nsh-tools):$PATH"
CARGO_PROFILE_RELEASE_STRIP=symbols bash scripts/package-nsh-desktop.sh \
  windows "lawnforge-windows-$artifact_arch" v0.2.0 target/nsh-release
```

For a launch check using isolated settings, run
`./scripts/ui-tests/test-nsh-windows-package.ps1 -Archive <zip>` from PowerShell 7
in a Windows desktop session. This only checks startup; open your own sample
files in the extracted app to verify the workflows you use.

## Localization

Edit the TOML files in `app/locales/` directly: `en.toml`,
`es.toml`, `fr.toml`, `ru.toml`, and `zh.toml`. NSH loads and bundles them
at build time for desktop and Web; no translation generation step is needed.
Shared UI strings are top-level keys, with editor-specific strings under
`[rton]` and `[pam]`. Keep placeholders such as `%{tool}` intact.

The app detects the system language on first launch, falls back to English
for missing messages, and persists the language selected in Settings.
PAM strings are provided in English and Simplified Chinese.

LawnForge reads its own preferences first, then falls back to the previous
PvZ Toolkit profile. Changes are saved under LawnForge without rewriting the
old files or browser storage keys. Desktop builds also retain the older
WebView appearance import and standalone PAM and RTON editor fallbacks.
On the Web, previous settings are available on the same origin.

For isolated desktop profiles, set `LAWNFORGE_CONFIG_DIR` to an absolute
directory. The earlier `PVZ_TOOLKIT_CONFIG_DIR` variable is still accepted
when the new variable is unset. Either override disables host-profile imports.

## License

The application, internal tool crates, and reusable format crates are licensed
under AGPL-3.0-or-later. See [LICENSE](LICENSE).
