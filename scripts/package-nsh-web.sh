#!/usr/bin/env bash
set -euo pipefail

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
app="$repo_root/app"
name="LawnForge"
if [[ $# -gt 1 ]]; then
  echo "usage: $0 [new-site-directory]" >&2
  exit 2
fi
mkdir -p "$repo_root/target"
work="$(mktemp -d "$repo_root/target/nsh-web-package.XXXXXX")"
# Workers are staged separately from the final site. Dispose of the
# private staging area on success, early argument errors and failed builds.
trap 'rm -rf -- "$work"' EXIT
out="$app/.nsh/out"
if [[ $# == 1 ]]; then
  mkdir -p "$(dirname -- "$1")"
  site="$(cd "$(dirname -- "$1")" && pwd -P)/$(basename -- "$1")"
  if [[ -e $site || -L $site ]]; then
    echo "Not overwriting an existing site directory: $site" >&2
    exit 2
  fi
  out="$work/site"
fi
bundle="$out/$name"

# Build the Workers used by NSH. PAM's live stage already ships in the NSH Web
# runtime, but renders its exports in a separate Worker. Stage the loaders
# next to the wasm-bindgen modules so URLs work below a Pages path.
build_worker() {
  local tool="$1" entry="$2" module="$3"
  local crate="${4:-$tool/worker}"
  local output="$work/assets/$tool/worker"
  local source="${5:-$repo_root/crates/tools/$tool-tool/assets/$tool/worker}"
  "${WASM_PACK:-wasm-pack}" build "$repo_root/crates/runtime/$crate" \
    --target web --release --out-dir "$work/$module" --out-name "$module" --locked
  install -d "$output/pkg"
  install -m 644 "$source/$entry.js" "$output/"
  install -m 644 "$work/$module/$module.js" "$work/$module/${module}_bg.wasm" "$output/pkg/"
}

install -d "$work/assets"
install -m 644 "$repo_root/crates/runtime/worker/worker-runtime.js" "$work/assets/"
build_worker rton rton-worker-runtime rton_editor_worker
build_worker pam pam-worker pam_editor_worker
build_worker rsb rsb-worker rsb_preview_worker
build_worker rsb rsb-catalog-worker rsb_catalog_worker rsb/catalog-worker
install -m 644 "$repo_root/crates/tools/rsb-tool/assets/rsb/worker/rsb-zip-worker.js" "$work/assets/rsb/worker/"
build_worker rsb-patch rsb-patch-worker rsb_patch_worker
build_worker smf smf-worker smf_worker
build_worker compiled-text compiled-text-worker compiled_text_worker
build_worker wem wem-worker wem_audio_worker
build_worker archive archive-worker archive_worker archive/worker "$repo_root/crates/runtime/archive/worker"

args=(--target web --out "$out")
if [[ -n ${NSH_WEB_VERSION:-} ]]; then args+=(--app-version "$NSH_WEB_VERSION"); fi
bash "$repo_root/scripts/package-nsh-app.sh" "${args[@]}"
python3 "$repo_root/scripts/patch-nsh-web-loader.py" "$bundle"
install -d "$bundle/assets"
cp -R "$work/assets/." "$bundle/assets/"
touch "$bundle/.nojekyll"
if [[ $# == 1 ]]; then
  mv -- "$bundle" "$site"
  bundle="$site"
fi
printf '%s\n' "$bundle"
