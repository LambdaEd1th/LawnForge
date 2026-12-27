#!/usr/bin/env bash
set -euo pipefail

repo="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd -P)"
cd "$repo/app"

# NSH 0.11 packages from rust-describe; rust is for run/dev/test. Seed the
# packaging resolver with the same versions as the app and Web Workers.
launcher_lock=.nsh/rust-describe/Cargo.lock
install -d "$(dirname "$launcher_lock")"
install -m 644 "$repo/Cargo.lock" "$launcher_lock"
exec "${NSH_CLI:-nsh}" package "$@"
