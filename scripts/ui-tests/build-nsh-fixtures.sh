#!/usr/bin/env bash
set -euo pipefail

repo="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd -P)"
cd "$repo"
fixtures="${NSH_FIXTURE_ROOT:-$repo/target}"
mkdir -p "$fixtures"
fixtures="$(cd "$fixtures" && pwd -P)"

RSB_EDIT_FIXTURE_PATH="$fixtures/resource-edit.rsb" \
RSB_CHINA_FIXTURE_PATH="$fixtures/rsb-china.rsb" \
RSB_NAVIGATION_FIXTURE_PATH="$fixtures/rsb-long-navigation.rsb" \
RSB_PTX_PREVIEW_FIXTURE_PATH="$fixtures/rsb-ptx-preview.rsb" \
RSB_IMAGE_WORKER_FIXTURE_PATH="$fixtures/rsb-large-atlas.rsb" \
RSG_REPLACEMENT_FIXTURE_PATH="$fixtures/rsb-replacement.rsg" \
RSB_TOOL_OPEN_FIXTURE_PATH="$fixtures/resource-tool-open.rsb" \
RSB_PATCH_FIXTURE_DIR="$fixtures/rsb-patch-fixtures" \
  cargo test --locked -p rsb-tool --no-default-features --lib write_

NSH_ARCHIVE_RSB_BASE="$fixtures/resource-edit.rsb" \
NSH_ARCHIVE_FIXTURE_DIR="$fixtures/nsh-archive-fixtures" \
NSH_AUDIO_FIXTURE_DIR="$fixtures/nsh-audio-fixtures" \
NSH_NEWTON_FIXTURE_DIR="$fixtures/nsh-newton-fixtures" \
NSH_ANIMATION_FIXTURE_DIR="$fixtures/nsh-animation-fixtures" \
  cargo test --locked -p lawnforge --lib write_
