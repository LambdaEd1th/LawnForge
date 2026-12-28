# Testing LawnForge

Start with the [platform prerequisites](development.md#prerequisites) and
[NSH setup](../README.md#run). Run commands from the repository root.

## Rust and native UI

Initialize the DZip and PAM samples before checking all targets or running
the Rust tests. The format libraries run their own tests in their repositories.

```sh
git submodule update --init crates/formats/dzip-archive crates/formats/pam-codec
cargo fmt --all --check
cargo check --locked --workspace --all-targets
cargo test --locked --workspace --all-targets
```

[CI](../.github/workflows/ci.yml) also runs Clippy on the application, runtime
and tool crates. Use `cargo clippy --locked -p lawnforge --all-targets --no-deps -- -D warnings`
to check the app alone.

For macOS UI tests, give the app an isolated preferences directory so a
saved language or window size cannot affect the test. Omit `--filter RTON`
to run the full suite.

```sh
(cd app && LAWNFORGE_CONFIG_DIR="$(mktemp -d)" nsh test --target macos --headless --filter RTON)
```

For a Windows release, run the following command in a PowerShell 7 desktop
session. It extracts the ZIP and checks for a responsive window.

```powershell
./scripts/ui-tests/test-nsh-windows-package.ps1 -Archive target/nsh-release/lawnforge-windows-x86_64-v0.2.0.zip
```

On Linux, install the generated `.deb` together with `dbus-daemon`,
`gstreamer1.0-tools`, `x11-utils`, `xauth` and `xvfb`. Use the path to the
same package for the launch test.

```sh
xvfb-run -a -s '-screen 0 1600x960x24' dbus-run-session -- \
  bash scripts/ui-tests/test-nsh-linux-package.sh target/nsh-release/lawnforge-linux-x86_64-v0.2.0.deb
```

## Browser tests

Check the NSH loader patch and the test configuration with Python 3 and
Node.js 22 or newer.

```sh
python3 -B scripts/ui-tests/test-nsh-web-loader.py
node --test scripts/ui-tests/web-test-config.test.cjs
```

For browser tests, build [the Web package](../README.md#web), install the
test dependencies and generate the synthetic fixtures.

```bash
git submodule update --init crates/formats/pam-codec
npm --prefix scripts/ui-tests ci
(cd scripts/ui-tests && npx playwright install chromium webkit)
bash scripts/ui-tests/build-nsh-fixtures.sh
bash scripts/ui-tests/test-nsh-web.sh all --dist target/nsh-web-pages/LawnForge
```

`--dist` runs a temporary loopback server under the package directory name.
For an existing server, include the trailing slash in the URL.

```bash
UI_TEST_URL=http://127.0.0.1:8097/LawnForge/ bash scripts/ui-tests/test-nsh-web.sh smoke
```

- Use `--list` to see the groups. Replace `all` with `smoke`, `rsb`, `rton`
  or a suite name such as `nsh-dashboard` or `nsh-rton-hex-grid-parity`.
- Use `nsh-workspace-panels` to check divider dragging, keyboard resizing
  and panel switches in PAM, RSB, PAK, DZip, NEWTON, BNK and RSB Patch.
- Run `nsh-other-archives` for PAK and DZip selection, filtered deletion,
  split-volume extraction and save/reopen. Use `nsh-archive-board-parity`
  to check the list-only PAK layout and DZip's list and grid.
- `NSH_TEST_BROWSER=chromium` or `NSH_TEST_BROWSER=webkit` selects one
  engine. `NSH_TEST_ENGINE` is an alias. CI uses Linux Chromium with
  `LIBGL_ALWAYS_SOFTWARE=1` and macOS WebKit for PAM's GPU export Worker.
  If PAM captures are blank on macOS, try `PLAYWRIGHT_CHROMIUM_CHANNEL=chromium`.
- `NSH_FIXTURE_ROOT` defaults to `target/`. When changing it, set the same
  value for both fixture generation and the test run.

## Visual comparisons

Serve the legacy baseline (`7eafbb4`) and the current site separately.
Choose a fresh output folder for each run.

```bash
LEGACY_UI_TEST_URL=http://127.0.0.1:8098/ \
UI_TEST_URL=http://127.0.0.1:8097/LawnForge/ \
NSH_SCREENSHOT_DIR=target/nsh-parity-review \
  node scripts/ui-tests/capture-nsh-parity.cjs
```

Each browser, viewport, theme and app gets screenshots and a `capture.json`
with geometry and load errors. Set `NSH_PARITY_FIXTURES=target` or your
custom fixture root to compare all 14 workspaces with documents open.
`NSH_PARITY_LAYOUT` accepts `wide-dark`, `wide-light`, `narrow-dark` and
`narrow-light`. Use `NSH_PARITY_LOCALE=zh-CN` for Simplified Chinese.

## RSB tests

For targeted checks, serve the site and set `RSB_TEST_SCOPE` when running
`npm --prefix scripts/ui-tests run test:nsh-rsb`.

| Scope | Coverage |
| --- | --- |
| `interaction` | Checkbox states, keyboard and range selection, grid sorting, recursive export, cancellation and atlas lookup |
| `import` | External manifests, invalid files, tab isolation and unchanged saves |
| `physical` | Physical file edits, PTX validation and reindexing after deletion |
| `selection` | RSG and file checkboxes, keyboard ranges, filtered ZIP contents, compact details and batch deletion after reopening |
| `navigation` | History, selection, scroll restoration and PNG channel order |
| `menus-scroll` | Pointer, touch and keyboard menu targeting on long lists |
| `viewer` | Zoom, pan, keyboard controls, responsive hit targets, cancellation, errors and full-resolution PNG crops |
| `images` | Background rendering, atlas reuse and image replacement |
| `zip-worker` | File-backed and in-memory ZIPs, chunk transfer and cancellation |
| `packets` | RSG creation, replacement, renaming, removal and compression |
| `contents` | Folder operations, file placement, texture ranges and reopened bytes |

The full regression uses large synthetic RSBs to check bounded reads, a failed
open followed by a successful retry, and saving after switching archives.
For two local archives with different names, the following test checks tab
switching, frame gaps and read sizes. Set `RSB_REAL_EDIT_ID` to a unique
editable resource ID in the first archive to test a definition rename and
rebuild in memory. Neither source file is modified.

```bash
UI_TEST_URL=http://127.0.0.1:8097/LawnForge/ RSB_TEST_SCOPE=real \
  RSB_REAL_FIRST=/path/to/first.rsb RSB_REAL_SECOND=/path/to/second.rsb \
  npm --prefix scripts/ui-tests run test:nsh-rsb
```

To verify split downloads, ZIP checksums and skipped entries, generate the
larger fixture. The test downloads 512 MiB and 128 MiB of payload.

```sh
RSB_ZIP_SPLIT_FIXTURE_PATH="$PWD/target/rsb-zip-split.rsb" \
  cargo test --locked -p rsb-tool --lib write_zip_split_fixture_when_requested
UI_TEST_URL=http://127.0.0.1:8097/LawnForge/ RSB_TEST_SCOPE=zip-split \
  node scripts/ui-tests/nsh-rsb.cjs
```
