# Postcard syntax bundles

NSH 0.11.0 uses `syntect` 5.3.0 and `two-face` 0.4.5 for its built-in
editor and text views. These copies contain the library sources and licenses
from those crates.io releases. The application and the independent NSH
launcher workspaces both pick them up from [Cargo config](../.cargo/config.toml).

Only the syntax dump codec changed. A dump contains `STPC\x01` followed by
Postcard data; compressed dumps put both inside the existing zlib stream.
The conversion includes the inner, lazily decoded grammar contexts and themes.
No user documents, preferences, or resource files use these dumps.

Desktop builds embed the converted two-face grammar. The NSH CLI also packages
it as a content-addressed Web asset from the resolved dependencies, so Web
highlights keep using the stock lazy loader. The
[`scripts/package-nsh-web.sh`](../scripts/package-nsh-web.sh) build verifies that
the generated site has the grammar matching its runtime. Both the Web and
[desktop](../scripts/package-nsh-desktop.sh) packagers reject a generated
launcher lockfile that brings back `bincode`.
Remove the local patches and Web asset validation together when an upstream
release can replace them.

## Reproducing the assets

The preconverted files are checked in. Normal builds do not need this step.
Fetch the original pinned releases with `cargo info --registry crates-io
syntect@5.3.0` and `cargo info --registry crates-io two-face@0.4.5`. Set
`syntect_src` and `two_face_src` to the absolute paths of those *unmodified*
registry source directories. From the Toolkit root:

```sh
repo="$PWD"
stage="$(mktemp -d)"
cp -R "$syntect_src" "$stage/syntect"
(
  cd "$stage/syntect"
  patch -p1 -i "$repo/vendor/migrate-syntax-dumps.patch"
  cargo run --release --no-default-features --features parsing,regex-fancy,metadata \
    --bin postcard-probe -- "$syntect_src" "$two_face_src" "$stage/converted"
)
```

Only convert the trusted published assets. The isolated one-off converter
uses the old codec to read them and compares scope operations before and after
conversion. The `.packdump` and `.themedump` outputs belong in `syntect/assets/`;
the `.bin` outputs belong in `two-face/generated/`.
