#!/usr/bin/env bash
set -euo pipefail

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
app="$repo_root/apps/toolkit-nsh"
bundle="$app/.nsh/out/Ed1th's PvZ Toolkit"

cd "$app"
"${NSH_CLI:-nsh}" package --target web

# Use the same versioned runtime used by the legacy Web build. Keep its
# module and Wasm files together so the worker also works under a Pages path.
rt="$repo_root/crates/tools/rton-tool/assets/rton/worker"
install -d "$bundle/assets/rton/worker/pkg"
install -m 644 "$rt/rton-worker-runtime.js" "$bundle/assets/rton/worker/"
install -m 644 "$rt/pkg/rton_editor_worker.js" "$rt/pkg/rton_editor_worker_bg.wasm" \
  "$bundle/assets/rton/worker/pkg/"

rsb="$repo_root/crates/tools/rsb-tool/assets/rsb/worker"
install -d "$bundle/assets/rsb/worker/pkg"
install -m 644 "$rsb/rsb-worker.js" "$bundle/assets/rsb/worker/"
install -m 644 "$rsb/pkg/rsb_preview_worker.js" "$rsb/pkg/rsb_preview_worker_bg.wasm" \
  "$bundle/assets/rsb/worker/pkg/"
