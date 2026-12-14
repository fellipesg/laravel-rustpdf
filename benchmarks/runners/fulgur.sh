#!/usr/bin/env bash
# fulgur runner: the raw fulgur CLI, standing in for our future `htmlpdf` binary.
#   fulgur.sh <input.html> <output.pdf>
#
# fulgur does not resolve relative <img src> / @font-face url() against the HTML file's directory
# (a known fulgur limitation), so this runner scans the HTML for local references and registers them with
# -i name=path (name must equal the src string verbatim) and -f path.
set -eu
in="$(realpath "$1")"; out="$2"
dir="$(dirname "$in")"
args=()

# <img src="...">, skipping data:, http(s): and protocol-relative URLs.
while IFS= read -r src; do
  [ -z "$src" ] && continue
  [ -f "$dir/$src" ] && args+=(-i "$src=$dir/$src")
done < <(grep -oE '<img[^>]*src="[^"]+"' "$in" | sed -E 's/.*src="([^"]+)"/\1/' | grep -vE '^(data:|https?:|//)' | sort -u || true)

# @font-face url(...)
while IFS= read -r f; do
  [ -z "$f" ] && continue
  [ -f "$dir/$f" ] && args+=(-f "$dir/$f")
done < <(grep -oE 'url\(["'"'"']?[^)"'"'"']+' "$in" | sed -E 's/url\(["'"'"']?//' | grep -vE '^(data:|https?:|//)' | sort -u || true)

fulgur render ${args[@]+"${args[@]}"} -o "$out" "$in"
