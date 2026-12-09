#!/usr/bin/env bash
# chrome runner: headless Chromium print-to-pdf (the fidelity reference).
#   chrome.sh <input.html> <output.pdf>
set -eu
in="$(realpath "$1")"; out="$2"
profile="$(mktemp -d)"
trap 'rm -rf "$profile"' EXIT
chromium --headless --no-sandbox --disable-gpu --disable-dev-shm-usage \
  --no-pdf-header-footer --user-data-dir="$profile" \
  --print-to-pdf="$out" "file://$in"
