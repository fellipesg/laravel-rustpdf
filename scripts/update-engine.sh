#!/usr/bin/env bash
# Try a new engine version: fetch the pristine crates, re-apply htmlpdf's patch series, report.
#
#   scripts/update-engine.sh [options] <fulgur-version|current> <blitz-version|current>
#
#   <fulgur-version>   fulgur / fulgur-blitz release to fetch (they share a version), e.g. 0.42.0
#   <blitz-version>    blitz-dom release to fetch, e.g. 0.3.0-beta.8
#
# krilla (the PDF writer, vendored for its letter-spacing patch) is always fetched at the version in
# rust/Cargo.lock: it follows fulgur's own dependency, not an argument.
#   current            the version in rust/Cargo.lock (the result must equal the vendored trees)
#
# Options:
#   --out DIR          write the patched trees to DIR/{blitz-dom,fulgur-blitz,krilla} (default: a new
#                      temporary directory, kept and printed)
#   --test             copy rust/ into the work directory, swap in the patched trees and run
#                      `cargo test` (the golden tests) in Docker (image rust:1-trixie, separate
#                      cache volumes rustpdf-engine-cargo / rustpdf-engine-target)
#   --install          after every patch applied cleanly, replace rust/patches/blitz-dom,
#                      rust/patches/fulgur-blitz and rust/patches/krilla with the patched trees. Without this flag
#                      nothing under rust/patches is ever touched. Never commits.
#   -h, --help         this text
#
# The patch series live in rust/patches/series/<crate>/NNNN-name.patch and are applied in order
# with `patch -p1` to the unpacked crates.io release. Exit status: 0 all patches applied (and, with
# --test, the tests passed), 1 a patch failed or tests failed, 2 usage or download error.
#
# Anything else (new dependency pins in the vendored Cargo.toml, `fulgur = "=x"` in rust/Cargo.toml,
# a changed Cargo.lock) is manual work: see rust/patches/README.md, "Moving to a new engine release".
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
PATCHES="$ROOT/rust/patches"
OUT=""
DO_TEST=0
DO_INSTALL=0

usage() { sed -n '2,28p' "${BASH_SOURCE[0]}" >&2; exit 2; }

while [ $# -gt 0 ]; do
  case "$1" in
    --out) [ $# -ge 2 ] || usage; OUT="$2"; shift 2 ;;
    --test) DO_TEST=1; shift ;;
    --install) DO_INSTALL=1; shift ;;
    -h|--help) usage ;;
    --*) echo "unknown option: $1" >&2; usage ;;
    *) break ;;
  esac
done
[ $# -eq 2 ] || usage

lock_version() { # <crate>: version of the crate in rust/Cargo.lock
  awk -v c="$1" '$0 == "name = \"" c "\"" { getline; gsub(/version = |"/, ""); print; exit }' "$ROOT/rust/Cargo.lock"
}

CUR_FULGUR="$(lock_version fulgur)"
CUR_BLITZ="$(lock_version blitz-dom)"
KRILLA="$(lock_version krilla)"
FULGUR="$1"; BLITZ="$2"
[ "$FULGUR" = current ] && FULGUR="$CUR_FULGUR"
[ "$BLITZ" = current ] && BLITZ="$CUR_BLITZ"
[ -n "$FULGUR" ] && [ -n "$BLITZ" ] && [ -n "$KRILLA" ] || { echo "cannot read the current versions from rust/Cargo.lock" >&2; exit 2; }

if [ -n "$OUT" ]; then
  mkdir -p "$OUT"; OUT="$(cd "$OUT" && pwd)"
  [ -z "$(ls -A "$OUT")" ] || { echo "--out directory is not empty: $OUT" >&2; exit 2; }
  WORK="$OUT"
else
  WORK="$(mktemp -d "${TMPDIR:-/tmp}/htmlpdf-engine.XXXXXX")"
fi
DL="$WORK/.download"
mkdir -p "$DL"

echo "engine under test: fulgur-blitz $FULGUR, blitz-dom $BLITZ (vendored now: fulgur $CUR_FULGUR, blitz-dom $CUR_BLITZ), krilla $KRILLA"
echo "work directory:    $WORK"

fetch() { # <crate> <version>: download and unpack into $WORK/<crate> (pristine)
  local crate="$1" version="$2" file="$DL/$1-$2.crate"
  curl -fsSL -o "$file" "https://static.crates.io/crates/$crate/$crate-$version.crate" \
    || { echo "cannot download $crate $version from crates.io" >&2; exit 2; }
  echo "  $crate $version sha256 $(shasum -a 256 "$file" | cut -d' ' -f1)"
  tar xzf "$file" -C "$DL"
  mv "$DL/$crate-$version" "$WORK/$crate"
  # Cargo adds these when it packages a crate; the vendored copies do not carry them.
  rm -f "$WORK/$crate/.cargo_vcs_info.json"
}

echo "fetching pristine crates"
fetch fulgur-blitz "$FULGUR"
fetch blitz-dom "$BLITZ"
fetch krilla "$KRILLA"
rm -f "$WORK/fulgur-blitz/Cargo.lock" "$WORK/krilla/Cargo.lock"

FAILED=0
apply_series() { # <crate>
  local crate="$1" p name
  echo "applying series/$crate"
  for p in "$PATCHES/series/$crate"/*.patch; do
    name="$(basename "$p")"
    if (cd "$WORK/$crate" && patch -p1 -s --no-backup-if-mismatch -r "$WORK/$crate.rej" < "$p" >"$WORK/patch.log" 2>&1); then
      echo "  ok      $name"
    else
      echo "  FAILED  $name"
      sed 's/^/          /' "$WORK/patch.log" | head -20
      FAILED=$((FAILED + 1))
    fi
  done
}
apply_series blitz-dom
apply_series fulgur-blitz
apply_series krilla

if [ "$FAILED" -gt 0 ]; then
  echo
  echo "$FAILED patch(es) did not apply. Rejected hunks: $WORK/*.rej, patched (partly) trees: $WORK/{blitz-dom,fulgur-blitz,krilla}"
  echo "Later patches may fail only because an earlier one did; fix the first failure first."
  exit 1
fi
echo "all patches applied"

if [ "$FULGUR" = "$CUR_FULGUR" ] && [ "$BLITZ" = "$CUR_BLITZ" ]; then
  if diff -r "$WORK/blitz-dom" "$PATCHES/blitz-dom" >/dev/null && diff -r "$WORK/fulgur-blitz" "$PATCHES/fulgur-blitz" >/dev/null \
     && diff -r "$WORK/krilla" "$PATCHES/krilla" >/dev/null; then
    echo "check: the result is byte-identical to the vendored trees in rust/patches/"
  else
    echo "check FAILED: the result differs from the vendored trees:" >&2
    diff -rq "$WORK/blitz-dom" "$PATCHES/blitz-dom" >&2 || true
    diff -rq "$WORK/fulgur-blitz" "$PATCHES/fulgur-blitz" >&2 || true
    diff -rq "$WORK/krilla" "$PATCHES/krilla" >&2 || true
    exit 1
  fi
fi

if [ "$DO_INSTALL" -eq 1 ]; then
  rm -rf "$PATCHES/blitz-dom" "$PATCHES/fulgur-blitz" "$PATCHES/krilla"
  cp -R "$WORK/blitz-dom" "$PATCHES/blitz-dom"
  cp -R "$WORK/fulgur-blitz" "$PATCHES/fulgur-blitz"
  cp -R "$WORK/krilla" "$PATCHES/krilla"
  echo "installed into rust/patches/ (not committed; review with git status / git diff)"
fi

if [ "$DO_TEST" -eq 1 ]; then
  echo "running the tests in Docker on a copy of rust/ with the patched trees"
  TREE="$WORK/rust"
  mkdir -p "$TREE"
  rsync -a --exclude target --exclude 'patches/blitz-dom' --exclude 'patches/fulgur-blitz' --exclude 'patches/krilla' --exclude 'patches/series' "$ROOT/rust/" "$TREE/"
  mkdir -p "$TREE/patches"
  cp -R "$WORK/blitz-dom" "$TREE/patches/blitz-dom"
  cp -R "$WORK/fulgur-blitz" "$TREE/patches/fulgur-blitz"
  cp -R "$WORK/krilla" "$TREE/patches/krilla"
  LOCKED=(--locked)
  if [ "$FULGUR" != "$CUR_FULGUR" ] || [ "$BLITZ" != "$CUR_BLITZ" ]; then
    # New versions: the pins and the lock file need manual work; try with the current pins.
    LOCKED=()
    sed -i.bak "s/^fulgur = \"=.*\"/fulgur = \"=$FULGUR\"/; s/^fulgur-blitz = \"=.*\"/fulgur-blitz = \"=$FULGUR\"/" "$TREE/Cargo.toml"
    rm -f "$TREE/Cargo.toml.bak" "$TREE/Cargo.lock"
  fi
  TTY=()
  [ -t 0 ] && [ -t 1 ] && TTY=(-it)
  if docker run --rm ${TTY[@]+"${TTY[@]}"} \
      -v rustpdf-engine-cargo:/usr/local/cargo \
      -v rustpdf-engine-target:/target \
      -v "$WORK:/work" -w /work/rust \
      -e CARGO_TARGET_DIR=/target \
      -e CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-2}" \
      "${RUSTPDF_DEV_IMAGE:-rust:1-trixie}" cargo test ${LOCKED[@]+"${LOCKED[@]}"}; then
    echo "tests passed"
  else
    echo "tests FAILED (golden changes need a look: they are expected only where the new engine is closer to Chrome)" >&2
    exit 1
  fi
fi

echo "done. Nothing was committed."
