#!/usr/bin/env bash
# htmlpdf runner: our own static binary (rust/), mounted by run.sh at /opt/htmlpdf.
#   htmlpdf.sh <input.html> <output.pdf>
#
# No asset scanning here: that is the binary's job. The options say where relative URLs resolve
# (base_path = the fixtures directory, which is also the chroot) and turn system fonts on, because
# the fixtures ask for DejaVu Sans and the fulgur-cli runner sees the container's system fonts too.
# Paper comes from each fixture's own `@page { size: A4 }`.
set -eu
in="$(realpath "$1")"; out="$2"
dir="$(dirname "$in")"
bin="/opt/htmlpdf/htmlpdf-linux-$(uname -m)"
exec "$bin" render --input "$in" --output "$out" \
  --options "{\"base_path\":\"$dir\",\"system_fonts\":true}"
