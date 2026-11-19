#!/usr/bin/env bash
set -euo pipefail

repo="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd -P)"
cd "$repo"
mkdir -p target

RSB_EDIT_FIXTURE_PATH="$repo/target/resource-edit.rsb" \
RSB_NAVIGATION_FIXTURE_PATH="$repo/target/rsb-long-navigation.rsb" \
RSB_PTX_PREVIEW_FIXTURE_PATH="$repo/target/rsb-ptx-preview.rsb" \
RSB_IMAGE_WORKER_FIXTURE_PATH="$repo/target/rsb-large-atlas.rsb" \
RSG_REPLACEMENT_FIXTURE_PATH="$repo/target/rsb-replacement.rsg" \
RSB_TOOL_OPEN_FIXTURE_PATH="$repo/target/resource-tool-open.rsb" \
RSB_PATCH_FIXTURE_DIR="$repo/target/rsb-patch-fixtures" \
  cargo test --locked -p rsb-tool --no-default-features --lib write_

NSH_ARCHIVE_FIXTURE_DIR="$repo/target/nsh-archive-fixtures" \
NSH_AUDIO_FIXTURE_DIR="$repo/target/nsh-audio-fixtures" \
NSH_NEWTON_FIXTURE_DIR="$repo/target/nsh-newton-fixtures" \
NSH_ANIMATION_FIXTURE_DIR="$repo/target/nsh-animation-fixtures" \
  cargo test --locked -p toolkit-nsh --lib write_
