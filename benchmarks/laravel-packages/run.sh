#!/usr/bin/env bash
# Laravel-package benchmark (host side): stages the package, builds the image, runs bench:run in Docker,
# computes fidelity and writes the report.
#
#   bash benchmarks/laravel-packages/run.sh [--rounds 3] [--timeout 900] [--cpus 4] [--memory 4g] [--skip-build]
#        [--packages dompdf,snappy,browsershot,spatie,rustpdf] [--fixture a,b] [--wait-quiet]
#
# Documents: benchmarks/fixtures/*.html. Output: benchmarks/laravel-packages/{results/,RESULTS.md}.
set -euo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
IMAGE="${BENCH_IMAGE:-rustpdf-laravel-bench}"
ROUNDS=3; TIMEOUT=900; CPUS=4; MEMORY=4g; BUILD=1; PKGS=""; FIXTURE=""; WAIT=0
while [ $# -gt 0 ]; do
  case "$1" in
    --rounds) ROUNDS="$2"; shift 2 ;;
    --timeout) TIMEOUT="$2"; shift 2 ;;
    --cpus) CPUS="$2"; shift 2 ;;
    --memory) MEMORY="$2"; shift 2 ;;
    --packages) PKGS="$2"; shift 2 ;;
    --fixture) FIXTURE="$2"; shift 2 ;;
    --skip-build) BUILD=0; shift ;;
    --wait-quiet) WAIT=1; shift ;;
    -h|--help) sed -n '2,9p' "$0"; exit 0 ;;
    *) echo "unknown option: $1" >&2; exit 2 ;;
  esac
done

case "$(uname -m)" in arm64|aarch64) ARCH=aarch64 ;; *) ARCH=x86_64 ;; esac
[ -x "$ROOT/bin/htmlpdf-linux-$ARCH" ] || { echo "missing $ROOT/bin/htmlpdf-linux-$ARCH (scripts/rust.sh build)" >&2; exit 1; }

# Stage what the image needs: the package (path repository) and a copy of the binary, so a rebuild of bin/
# cannot change a run halfway.
mkdir -p "$HERE/.stage/rustpdf" "$HERE/.stage/htmlpdf"
rsync -a --delete "$ROOT/src" "$ROOT/config" "$ROOT/composer.json" "$HERE/.stage/rustpdf/"
cp "$ROOT/bin/htmlpdf-linux-$ARCH" "$HERE/.stage/htmlpdf/"
if [ "$BUILD" = 1 ]; then docker build -t "$IMAGE" "$HERE"; fi

# Generated fixtures (report-50-*, table-20k) must exist.
if [ ! -f "$ROOT/benchmarks/fixtures/table-20k.html" ] || [ ! -f "$ROOT/benchmarks/fixtures/report-50-fixed.html" ]; then
  docker run --rm -v "$ROOT/benchmarks/fixtures:/f" -w /f "$IMAGE" php generate.php
fi

if [ "$WAIT" = 1 ]; then
  echo "waiting for rust:1-trixie / rustpdf-build-musl containers to finish (every 3 min, up to 2 h)..."
  for _ in $(seq 1 40); do
    if ! docker ps --format '{{.Image}}' | grep -qE '^(rust:1-trixie|rustpdf-build-musl)'; then break; fi
    sleep 180
  done
  if docker ps --format '{{.Image}}' | grep -qE '^(rust:1-trixie|rustpdf-build-musl)'; then echo "WARNING: still busy, timing is NOT clean"; else echo "quiet, starting"; fi
fi

run_set() {  # docs-dir, docs-arg, out-dir, md-file, title
  local docsdir="$1" docs="$2" out="$3" md="$4" title="$5"
  mkdir -p "$out" "$(dirname "$md")"
  rm -rf "${out:?}/pdf" "${out:?}/tmp" "${out:?}/montage"
  rm -f "${out:?}"/*.json "${out:?}"/*.log
  docker run --rm --cpus "$CPUS" --memory "$MEMORY" --memory-swap "$MEMORY" \
    -v "$docsdir:/docs:ro" -v "$ROOT/benchmarks:/bench-src:ro" \
    -v "$out:/out" -v "$(dirname "$md"):/md" \
    -v "$HERE/fidelity.php:/opt/fidelity.php:ro" -v "$HERE/report.php:/opt/report.php:ro" \
    -e RUSTPDF_BINARY="/opt/htmlpdf/htmlpdf-linux-$ARCH" -e RUSTPDF_TIMEOUT="$TIMEOUT" \
    -e BENCH_CPUS="$CPUS" -e BENCH_MEMORY="$MEMORY" -e APP_ENV=production -e APP_DEBUG=false \
    "$IMAGE" bash -c "
      set -e; cd /app
      php artisan bench:run --docs='$docs' --out=/out --rounds=$ROUNDS --timeout=$TIMEOUT --bulk=/docs/invoice.html --bulk-n=100 ${PKGS:+--packages=$PKGS}
      php /opt/fidelity.php --out=/out --bench=/bench-src
      php /opt/report.php --out=/out --md=/md/$(basename "$md") --title='$title'
      rm -rf /out/tmp
    "
}

ALL_FIXTURES="invoice report-50-fixed report-50-gcpm table-20k dashboard fonts-images tailwind breaks"
LIST="${FIXTURE:+$(echo "$FIXTURE" | tr , ' ')}"
DOCS=""
for f in ${LIST:-$ALL_FIXTURES}; do DOCS="$DOCS,$f=/docs/$f.html"; done
run_set "$ROOT/benchmarks/fixtures" "${DOCS#,}" "$HERE/results" "$HERE/RESULTS.md" "Laravel PDF packages benchmark"
echo "Done."
