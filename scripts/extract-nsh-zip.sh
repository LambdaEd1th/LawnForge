#!/usr/bin/env bash
set -euo pipefail

# Git Bash on the Windows runners does not ship unzip. Pass native paths
# separately from the PowerShell command, including when the workspace has spaces.
if command -v cygpath >/dev/null 2>&1 && command -v pwsh >/dev/null 2>&1; then
  NSH_ZIP_PATH="$(cygpath -aw "$1")"
  NSH_ZIP_DEST="$(cygpath -aw "$2")"
  export NSH_ZIP_PATH NSH_ZIP_DEST
  exec pwsh -NoProfile -NonInteractive -Command \
    'Expand-Archive -LiteralPath $env:NSH_ZIP_PATH -DestinationPath $env:NSH_ZIP_DEST -ErrorAction Stop'
fi

# Allow inspecting a prebuilt Windows bundle on macOS or Linux.
exec unzip -q "$1" -d "$2"
