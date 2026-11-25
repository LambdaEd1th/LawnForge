#!/usr/bin/env bash
set -euo pipefail

# Pin the build tool itself, not a moving installer URL.
version=0.7.0
if [[ $# != 3 ]]; then
  echo "usage: $0 <linux|macos|windows> <x86_64|arm64> <tool-directory>" >&2
  exit 2
fi
case "$1-$2" in
  linux-x86_64) sha=d281bfa3d93d84e9831e1a97dfdb63104329fcc87a0a48c78db5aeabb00c0073 ;;
  linux-arm64) sha=8392ec026bd32d1554b22f5ae8b574abcb746b502bc6ac93bcdca1436fdbbffc ;;
  macos-x86_64) sha=d05bece7a99a043c6463d1ba28a923e188fb539110514fde9da6775c6b269dab ;;
  macos-arm64) sha=5b2e5385e09a65ed63b178a8dd9cef03a9dcab204d2efc942300e0c5baea3853 ;;
  windows-x86_64) sha=1c6ef86afe754198209fd452625f20f32077ecfca3a4431f960a411b0e51d8f3 ;;
  windows-arm64) sha=dbbc3063c71f2b5762a4c65bbcbe6a855f6adf4aa56ccc4479b0b96c5fcfa4e8 ;;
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
