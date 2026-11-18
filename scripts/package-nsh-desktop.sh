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
    unzip -p "$archive" "$name/Ed1thsPvZToolkit.exe" > /dev/null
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
