# Contributing

Thanks for helping. Bug reports, documents that render differently from Chrome, and pull requests are all welcome.

## Reporting a bug

Open an issue with the package and `htmlpdf` versions, the smallest HTML that shows the problem, what you expected and what you got. A screenshot of the same HTML in Chrome helps most. For a security problem, see [SECURITY.md](SECURITY.md) instead.

## Repository layout

| Path | What |
|---|---|
| `src/`, `config/` | The Laravel package (namespace `RustPdf`) |
| `tests/` | Package tests: `Feature/` (against a stand-in binary), `Integration/` (against the real `htmlpdf`) |
| `rust/` | `htmlpdf`, the binary the package runs, and its contract ([`rust/README.md`](rust/README.md)) |
| `rust/patches/` | Vendored, patched copies of `blitz-dom` and `fulgur-blitz`, and the patch series of each ([`rust/patches/README.md`](rust/patches/README.md)) |
| `scripts/` | `rust.sh` (cargo in Docker), `php-test.sh` (PHP tests in Linux), `update-engine.sh` (try a new fulgur / Blitz release against the patches) |
| `benchmarks/` | The harness that compares htmlpdf with dompdf, wkhtmltopdf, Chrome and the other Laravel PDF packages |
| `docs/` | User documentation |
| `.github/workflows/` | `tests.yml` (PHP tests), `rust.yml` (renderer tests and the real-binary suite), `htmlpdf-image.yml` (publishes the binary image), `release-binaries.yml` (standalone binaries and `SHA256SUMS`) |

## Setting up

The PHP package needs PHP 8.2+ and Composer:

```bash
composer install
vendor/bin/phpunit
```

The Feature tests use `tests/fixtures/fake-htmlpdf`, a stand-in that records its arguments, so they need no real binary. The Integration tests drive the real `htmlpdf` and are skipped when none runs on the host (and `pdftotext` from poppler-utils is needed too).

Rust is not installed on the host: builds and tests run in Docker.

```bash
scripts/rust.sh test      # htmlpdf's unit, integration and golden tests
scripts/rust.sh build     # static musl build -> bin/htmlpdf-linux-<arch>
scripts/rust.sh shell     # a shell in the dev image
scripts/php-test.sh       # the whole PHP suite in Linux, against bin/htmlpdf-linux-<arch>
```

The test group `debug-binary` (one test: a remote image fetched from a local PHP server) needs a debug build of `htmlpdf`, because only debug builds have the test hook that exempts a local `ip:port` from the private-address check; the release binary refuses loopback by design. CI excludes the group (`--exclude-group debug-binary`). To run it locally, build the debug binary in the dev image and point `RUSTPDF_DEBUG_BINARY` at it, for example: `scripts/rust.sh cargo build`, copy `/target/debug/htmlpdf` out of the `rustpdf-target` volume to `bin/htmlpdf-debug-linux`, then `RUSTPDF_DEBUG_BINARY=/repo/bin/htmlpdf-debug-linux scripts/php-test.sh --group debug-binary` (without the variable the test is skipped).

Build the binary with `scripts/rust.sh build` before `scripts/php-test.sh`. Arguments after the script name go to PHPUnit, for example `scripts/php-test.sh --filter RealBinaryTest`.

## Checks that CI runs

`.github/workflows/rust.yml` runs on every pull request and push to `main`, and a red run blocks the merge:

- `cargo fmt --check`, `cargo clippy --locked -p htmlpdf --no-deps --all-targets -- -D warnings` and `cargo test --locked` in `rust/`. They cover the `htmlpdf` crate only, not the vendored crates in `rust/patches/`, which stay as close to upstream as possible. The dev image has no rustfmt or clippy; to run them locally, open `scripts/rust.sh shell` and `rustup component add rustfmt clippy` first.
- On push to `main` only, the `macos` job runs `cargo test --locked` on `macos-15` (arm64). macOS runners are often unavailable, so it does not run on pull requests; a macOS-only break shows up on `main` after the merge.
- The `integration` job builds the static musl binary, puts it on the `PATH` with poppler-utils installed and runs `vendor/bin/phpunit --testsuite Integration` on PHP 8.4 and Laravel 12. It sets `RUSTPDF_REQUIRE_BINARY=1`: when it is set, `tests/Integration` fails instead of skipping if `htmlpdf` or `pdftotext` cannot run, so the real-binary suite can never be green by being skipped. Leave the variable unset locally to keep the skip.

`release-binaries.yml` does not run on pull requests. It runs when a `htmlpdf-v*` tag is pushed (and attaches the binaries to the Release) and on demand. Before tagging a release, run "release binaries" manually from the Actions tab (`workflow_dispatch`) and check the artifacts: it builds and smoke-tests all four binaries and uploads nothing to a Release.

## The vendored patches

htmlpdf renders with fulgur 0.41, whose Blitz backend (`fulgur-blitz`) is ported here to Blitz 0.3, and a few layout fixes live in `blitz-dom`. Both crates are vendored under `rust/patches/<crate>/` and selected in `rust/Cargo.toml` through `[patch.crates-io]`. Each has an ordered patch series against the pristine crates.io release:

- `rust/patches/series/blitz-dom/` (`src/` only)
- `rust/patches/series/fulgur-blitz/` (`Cargo.toml` and `src/`)

Edit the vendored tree, then cut or update a patch of the series ("Changing a patch" in `rust/patches/README.md`) and check with `scripts/update-engine.sh current current` that applying the series to the pristine crates gives back the vendored trees. Describe what the change does in `rust/patches/README.md`, and add a golden test (`rust/tests/golden.rs`) that compares against Chrome's output. Prefer a fix upstream when there is one; the README lists how to re-port the patches to a newer Blitz release.

## Benchmarks

`benchmarks/` holds the harness (`benchmarks/run.sh`, fixtures, checks) and its results. It runs everything in Docker and takes a while; see the scripts there. Do not edit result files by hand: they are generated. If you change rendering code and want to claim a speed or fidelity difference, include the before and after numbers from the same machine.

## Pull requests

- One topic per pull request, with a description of what changes and why.
- Add or update tests: a Feature test for PHP behaviour, a golden or unit test for a rendering change. Run `vendor/bin/phpunit` (and `scripts/rust.sh test` when you touch `rust/`).
- Follow the existing style: PSR-12-like PHP with 4 spaces, `rustfmt` for Rust, `.editorconfig` for the rest.
- Add an entry to the top of [CHANGELOG.md](CHANGELOG.md) (an `Unreleased` section) for anything a user would notice.
- Do not commit generated files (`bin/`, `rust/target/`, PDFs) or benchmark output.
- Keep the PHP package and `rust/README.md` in step: the package talks to the binary only through that contract.
