#!/usr/bin/env bash
set -euo pipefail

repo="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd -P)"
cd "$repo/apps/toolkit-nsh"

# NSH 0.11 packages from rust-describe; rust is for run/dev/test. Seed the
# packaging resolver with the same versions as the app and Web Workers.
launcher_lock=.nsh/rust-describe/Cargo.lock
install -d "$(dirname "$launcher_lock")"
install -m 644 "$repo/Cargo.lock" "$launcher_lock"
"${NSH_CLI:-nsh}" package "$@"

# A copy of the app lock by itself proves nothing. Make sure NSH actually
# resolved its generated crates here before checking the resulting graph.
if ! grep -Fqx 'name = "nsh-app-toolkit-nsh-describe"' "$launcher_lock"; then
  echo "NSH did not resolve its packaging workspace at $launcher_lock" >&2
  exit 1
fi
if grep -Eq '^name = "bincode(-|")' "$launcher_lock"; then
  echo "The NSH packaging workspace depends on bincode: $launcher_lock" >&2
  exit 1
fi
