#!/usr/bin/env bash
set -euo pipefail

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
app="$repo_root/apps/toolkit-nsh"
bundle="$app/.nsh/out/Ed1th's PvZ Toolkit"

cd "$app"
"${NSH_CLI:-nsh}" package --target web

# Use the same versioned runtime used by the legacy Web build. Keep its
# module and Wasm files together so the worker also works under a Pages path.
install_worker() {
  local tool="$1" entry="$2" module="$3"
  local source="$repo_root/crates/tools/$tool-tool/assets/$tool/worker"
  local output="$bundle/assets/$tool/worker"
  install -d "$output/pkg"
  install -m 644 "$source/$entry.js" "$output/"
  install -m 644 "$source/pkg/$module.js" "$source/pkg/${module}_bg.wasm" "$output/pkg/"
}

install_worker rton rton-worker-runtime rton_editor_worker
install_worker rsb rsb-worker rsb_preview_worker
install_worker rsb-patch rsb-patch-worker rsb_patch_worker
install_worker smf smf-worker smf_worker
install_worker compiled-text compiled-text-worker compiled_text_worker
install_worker wem wem-worker wem_audio_worker
