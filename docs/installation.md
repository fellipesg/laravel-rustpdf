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
COPY --from=fellipesg/htmlpdf:0.5 /htmlpdf /usr/local/bin/htmlpdf
```

The image tag matches the `htmlpdf --version` line (`0.5` follows every 0.5.x release; `0.5.1` pins one; `latest` and `edge` also exist). The same image is also published at `ghcr.io/fellipesg/htmlpdf`, which has no Docker Hub pull rate limit. The binary is a single static file (about 27 MB, with the DejaVu and Liberation fonts included) with no runtime dependencies, so it works on Debian, Ubuntu and Alpine based images, on amd64 and arm64.

Keep the binary inside the image rather than on a bind mount: on Docker Desktop a binary run from a bind mount is paged in through virtiofs and starts much slower.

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
# htmlpdf 0.5.1
# fulgur 0.41.0
```

Use the same major.minor for the package and the binary: they talk through the contract in [`rust/README.md`](../rust/README.md).

## How the image is published

`rust/Dockerfile` builds the binary (static musl) into a `FROM scratch` image that holds only `/htmlpdf` and the licence files. `.github/workflows/htmlpdf-image.yml` builds it for `linux/amd64` and `linux/arm64`, each on a native runner, and merges them into one tag. Pushing a `htmlpdf-v<version>` tag publishes `:<version>`, `:<major>.<minor>` and `:latest`; a manual run publishes `:edge`.
