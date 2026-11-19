#!/usr/bin/env bash
set -euo pipefail

# Produce the same outer formats and names as the previous release matrix.
# Setting NSH_DESKTOP_BUNDLE_DIR reuses an existing NSH package, e.g. for
# inspecting Debian metadata without rebuilding the Rust executable.
if [[ $# != 4 ]]; then
  echo "usage: $0 <linux|macos|windows> <artifact-name> <vSEMVER-tag> <output-directory>" >&2
  exit 2
fi
platform="$1"
artifact="$2"
tag="$3"
[[ $platform == linux || $platform == macos || $platform == windows ]]
[[ $artifact =~ ^[A-Za-z0-9][A-Za-z0-9_-]*$ ]]
[[ $tag =~ ^v[0-9]+\.[0-9]+\.[0-9]+([.+-][0-9A-Za-z.+-]+)?$ ]]
version="${tag#v}"
repo="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd -P)"
name="Ed1th's PvZ Toolkit"
id=io.github.lambdaed1th.pvz-toolkit
mkdir -p "$4"
out="$(cd "$4" && pwd -P)"
mkdir -p "$repo/target"

if [[ -n ${NSH_DESKTOP_BUNDLE_DIR:-} ]]; then
  bundle="$(cd "$NSH_DESKTOP_BUNDLE_DIR" && pwd -P)"
else
  bundle="$(mktemp -d "$repo/target/nsh-$platform-package.XXXXXX")"
  (
    cd "$repo/apps/toolkit-nsh"
    # NSH builds its launcher in a separate generated Cargo workspace.
    # Seed its resolver with the versions already reviewed for the app.
    install -d .nsh/rust
    install -m 644 "$repo/Cargo.lock" .nsh/rust/Cargo.lock
    "${NSH_CLI:-nsh}" package --target "$platform" --app-version "$version" --out "$bundle"
  )
fi

check_metadata() {
  local metadata="$1"
  if [[ $metadata != *"\"id\":\"$id\""* || $metadata != *"\"version\":\"$version\""* ]]; then
    echo "The packaged application does not have the expected identifier or version" >&2
    exit 1
  fi
}

check_windows_launcher() (
  local archive="$1" machine
  case "$artifact" in
    *-x86_64) machine=6486 ;; # IMAGE_FILE_MACHINE_AMD64
    *-aarch64) machine=64aa ;; # IMAGE_FILE_MACHINE_ARM64
    *) echo "Windows artifact must end in -x86_64 or -aarch64: $artifact" >&2; return 1 ;;
  esac
  # NSH 0.6 preserves valid characters, including spaces and apostrophes,
  # in the Windows launcher name. Inspect the member users will extract.
  local check_dir launcher offset header
  check_dir="$(mktemp -d "$repo/target/nsh-pe-check.XXXXXX")"
  launcher="$check_dir/launcher.exe"
  trap 'rm -f -- "$launcher"; rmdir -- "$check_dir"' EXIT
  unzip -p "$archive" "$name/$name.exe" > "$launcher"
  if [[ "$(od -An -tx1 -N2 "$launcher" | tr -d '[:space:]')" != 4d5a ]]; then
    echo "The packaged Windows launcher is not an MZ executable" >&2
    return 1
  fi
  offset="$(od -An -tu4 -j60 -N4 "$launcher" | tr -d '[:space:]')"
  if [[ ! $offset =~ ^[0-9]+$ || $offset -lt 64 ]]; then
    echo "The packaged Windows launcher has an invalid PE header offset" >&2
    return 1
  fi
  header="$(od -An -v -tx1 -j "$offset" -N26 "$launcher" | tr -d '[:space:]')"
  if [[ ${header:0:12} != "50450000$machine" || ${header:48:4} != 0b02 ]]; then
    echo "The packaged Windows PE32+ launcher does not match $artifact" >&2
    return 1
  fi
)

case "$platform" in
  macos)
    app="$bundle/$name.app"
    codesign --verify --deep --strict "$app"
    [[ "$(/usr/libexec/PlistBuddy -c 'Print :CFBundleIdentifier' "$app/Contents/Info.plist")" == "$id" ]]
    [[ "$(/usr/libexec/PlistBuddy -c 'Print :CFBundleShortVersionString' "$app/Contents/Info.plist")" == "$version" ]]
    path="$out/$artifact-app-$tag.zip"
    ditto -c -k --sequesterRsrc --keepParent "$app" "$path"
    ;;
  windows)
    # Include the nsh/ directory next to its executable, not just the PE.
    archive="$bundle/$name.zip"
    unzip -tq "$archive" >&2
    check_windows_launcher "$archive"
    check_metadata "$(unzip -p "$archive" "$name/nsh/app.json")"
    path="$out/$artifact-$tag.zip"
    install -m 644 "$archive" "$path"
    ;;
  linux)
    app="$bundle/$name"
    test -x "$app/Ed1thsPvZToolkit"
    check_metadata "$(<"$app/nsh/app.json")"
    arch="$(dpkg --print-architecture)"
    [[ $arch == amd64 || $arch == arm64 ]]
    # Debian orders ~prerelease before the corresponding stable version.
    deb_version="${version/-/~}"
    root="$(mktemp -d "$repo/target/nsh-debian.XXXXXX")"
    install -d "$root/DEBIAN" "$root/opt/pvz-toolkit" "$root/usr/bin" "$root/usr/share/applications"
    cp -R "$app/." "$root/opt/pvz-toolkit/"
    install -m 644 "$repo/LICENSE" "$root/opt/pvz-toolkit/LICENSE"
    ln -s /opt/pvz-toolkit/Ed1thsPvZToolkit "$root/usr/bin/pvz-toolkit"
    sed -e 's|^Exec=.*$|Exec=/usr/bin/pvz-toolkit|' "$app/$id.desktop" > "$root/usr/share/applications/$id.desktop"
    sed -e "s/@VERSION@/$deb_version/" -e "s/@ARCH@/$arch/" "$repo/scripts/debian/control.in" > "$root/DEBIAN/control"
    path="$out/$artifact-$tag.deb"
    dpkg-deb --build --root-owner-group "$root" "$path"
    ;;
esac
printf '%s\n' "$path"
