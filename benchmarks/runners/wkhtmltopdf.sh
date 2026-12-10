#!/usr/bin/env bash
# wkhtmltopdf runner: the official patched-Qt 0.12.6.1 build (what Snappy users run), installed by the Dockerfile.
#   wkhtmltopdf.sh <input.html> <output.pdf>
#
# Flags: A4 and local file access (assets are relative files; 0.12.6.1 blocks them by default), --quiet.
# Everything else is the default people run with: smart shrinking ON, default 10 mm margins, no
# --print-media-type, no --dpi. See NOTES.md for why these defaults.
set -eu
in="$(realpath "$1")"; out="$2"
exec wkhtmltopdf --quiet --enable-local-file-access -s A4 "$in" "$out"
