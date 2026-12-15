#!/usr/bin/env bash
# Run cargo for the htmlpdf CLI inside Docker (Rust is not installed on the host).
#
#   scripts/rust.sh test [cargo test args]   unit + integration + golden tests (glibc, rust:1-trixie)
#   scripts/rust.sh build                    static musl release build -> bin/htmlpdf-linux-<arch>
#   scripts/rust.sh check                    cargo check
#   scripts/rust.sh cargo <args>             any other cargo command in the dev image
#   scripts/rust.sh shell                    interactive shell in the dev image
#
# Caches live in named Docker volumes, so rebuilds are incremental:
#   rustpdf-cargo         cargo registry + git checkouts (/usr/local/cargo)
#   rustpdf-target        target dir of the glibc dev image
#   rustpdf-target-musl   target dir of the static musl build
set -euo pipefail

# Parallel cargo jobs inside the containers. Docker does not forward host env
# vars on its own, so CARGO_BUILD_JOBS used to be dropped silently and cargo
# linked several test binaries at once, which OOMs a small (7.7 GB) Docker VM.
# Default 2; override with CARGO_BUILD_JOBS=n scripts/rust.sh ...
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-2}"

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DEV_IMAGE="${RUSTPDF_DEV_IMAGE:-rust:1-trixie}"
BUILD_IMAGE="rustpdf-build-musl"

case "$(uname -m)" in
  arm64|aarch64) ARCH=aarch64 ;;
  x86_64|amd64)  ARCH=x86_64 ;;
  *) echo "unsupported host architecture: $(uname -m)" >&2; exit 1 ;;
esac

dev_run() {
  local tty=()
  [ -t 0 ] && [ -t 1 ] && tty=(-it)
  docker run --rm ${tty[@]+"${tty[@]}"} \
    -v rustpdf-cargo:/usr/local/cargo \
    -v rustpdf-target:/target \
    -v "$ROOT:/repo" -w /repo/rust \
    -e CARGO_TARGET_DIR=/target \
    -e CARGO_BUILD_JOBS \
    "$DEV_IMAGE" "$@"
}

cmd="${1:-}"; [ $# -gt 0 ] && shift
case "$cmd" in
  test)  dev_run cargo test --locked "$@" ;;
  check) dev_run cargo check --locked "$@" ;;
  cargo) dev_run cargo "$@" ;;
  shell) dev_run bash ;;
  build)
    mkdir -p "$ROOT/bin"
    docker build -f "$ROOT/rust/Dockerfile.build" -t "$BUILD_IMAGE" "$ROOT/rust"
    docker run --rm \
      -v rustpdf-cargo-musl:/usr/local/cargo/registry \
      -v rustpdf-target-musl:/target \
      -v "$ROOT:/repo" -w /repo/rust \
      -e CARGO_TARGET_DIR=/target \
      -e CARGO_BUILD_JOBS \
      "$BUILD_IMAGE" sh -ec '
        cargo build --release --locked
        install -m 0755 /target/release/htmlpdf "/repo/bin/htmlpdf-linux-'"$ARCH"'"
      '
    echo
    ls -l "$ROOT/bin/htmlpdf-linux-$ARCH"
    # The debug-only test hooks of src/remote.rs must not exist in the release binary.
    if grep -aq -e HTMLPDF_TEST_ALLOW_ADDR -e HTMLPDF_TEST_CA_PEM "$ROOT/bin/htmlpdf-linux-$ARCH"; then
      echo "error: test hooks found in the release binary" >&2
      exit 1
    fi
    echo "release binary has no test hooks"
    docker run --rm -v "$ROOT/bin:/bin-out:ro" "$BUILD_IMAGE" sh -c "file /bin-out/htmlpdf-linux-$ARCH; ldd /bin-out/htmlpdf-linux-$ARCH 2>&1 || true"
    ;;
  *)
    sed -n '2,13p' "${BASH_SOURCE[0]}" >&2
    exit 2
    ;;
esac
