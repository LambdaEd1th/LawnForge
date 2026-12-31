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

# Stamp the Rust entry URLs with the same content revision as the staged
# loaders, shared runtime and Wasm modules. NSH still owns the host build.
LAWNFORGE_WORKER_VERSION="$(python3 "$repo_root/scripts/stage-nsh-workers.py" "$work")"
export LAWNFORGE_WORKER_VERSION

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
