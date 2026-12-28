# LawnForge

LawnForge (草坪工坊) is a desktop and Web app by Ed1th for inspecting, editing
and converting Plants vs. Zombies resources. Built with Rust and Native
Shell (NSH), all 14 tools process your files locally.

[Open the Web app](https://lambdaed1th.github.io/LawnForge/) ·
[Download for Linux, macOS or Windows](https://github.com/LambdaEd1th/LawnForge/releases) ·
[Tool guide](docs/tools.md)

## Tools

| Workspace | Supported formats |
| --- | --- |
| Archives | RSB/RSG, RSB Patch, PAK, DZip |
| Data | SMF, Compiled Text, Crypt-Data, RTON, NEWTON |
| Animation | PAM, Particle, REANIM |
| Audio | WEM, BNK |

Drop a file on **Home** or choose **Open files**. Select a PAM with its PNGs,
or a DZip archive with its numbered volumes. Use **Open with** to choose an
editor for ambiguous files such as JSON.

Press **Ctrl+K** to find a tool or **Ctrl+Shift+P** to switch documents. On
macOS use **⌘K** or **⌘⇧P**. Tabs keep their edits while you switch tools.
Save your work before closing the app or reloading the page.

## Run

Use stable Rust and initialize the submodules. Install the [platform
dependencies](docs/development.md#prerequisites) and the pinned NSH CLI.
The example uses Apple silicon. For other hosts replace `macos arm64` with
your platform (`linux`, `macos` or `windows`) and architecture (`x86_64` or `arm64`).

```bash
git submodule update --init --recursive
export PATH="$(bash scripts/install-nsh.sh macos arm64 target/nsh-tools):$PATH"
(cd app && nsh run)
```

### Web

After the setup above, install Python 3, Clang and LLVM with WebAssembly support.
Use a fresh output directory for each build.

```bash
rustup target add wasm32-unknown-unknown
export PATH="$(bash scripts/install-nsh-web-tools.sh):$PATH"
CC_wasm32_unknown_unknown=clang AR_wasm32_unknown_unknown=llvm-ar \
  bash scripts/package-nsh-web.sh target/nsh-web-pages/LawnForge
python3 -m http.server 8097 --bind 127.0.0.1 --directory target/nsh-web-pages
```

Open [the local app](http://127.0.0.1:8097/LawnForge/). The script packages
the NSH site and its Web Workers under the same path as GitHub Pages.

## Development

- [Project layout and reusable Rust libraries](docs/development.md#project-layout)
- [Native and browser tests](docs/testing.md)
- [Release packages and GitHub Pages](docs/development.md#releases)
- [Contributor guidelines](AGENTS.md)

## License

LawnForge and its Rust libraries use [AGPL-3.0-or-later](LICENSE).
