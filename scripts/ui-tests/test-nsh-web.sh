#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")"
: "${UI_TEST_URL:?Set UI_TEST_URL to the served NSH Web package, including its base path}"

for suite in nsh-startup nsh-shell nsh-navigation nsh-libraries nsh-i18n nsh-tool-drawer nsh-motion nsh-crypt-data nsh-converters nsh-rton nsh-context-menu-parity \
  nsh-rton-tabs nsh-rton-inspector nsh-rton-inspector-tree nsh-rton-auto-index nsh-rton-hex-index nsh-rton-file-batch nsh-rton-encrypted nsh-rton-preferences \
  nsh-pam nsh-pam-properties nsh-pam-export nsh-pam-resources nsh-pam-stage-geometry nsh-pam-playback nsh-workspace-motion \
  nsh-rsb nsh-rsb-patch nsh-tool-open nsh-audio nsh-animation nsh-newton nsh-other-archives; do
  node "$suite.cjs"
done
