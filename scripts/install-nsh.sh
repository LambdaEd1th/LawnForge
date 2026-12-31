#!/usr/bin/env bash
set -euo pipefail

# Pin the build tool itself, not a moving installer URL.
version=0.11.0
if [[ $# != 3 ]]; then
  echo "usage: $0 <linux|macos|windows> <x86_64|arm64> <tool-directory>" >&2
  exit 2
fi
case "$1-$2" in
  linux-x86_64) sha=518c8536ce9c4bbcf47b5827af70404027a2bb7d287c05f1537d0dbbdd4dc287 ;;
  linux-arm64) sha=c2b75bdb91ee7eb65af74b26f2a74f7e446e73c6675ef7db9666caea1b7040de ;;
  macos-x86_64) sha=dea350654299c81bfbaf2bfbad4a9bbc870e565da49b327f8e489cd38c0370b2 ;;
  macos-arm64) sha=0a226c02f5fed9f2259394f8aabd0ffb5bbdbdf226711ea4be429639ca91761c ;;
  windows-x86_64) sha=3872f4cb9644823488c3324f5f98fb683cda577813d0f3163d3d110a228822f6 ;;
  windows-arm64) sha=425ea7ea32e07f5eeb23071ad9d3536fe89c641dca3e382cf2bea0f8783706ed ;;
  *) echo "Unsupported NSH build host: $1-$2" >&2; exit 2 ;;
esac
platform="$1"
arch="$2"
scripts="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd -P)"
mkdir -p "$3"
tools_dir="$(cd "$3" && pwd -P)"
install_dir="$(mktemp -d "$tools_dir/native-shell-$version.XXXXXX")"
cd "$install_dir"
suffix=tar.gz
if [[ $platform == windows ]]; then suffix=zip; fi
asset="nsh-$platform-$arch.$suffix"
curl --fail --silent --show-error --location --retry 3 --max-time 120 \
  "https://github.com/longbridge/nsh/releases/download/v$version/$asset" -o "$asset"
if command -v sha256sum >/dev/null 2>&1; then
  printf '%s  %s\n' "$sha" "$asset" | sha256sum -c - >&2
else
  printf '%s  %s\n' "$sha" "$asset" | shasum -a 256 -c - >&2
fi
if [[ $suffix == zip ]]; then
  bash "$scripts/extract-nsh-zip.sh" "$asset" .
else
  tar -xzf "$asset"
fi
bin="$install_dir/nsh/bin"
command="$bin/nsh"
if [[ $platform == windows ]]; then command="$command.exe"; fi
"$command" --version >&2
printf '%s\n' "$bin"
