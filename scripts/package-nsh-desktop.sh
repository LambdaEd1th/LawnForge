#!/usr/bin/env bash
set -euo pipefail

fail() {
  echo "$*" >&2
  exit 1
}

# Print only the final archive path on stdout. NSH_DESKTOP_BUNDLE_DIR can
# point to the output of an earlier nsh package invocation for this target.
if [[ $# != 4 ]]; then
  echo "usage: $0 <linux|macos|windows> <artifact-name> <vSEMVER-tag> <output-directory>" >&2
  exit 2
fi
platform="$1"
artifact="$2"
tag="$3"
[[ $platform == linux || $platform == macos || $platform == windows ]] || fail "Unsupported platform: $platform"
[[ $artifact =~ ^[A-Za-z0-9][A-Za-z0-9_-]*$ ]] || fail "Invalid artifact name: $artifact"
[[ $tag =~ ^v[0-9]+\.[0-9]+\.[0-9]+([.+-][0-9A-Za-z.+-]+)?$ ]] || fail "Invalid release tag: $tag"
version="${tag#v}"
repo="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd -P)"
name="LawnForge"
id=io.github.lambdaed1th.lawnforge
out="$4"
mkdir -p "$out" "$repo/target"
work="$(mktemp -d "$repo/target/nsh-$platform-package.XXXXXX")"
trap 'rm -rf -- "$work"' EXIT

if [[ -n ${NSH_DESKTOP_BUNDLE_DIR:-} ]]; then
  bundle="$(cd "$NSH_DESKTOP_BUNDLE_DIR" && pwd -P)"
else
  bundle="$work/out"
  args=(--target "$platform" --app-version "$version" --out "$bundle")
  case "$platform" in
    linux) args+=(--format deb) ;;
    macos) args+=(--sign -) ;; # Ad hoc signature for the downloadable .app.
  esac
  bash "$repo/scripts/package-nsh-app.sh" "${args[@]}" >&2
fi

check_metadata() {
  local metadata="$1"
  if [[ $metadata != *"\"id\":\"$id\""* || $metadata != *"\"version\":\"$version\""* ]]; then
    fail "Expected application $id version $version"
  fi
}

check_windows_launcher() {
  local archive="$1" machine
  case "$artifact" in
    *-x86_64) machine=6486 ;; # IMAGE_FILE_MACHINE_AMD64
    *-aarch64) machine=64aa ;; # IMAGE_FILE_MACHINE_ARM64
    *) fail "Windows artifact must end in -x86_64 or -aarch64: $artifact" ;;
  esac
  local launcher="$work/launcher.exe" offset header
  unzip -p "$archive" "$name/$name.exe" > "$launcher"
  if [[ "$(od -An -tx1 -N2 "$launcher" | tr -d '[:space:]')" != 4d5a ]]; then
    fail "The packaged Windows launcher is not an MZ executable"
  fi
  offset="$(od -An -tu4 -j60 -N4 "$launcher" | tr -d '[:space:]')"
  if [[ ! $offset =~ ^[0-9]+$ || $offset -lt 64 ]]; then
    fail "The packaged Windows launcher has an invalid PE header offset"
  fi
  header="$(od -An -v -tx1 -j "$offset" -N26 "$launcher" | tr -d '[:space:]')"
  if [[ ${header:0:12} != "50450000$machine" || ${header:48:4} != 0b02 ]]; then
    fail "The packaged Windows PE32+ launcher does not match $artifact"
  fi
}

case "$platform" in
  macos)
    app="$bundle/$name.app"
    codesign --verify --deep --strict "$app"
    plist="$app/Contents/Info.plist"
    [[ "$(/usr/libexec/PlistBuddy -c 'Print :CFBundleIdentifier' "$plist")" == "$id" ]] ||
      fail "Expected bundle ID $id"
    [[ "$(/usr/libexec/PlistBuddy -c 'Print :CFBundleShortVersionString' "$plist")" == "$version" ]] ||
      fail "Expected macOS version $version"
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
    packages=("$bundle"/lawnforge_*.deb)
    if [[ ${#packages[@]} != 1 || ! -f ${packages[0]} ]]; then
      fail "Expected one LawnForge .deb from nsh package --target linux --format deb in $bundle"
    fi
    deb="${packages[0]}"
    [[ $(dpkg-deb -f "$deb" Package) == lawnforge ]] || fail "Expected the lawnforge package"
    [[ $(dpkg-deb -f "$deb" Architecture) == "$(dpkg --print-architecture)" ]] ||
      fail "Unexpected Debian architecture"
    root="$work/debian"
    dpkg-deb --raw-extract "$deb" "$root"
    check_metadata "$(<"$root/usr/lib/$id/nsh/app.json")"
    (
      cd "$root"
      test -x "usr/bin/$name"
      ln -s "$name" usr/bin/lawnforge
      install -Dm644 "$repo/LICENSE" usr/share/doc/lawnforge/copyright
      md5sum usr/share/doc/lawnforge/copyright >> DEBIAN/md5sums
      # NSH 0.11 declares the generic WebKit runtime. Our Rust runner uses
      # GTK, GStreamer and WGPU. Keep NSH's package identity and version.
      size="$(du -sk --exclude=DEBIAN . | cut -f1)"
      sed -i -e '/^Depends:/d' -e '/^Recommends:/d' \
        -e "s/^Installed-Size:.*/Installed-Size: $size/" DEBIAN/control
      cat "$repo/scripts/debian/runtime" >> DEBIAN/control
    )
    path="$out/$artifact-$tag.deb"
    dpkg-deb --build --root-owner-group "$root" "$path" >&2
    ;;
esac
printf '%s\n' "$path"
