# Testing LawnForge

Start with the [platform prerequisites](development.md#prerequisites) and
[NSH setup](../README.md#run). Run commands from the repository root.

## GitHub Actions

[CI](../.github/workflows/ci.yml) runs one Linux job on pull requests and
pushes to `main` or `master`. It skips Markdown-only changes and cancels
outdated runs on the same ref. It checks formatting, lints all workspace
targets with Clippy, checks the Wasm app and tests the Web loader and test
configuration.

The [Regression tests workflow](../.github/workflows/regression.yml) runs only on request.
Choose **Actions → Regression tests → Run workflow** for the full Rust suite,
macOS input checks and packaged Web tests in Chromium and WebKit.

## Rust and native UI

Initialize the DZip and PAM samples before checking all targets or running
the Rust tests. The format libraries run their own tests in their repositories.

```sh
git submodule update --init crates/formats/dzip-archive crates/formats/pam-codec
cargo fmt --all --check
cargo check --locked --workspace --all-targets
cargo test --locked --workspace --all-targets
```

Use `cargo clippy --locked -p lawnforge --all-targets --no-deps -- -D warnings`
to check the app alone.

For macOS UI tests, use a fresh directory for LawnForge's preference files.
NSH isolates its own storage, including window placement, for each launch.
Pass `storage: await first.storage()` to the next `open` to test a restart.
Omit `--filter RTON` to run the full suite.

```sh
(cd app && LAWNFORGE_CONFIG_DIR="$(mktemp -d)" nsh test --target macos --headless --filter RTON)
```

NSH discovers `app/*.test.ts`. Keep shell checks in `App.test.ts` and
tool scenarios in `Archives.test.ts`, `Tools.test.ts`, `Pam*.test.ts` and
`Rton*.test.ts`. Reuse [editor helpers](../app/test-utils/editors.ts)
for native menu readiness and focus.

To reproduce the manual macOS job, replace `--filter RTON` with
`--filter "on resize" --filter "keeps PAM export dimensions"`. This covers
NEWTON input focus, PAM draft continuity, undo and redo, and editing export
dimensions after choosing a preset.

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

Check the NSH loader patch, Worker manifest and test configuration with
Python 3, Cargo and Node.js 22 or newer. The packaging test substitutes
small deterministic files for compiled modules.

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

[build-nsh-fixtures.sh](../scripts/ui-tests/build-nsh-fixtures.sh) runs
the `write_` tests in `rsb-tool` and [the app fixtures](../app/src/test_support/fixtures).
Set `NSH_FIXTURE_ROOT` for both generation and testing to use a separate
directory. The default is `target/`.

`--dist` runs a temporary loopback server under the package directory name.
For an existing server, include the trailing slash in the URL.

```bash
UI_TEST_URL=http://127.0.0.1:8097/LawnForge/ bash scripts/ui-tests/test-nsh-web.sh smoke
```

- Use `--list` to see the groups. Replace `all` with `smoke`, `rsb`, `rton`
  or a suite name such as `nsh-dashboard` or `nsh-rton-hex-grid-parity`.
- `nsh-workspace-motion` and `nsh-motion` advance NSH one frame at a time.
  On wide screens the workspace follows the drawer with a fixed right
  edge, including on reversal. Check that home and archive controls stay
  mounted and aligned throughout. Check that PAM, RTON and NEWTON keep
  the document area moving smoothly across dock breakpoints. Compact overlays
  leave the content in place. Reduced motion and crossings at 1200px
  apply the layout directly.
  Run `nsh-document-tabs` and `nsh-rton-tabs` to check tab
  identity and visibility when the drawer narrows the tab strip.
- `nsh-wem-live-waveform` uses the real media clock and checks both tones
  on the rendered canvas for PCM, PTADPCM, IMA ADPCM and Opus WEM files.
- Use `nsh-workspace-panels` to check divider dragging, keyboard resizing
  and panel switches in PAM, RSB, PAK, DZip, NEWTON, BNK and RSB Patch.
- `nsh-bnk-links` follows direct HIRC references across synthetic banks
  from both RSB views and a linked folder. It closes the source RSB tab
  in the physical case and compares the exported prefetch and full stream
  with the original fixture bytes.
- `nsh-launch-i18n` checks all 14 launch cards, loaded samples and RSB
  mappings in all six languages. It also checks English NEWTON
  counts and switches languages during a BNK search.
  `nsh-libraries` checks that every library card displays its version.
- `nsh-resize-focus` checks input focus, text selection and the original
  DOM node across resizes. It also covers PAM draft and undo behavior.
- `nsh-archive-worker` checks worker loading, transferred buffers, PAK and DZip
  session release and recovery after a worker failure.
- `nsh-worker-recovery` interrupts Worker entry, JavaScript and Wasm loads
  and checks that a new user action succeeds without replaying the old one.
  The entry script, module and Wasm requests must carry the same version.
- `nsh-rton-hex-worker` checks snapshot reuse, stale replies, invalid edited
  bytes, retries and cleanup when switching tabs or closing Hex search.
- `nsh-i18n` checks language changes, saved preferences, malformed NEWTON,
  Particle and REANIM inputs, and mixed valid and invalid SMF and WEM
  imports in all six languages. Keep file names and parser locations in the
  notices. Use `--filter "localizes conversion errors"` in the macOS suite
  for the corresponding native jobs.
- Run `nsh-animation` to check Particle, Trail and REANIM in Chromium and WebKit.
  The generated fixtures exercise PS3/Xbox 360 byte order, a zlib-wrapped
  REANIM, XML source export and PAK/RSB handoffs. Keep test data synthetic.
- Run `nsh-other-archives` for PAK and DZip selection, filtered deletion,
  split-volume extraction and save/reopen. It also checks that the PAK
  editor rejects a ZIP export renamed to `.pak`. Use `nsh-archive-board-parity`
  to check the list-only PAK layout and DZip's list and grid.
- `nsh-archive-entries` opens the same synthetic files in PAK, DZip and both
  RSB views. It checks all eleven destinations, including the full path
  from an archive through BNK to WEM Audio, read-only text
  and Hex menus, copy and byte-for-byte downloads, image pixels in both
  the clipboard and PNG export, object URL cleanup, audio playback, PAM
  companions, selection on return and nested archive exclusion.
  `nsh-audio` covers BNK embedded media, Opus preview inside a PAK,
  WEM codec detection after archive handoffs, WAV to Opus encoding and
  byte-for-byte Ogg Opus rewrapping. Rebuild the fixtures after changing
  [archives.rs](../app/src/test_support/fixtures/archives.rs) or
  [audio.rs](../app/src/test_support/fixtures/audio.rs).
- `NSH_TEST_BROWSER=chromium` or `NSH_TEST_BROWSER=webkit` selects one
  engine. `NSH_TEST_ENGINE` is an alias. The manual workflow uses Linux
  Chromium with `LIBGL_ALWAYS_SOFTWARE=1` and macOS WebKit for PAM's GPU
  export Worker.
  If PAM captures are blank on macOS, try `PLAYWRIGHT_CHROMIUM_CHANNEL=chromium`.
- `NSH_FIXTURE_ROOT` defaults to `target/`. When changing it, set the same
  value for both fixture generation and the test run.

### RSB ZIP boundary

Run this optional large test on a machine with enough disk space for
640 MiB of downloads. It checks CRCs, a 512 MiB first part, the skipped
entry report and cancellation during the second part.

```bash
export NSH_FIXTURE_ROOT="${NSH_FIXTURE_ROOT:-$PWD/target}"
RSB_ZIP_SPLIT_FIXTURE_PATH="$NSH_FIXTURE_ROOT/rsb-zip-split.rsb" \
  cargo test --locked -p rsb-tool --lib write_zip_split_fixture_when_requested
RSB_TEST_SCOPE=zip-split bash scripts/ui-tests/test-nsh-web.sh nsh-rsb \
  --dist target/nsh-web-pages/LawnForge
```

### Archive search benchmark

Run the benchmark separately on an idle machine. The optional fixture has
50,000 files in a fixed, shuffled order. Use the same fixture, viewport and
browser versions to compare packages.

```bash
NSH_ARCHIVE_BENCH=1 bash scripts/ui-tests/build-nsh-fixtures.sh
bash scripts/ui-tests/test-nsh-web.sh archive-bench --dist target/nsh-web-pages/LawnForge
```

The report shows three runs and their median per browser. `openMs` covers
the drop through search focus. `openGapMs` measures the longest interval
between animation frames during opening. `firstSearchGapMs` measures the
first broad search, including index creation. `repeatGapMs` is the median
of the longest frame intervals for 15 further queries that match every file.
These measurements have no CI threshold.

## UI screenshots

Serve the packaged site and choose a new output directory for each run.

```bash
UI_TEST_URL=http://127.0.0.1:8097/LawnForge/ \
NSH_SCREENSHOT_DIR=target/nsh-review \
  node scripts/ui-tests/capture-nsh.cjs
```

Each browser and layout gets shell and workspace screenshots plus a
`capture.json` with geometry and load errors. Set `NSH_FIXTURE_ROOT=target`
or your custom fixture root to also capture all 14 tools with documents open.
Limit the run with `NSH_TEST_BROWSER=chromium` or `webkit` and
`NSH_CAPTURE_LAYOUT` (`wide-dark`, `wide-light`, `narrow-dark` or `narrow-light`).
Use `NSH_CAPTURE_LOCALE` to select a supported locale such as `zh-CN` or `zh-TW`.

## RSB tests

[nsh-rsb.cjs](../scripts/ui-tests/nsh-rsb.cjs) selects the scenarios in
[scripts/ui-tests/rsb/](../scripts/ui-tests/rsb). Keep a single suite entry
in the Web test list. For targeted checks, serve the site and set
`RSB_TEST_SCOPE` when running
`npm --prefix scripts/ui-tests run test:nsh-rsb`.

| Scope | Coverage |
| --- | --- |
| `action-layout` | Archive action controls across viewport sizes |
| `editor-layout` | Resource editor resizing, input focus and scrolling |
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
| `china` | China v4 raw manifests, equal-sized Zstandard textures, bounded Worker edits, paired manifest checks, save cancellation and manual profile selection after reopening |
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
