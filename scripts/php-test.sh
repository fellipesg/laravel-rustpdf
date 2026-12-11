#!/usr/bin/env bash
# Run the PHP package tests in Linux, so tests/Integration drives the real
# bin/htmlpdf-linux-<arch> (build it with scripts/rust.sh build).
# Uses the benchmark image (PHP 8.4 + poppler-utils); benchmarks/run.sh builds it.
#
#   scripts/php-test.sh [phpunit args]
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
IMAGE="${RUSTPDF_PHP_IMAGE:-rustpdf-bench}"

if ! docker image inspect "$IMAGE" >/dev/null 2>&1; then
  docker build -t "$IMAGE" "$ROOT/benchmarks"
fi
[ -d "$ROOT/vendor" ] || { echo "run composer install first" >&2; exit 1; }

tty=()
[ -t 0 ] && [ -t 1 ] && tty=(-it)
case "$(uname -m)" in arm64|aarch64) ARCH=aarch64 ;; *) ARCH=x86_64 ;; esac

docker run --rm ${tty[@]+"${tty[@]}"} -v "$ROOT:/repo" -w /repo \
  -e RUSTPDF_BINARY="/repo/bin/htmlpdf-linux-$ARCH" "$IMAGE" \
  php vendor/bin/phpunit --cache-directory /tmp/phpunit-cache "$@"
