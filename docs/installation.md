# Installation

## The package

```bash
composer require rustpdf/laravel-rustpdf
php artisan vendor:publish --tag=rustpdf-config   # optional
```

Requires PHP 8.2 or newer and Laravel 12 or 13 (Laravel 11 is still allowed by `composer.json` but no longer tested, as it is past its security support). The service provider and the `Pdf` alias are auto-discovered.

## The `htmlpdf` binary

The package renders by running `htmlpdf`, a static Rust binary built on the [fulgur](https://github.com/fulgur-rs/fulgur) engine. It finds the binary on the `PATH`, or at `RUSTPDF_BINARY` (or `rustpdf.binary` in the config). If neither works it throws `RustPdf\Exceptions\BinaryNotFoundException`.

### Docker (recommended)

Copy it out of the published image into your application's image:

```dockerfile
COPY --from=fellipesg/htmlpdf:0.7.2 /htmlpdf /usr/local/bin/htmlpdf
```

The image tag matches the `htmlpdf --version` line. `0.7.2` pins one release; `0.7` follows every 0.7.x release, so a rebuild can change the output without any change in your code; `latest` and `edge` also exist. Pin the exact version in production and CI, and see [Pinning the version](#pinning-the-version). The same image is also published at `ghcr.io/fellipesg/htmlpdf`, which has no Docker Hub pull rate limit. The binary is a single static file (about 27 MB, with the DejaVu and Liberation fonts included) with no runtime dependencies, so it works on Debian, Ubuntu and Alpine based images, on amd64 and arm64.

Keep the binary inside the image rather than on a bind mount: on Docker Desktop a binary run from a bind mount is paged in through virtiofs and starts much slower.

### macOS and Linux without Docker

For local development (Herd, Valet, a plain PHP install), the package can download the binary itself:

```bash
php artisan rustpdf:install-binary             # writes bin/htmlpdf
php artisan rustpdf:install-binary --path=/usr/local/bin/htmlpdf --force
```

It picks the asset for your OS and architecture (`htmlpdf-<version>-linux-x86_64`, `-linux-aarch64`, `-macos-aarch64` or `-macos-x86_64`) from the GitHub Release `htmlpdf-v<version>`, downloads `SHA256SUMS` from the same release, and installs the binary only if its SHA-256 matches. It then prints the line to add to `.env`:

```
RUSTPDF_BINARY=/path/to/your/app/bin/htmlpdf
```

The command never runs by itself (there is no Composer hook); installing a binary is an explicit step. `<version>` is the htmlpdf version the package expects (`RustPdf\Binary\Release::VERSION`, kept equal to `rust/Cargo.toml` by a test).

**Availability.** Binaries are attached to a Release by `.github/workflows/release-binaries.yml` when a `htmlpdf-v*` tag is pushed. Releases up to `htmlpdf-v0.5.1` have none; from `htmlpdf-v0.6.0` on they do. If the release your package version expects has no binaries, use Docker or build it yourself. Windows is not supported yet.

**macOS: unsigned binaries.** The binaries are ad-hoc signed, not notarized. A file installed by `rustpdf:install-binary` gets no quarantine attribute, so it runs. A binary you download in a browser (for example from the Release page) is quarantined, and Gatekeeper rejects it (`spctl --assess --type execute -v` says `rejected`). Started from Terminal, it silently hangs with no output and no error, because Gatekeeper waits on a dialog the terminal does not show; a double-click shows "cannot be opened / Apple could not verify". Remove the attribute **before the first launch**:

```bash
xattr -d com.apple.quarantine /path/to/htmlpdf
chmod +x /path/to/htmlpdf
```

After a launch attempt the same file keeps hanging even without the attribute. Download it again, copy it to a new name, or allow it in System Settings > Privacy & Security > Open Anyway.

### Pinning the version

Pin the exact binary version, in your Dockerfile and in CI (`fellipesg/htmlpdf:0.7.2`, not `0.7`). A new patch release can move lines by a point or two, and you want that to happen when you choose, with your [snapshots](snapshots.md) next to it, not when an image is rebuilt. Update the binary together with the package and with the snapshots: update both, run `php artisan rustpdf:snapshot --all --check`, review the differences, then update the baselines or accept them.

`php artisan rustpdf:install-binary` already installs the exact version the package expects (`RustPdf\Binary\Release::VERSION`, from the GitHub Release `htmlpdf-v<version>`), so with Composer locking the package version, the binary it installs is pinned too. For a Docker image, keep the tag in your Dockerfile equal to that version.

### Building it yourself

Rust is not needed on the host; builds run in Docker.

```bash
docker build -t htmlpdf rust/          # then copy /htmlpdf out of the image
scripts/rust.sh build                  # static musl build -> bin/htmlpdf-linux-<arch>
```

Point `RUSTPDF_BINARY` at the result.

### Checking the installation

```bash
htmlpdf --version
# htmlpdf 0.7.2
# fulgur 0.41.0
```

Use the same major.minor for the package and the binary: they talk through the contract in [`rust/README.md`](../rust/README.md).

## How the binaries are published

`.github/workflows/release-binaries.yml` builds the four binaries on GitHub runners (Linux: the static musl build of `rust/Dockerfile.build` on `ubuntu-24.04` and `ubuntu-24.04-arm`; macOS: `macos-15` for arm64 and the Intel image `macos-15-intel` for x86_64), runs `cargo test` on macOS arm64, smoke-tests each binary (`--version` and a render that starts with `%PDF-`) and writes `SHA256SUMS`. Pushing a `htmlpdf-v<version>` tag attaches them to the Release of that tag. It does not run on pull requests. Before tagging, run "release binaries" manually from the Actions tab (`workflow_dispatch`) and check the artifacts: a manual run is a dry run that only uploads workflow artifacts.

## How the image is published

`rust/Dockerfile` builds the binary (static musl) into a `FROM scratch` image that holds only `/htmlpdf` and the licence files. `.github/workflows/htmlpdf-image.yml` builds it for `linux/amd64` and `linux/arm64`, each on a native runner, and merges them into one tag. Pushing a `htmlpdf-v<version>` tag publishes `:<version>`, `:<major>.<minor>` and `:latest`; a manual run publishes `:edge`.
