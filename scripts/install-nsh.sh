#!/usr/bin/env bash
set -euo pipefail

# Pin the build tool itself, not a moving installer URL.
version=0.6.0
if [[ $# != 3 ]]; then
  echo "usage: $0 <linux|macos|windows> <x86_64|arm64> <tool-directory>" >&2
  exit 2
fi
case "$1-$2" in
  linux-x86_64) sha=19d360eb8dd1ba8847a3b3ad06082f6f3705eb04ae8178357a8cdad31880f0d9 ;;
  linux-arm64) sha=dc6426c152ea600337451afc1e8e81531823309951be35cde3d91928eeaa7379 ;;
  macos-x86_64) sha=fc764318cdbd70f488676afe007186e0748bbe54fa7c866b6d9bce6be16a3eb5 ;;
  macos-arm64) sha=b2a8370c8b44ca6059d2d8665b48b08472a4fee3956813b99223f4e3ce5491d9 ;;
  windows-x86_64) sha=6ae2e430d84cfe5fcb1d2ab25e56c2685eaaa4abc963c93b52263f435791ebb1 ;;
  windows-arm64) sha=59f5c61dfed78198189e95b4906cd94c7d2b9176438cb1f252e556c08be4d3e7 ;;
  *) echo "Unsupported NSH build host: $1-$2" >&2; exit 2 ;;
esac
platform="$1"
arch="$2"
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
if [[ $suffix == zip ]]; then unzip -q "$asset"; else tar -xzf "$asset"; fi
bin="$install_dir/nsh/bin"
command="$bin/nsh"
if [[ $platform == windows ]]; then command="$command.exe"; fi
"$command" --version >&2
printf '%s\n' "$bin"
