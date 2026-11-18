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
