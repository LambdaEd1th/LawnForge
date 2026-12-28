# Repository Guidelines

## Project Structure

LawnForge is a Rust workspace for a Native Shell (NSH) desktop and Web app.

- `app/src/` contains the shell, shared controls in `ui/`, and editor views in `workspaces/`. Store artwork in `app/assets/` and translations in `app/locales/*.toml`. Preserve placeholders such as `%{tool}`.
- `crates/formats/` holds submodules for library development and test samples. Cargo uses pinned GitHub revisions. Keep the libraries independent of LawnForge runtime, tool, and UI crates.
- `crates/runtime/` holds editor cores, renderers, and Web Workers. Put document models and processing services in `crates/tools/<feature>-tool/`.

## Build and Development

Use stable Rust. Follow the [setup instructions](README.md#run) to install platform dependencies and the pinned NSH CLI. Before checking all targets or running tests, fetch the samples with `git submodule update --init crates/formats/dzip-archive crates/formats/pam-codec`.

- `cargo build --locked` builds the desktop app by default.
- `(cd app && nsh run)` launches the development host.
- `cargo check --locked --workspace --all-targets` checks all crates and test targets.
- `cargo check --locked -p lawnforge --target wasm32-unknown-unknown` checks the Web app.

## Coding Style

Use Rust 2024, four-space indentation, `snake_case` for modules and functions, and `UpperCamelCase` for types. Declare shared app, runtime, and tool dependencies in the root `[workspace.dependencies]` table.

Run `cargo fmt --all --check`. CI treats workspace Clippy warnings as errors. To lint one package, run `cargo clippy --locked -p rsb-tool --all-targets --no-deps -- -D warnings`.

## Testing

Run `cargo test --locked --workspace --all-targets` for the full Rust suite or `cargo test --locked -p rsb-tool` for one crate. Put `#[test]` unit tests beside the code and integration tests in the crate’s `tests/` directory. Name tests after observable behavior, such as `normalizes_added_archive_paths`. CI sets no minimum coverage percentage.

- Run `app/*.test.ts` from `app/` with `LAWNFORGE_CONFIG_DIR` set to the absolute path of a fresh directory. On macOS, use `nsh test --target macos --headless --filter RTON` to exercise AppKit input and scrolling offscreen.
- For Chromium and WebKit, [prepare the Web package and Playwright fixtures](docs/testing.md#browser-tests), then run `bash scripts/ui-tests/test-nsh-web.sh all --dist target/nsh-web-pages/LawnForge`. If PAM screenshots are blank on macOS, set `PLAYWRIGHT_CHROMIUM_CHANNEL=chromium` to use the full Chromium browser.

## Commits and Pull Requests

Use imperative subjects such as `Measure BNK toolbar layout within a single animation frame`. Explain compatibility changes in the body.

Describe the affected tools, link relevant issues, and list checks run. Include screenshots for visible changes and identify any updated submodule revisions.
