#!/usr/bin/env bash
set -euo pipefail

repo="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd -P)"
root="${NSH_WASM_TOOLS_DIR:-$repo/target/nsh-wasm-tools}"
mkdir -p "$root/bin"
root="$(cd "$root" && pwd -P)"
export PATH="$root/bin:$PATH"
pack_version=0.15.1
bindgen_version="$(awk '
  /^name = "wasm-bindgen"$/ { bindgen = 1; next }
  bindgen && /^version = / { gsub(/"/, "", $3); print $3; bindgen = 0 }
' "$repo/Cargo.lock")"
[[ $bindgen_version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]

if [[ $(wasm-pack --version 2>/dev/null || true) != "wasm-pack $pack_version" ]]; then
  cargo install wasm-pack --locked --version "=$pack_version" --root "$root" >&2
fi
if [[ $(wasm-bindgen --version 2>/dev/null || true) != "wasm-bindgen $bindgen_version" ]]; then
  cargo install wasm-bindgen-cli --locked --version "=$bindgen_version" --root "$root" >&2
fi
printf '%s\n' "$root/bin"
