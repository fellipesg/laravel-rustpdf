#!/usr/bin/env bash
# Benchmark entrypoint (host). Builds the image, generates fixtures, runs the suite inside Docker,
# compares page 1 against Chrome, evaluates checks/*.json on every PDF and writes RESULTS.md.
#
#   bash benchmarks/run.sh [--fixture a,b] [--engine dompdf,chrome,wkhtmltopdf,fulgur,htmlpdf] [--runs 3] [--runs-big 1]
#                          [--timeout 900] [--memory 4g] [--skip-build]
set -euo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
IMAGE="${BENCH_IMAGE:-rustpdf-bench}"
FIXTURE=""; ENGINE=""; RUNS=3; RUNS_BIG=1; TIMEOUT=900; MEMORY=4g; BUILD=1

while [ $# -gt 0 ]; do
  case "$1" in
    --fixture)    FIXTURE="$2"; shift 2 ;;
    --engine)     ENGINE="$2"; shift 2 ;;
    --runs)       RUNS="$2"; shift 2 ;;
    --runs-big)   RUNS_BIG="$2"; shift 2 ;;
    --timeout)    TIMEOUT="$2"; shift 2 ;;
    --memory)     MEMORY="$2"; shift 2 ;;
    --skip-build) BUILD=0; shift ;;
    -h|--help)    sed -n '2,8p' "$0"; exit 0 ;;
    *) echo "unknown option: $1" >&2; exit 2 ;;
  esac
done
# `--runs 1` also applies to the big table unless --runs-big was given explicitly.

[ "$BUILD" = 1 ] && docker build -t "$IMAGE" "$HERE"

# htmlpdf is our own static binary, built by `scripts/rust.sh build` and mounted into the container.
ROOT="$(cd "$HERE/.." && pwd)"
case "$(uname -m)" in arm64|aarch64) ARCH=aarch64 ;; *) ARCH=x86_64 ;; esac
if [ -z "$ENGINE" ] || [[ ",$ENGINE," == *",htmlpdf,"* ]]; then
  [ -x "$ROOT/bin/htmlpdf-linux-$ARCH" ] || { echo "missing $ROOT/bin/htmlpdf-linux-$ARCH: run scripts/rust.sh build first" >&2; exit 1; }
fi
mkdir -p "$ROOT/bin"
FILTERED=0
if [ -n "$FIXTURE" ] || [ -n "$ENGINE" ]; then FILTERED=1; fi

# A full run starts from a clean results dir; a filtered run only replaces what it re-measures.
mkdir -p "$HERE/results"
if [ -z "$FIXTURE" ] && [ -z "$ENGINE" ]; then
  find "$HERE/results" -maxdepth 1 -name '*.json' -delete
  find "$HERE/results/pdf" "$HERE/results/png" "$HERE/results/montage" -type f -delete 2>/dev/null || true
fi

# Host facts for RESULTS.md (the container cannot see them).
if [ "$(uname)" = Darwin ]; then
  HOST_CPU="$(sysctl -n machdep.cpu.brand_string)"; HOST_OS="macOS $(sw_vers -productVersion)"
else
  HOST_CPU="$(grep -m1 'model name' /proc/cpuinfo | cut -d: -f2- | xargs)"; HOST_OS="$(uname -sr)"
fi
HOST_DOCKER="Docker $(docker version --format '{{.Server.Version}}')"
HOST_DOCKER_CPUS="$(docker info --format '{{.NCPU}}')"
HOST_DOCKER_MEM="$(docker info --format '{{.MemTotal}}' | awk '{printf "%.1f GB", $1/1073741824}')"

docker run --rm --memory "$MEMORY" --memory-swap "$MEMORY" \
  -v "$HERE:/bench" -v "$ROOT/bin:/opt/htmlpdf:ro" -w /bench \
  -e HOST_CPU="$HOST_CPU" -e HOST_OS="$HOST_OS" -e HOST_DOCKER="$HOST_DOCKER" \
  -e HOST_DOCKER_CPUS="$HOST_DOCKER_CPUS" -e HOST_DOCKER_MEM="$HOST_DOCKER_MEM" \
  -e BENCH_IMAGE="$IMAGE" -e BENCH_MEMORY="$MEMORY" -e BENCH_TIMEOUT="$TIMEOUT" -e BENCH_FILTERED="$FILTERED" \
  "$IMAGE" bash -c '
    set -e
    php fixtures/generate.php
    php runners/suite.php "--fixture='"$FIXTURE"'" "--engine='"$ENGINE"'" --runs='"$RUNS"' --runs-big='"$RUNS_BIG"' --timeout='"$TIMEOUT"'
    php compare/compare.php
    php checks/run.php
    php report.php
  '
echo "Done. See benchmarks/RESULTS.md"
