#!/usr/bin/env bash
# Compile fixtures/assets/tailwind.css from tailwind/input.css with the Tailwind v4 standalone CLI,
# inside the benchmark image (so the compiler version is the one pinned in the Dockerfile).
#   bash benchmarks/tailwind/build.sh
set -euo pipefail
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
IMAGE="${BENCH_IMAGE:-rustpdf-bench}"
docker run --rm -v "$HERE:/bench" -w /bench "$IMAGE" \
  tailwindcss -i tailwind/input.css -o fixtures/assets/tailwind.css --minify </dev/null
ls -l "$HERE/fixtures/assets/tailwind.css"
