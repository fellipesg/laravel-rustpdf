# Laravel PDF packages benchmark

Which package should a Laravel developer pick for HTML to PDF? This benchmark answers with numbers, through each
package's real Laravel API, called the way a user would call it (facade or builder, in a real Laravel 12 app).

It is the package-level sibling of `../` (the engine-level benchmark, which calls dompdf, Chrome, wkhtmltopdf and
the Rust binary directly). Results for the public fixtures are in [`RESULTS.md`](RESULTS.md).

## What is compared

| Package | What it drives | Called as |
|---|---|---|
| `barryvdh/laravel-dompdf` | dompdf (pure PHP) | `Pdf::loadHTML($html)->setPaper('a4')->output()` |
| `barryvdh/laravel-snappy` | wkhtmltopdf 0.12.6.1, patched Qt | `SnappyPdf::loadFile($path)->setPaper('a4')->output()` |
| `spatie/browsershot` | Node + Puppeteer + system Chromium | `Browsershot::html($html)->format('A4')->showBackground()->pdf()` |
| `spatie/laravel-pdf` | the Browsershot driver (default) | `Pdf::html($html)->format('a4')->...->base64()` |
| `rustpdf/laravel-rustpdf` (this repo) | the static `htmlpdf` binary | `Pdf::loadHTML($html)->setPaper('a4')->output()` |

The exact options of every run are in `app-overlay/app/Bench/Renderers.php` and are copied into the `Options used`
section of each results file.

## What is measured

For every (document, package):

- **Cold**: a fresh `php artisan bench:one <package> <document>` process per render, wall time measured end to end
  by the parent (Laravel boot, package boot, render, PDF written). This is the web request or one-off job case.
  3 rounds, interleaved across packages, median reported with the min-max. A failure (timeout, OOM, crash) is
  recorded once and not retried.
- **Warm**: one long-lived PHP process (`bench:warm`) renders the same document N times, as a queue worker would.
  N is 10, 5 or 3 (by cold cost). Reported: the first render, and the median of the following ones. Three such
  processes for documents whose cold render takes 30 s or less, one otherwise.
- **Memory**: the PHP peak (`memory_get_peak_usage(true)`); the max RSS of the largest process (GNU `time`, same as
  the engine benchmark); and the peak of the summed PSS (and RSS) of the whole process tree (php + node + Chromium,
  or wkhtmltopdf, or htmlpdf), sampled every 20 ms from `/proc/*/smaps_rollup` in one extra cold run. PSS counts
  shared pages once, so it is the fairer figure for multi-process Chromium; the RSS sum is kept in `results.json`.
- **Bulk**: 100 renders of the `invoice` fixture to 100 separate files from one long-lived PHP process (`bench:bulk`),
  each package the natural way: a loop of facade calls. laravel-rustpdf has two rows, a plain loop and
  `Pdf::batch()->jobs(4)` (one `htmlpdf batch` process, 4 workers). **The batch row (0.33 s) uses 4 workers in
  parallel, while the other packages render one document at a time; the loop rows, laravel-rustpdf's 0.92 s among them,
  are the like-for-like comparison.** Reported: total wall time of the loop, docs/s,
  PHP peak and the max RSS / tree PSS of the whole run. A loop that exceeds a 180 s budget stops and reports the
  number of documents it did render (the table says N). 3 rounds, median.
- **Pages and PDF size**: `pdfinfo` and the byte size of the file.
- **Fidelity** (next to speed): for the public fixtures, the existing `../checks/run.php` (style and page-break checks)
  and `../compare/compare.php` (page-1 RMSE against Chrome) are run unmodified on the outputs (`fidelity.php` copies
  the PDFs into the layout those scripts expect). **Browsershot is Chrome, so it is the reference: RMSE 0.**

## Documents

Every file in `../fixtures/` (`invoice`, `report-50-fixed`, `report-50-gcpm`, `table-20k`,
   `dashboard`, `fonts-images`, `tailwind`, `breaks`). The generated ones (`report-50-*`, `table-20k`) come from
   `../fixtures/generate.php`; `run.sh` runs it when they are missing. `fixtures/real/vehicle-maintenance.html`
   (3 MB, not in the repo) is not part of the set.

## Paper and margins

A4 for every package. Margins: a document that declares `@page { margin: ... }` keeps it for the packages that honour
`@page` (dompdf, laravel-rustpdf, Chrome via `preferCSSPageSize`); wkhtmltopdf ignores `@page` margins, so it is given
the same value through `margin-*` options (parsed from the document). A document with no `@page` margin gets 10 mm
on every package through the package's own mechanism (dompdf has no margin API: `@page { margin: 10mm }` is prepended
to the HTML, which is its documented way).

## Environment

`Dockerfile` (arm64 or x86_64, `debian:trixie`, same base as `../Dockerfile`): PHP 8.4, composer, Node 20 with
`puppeteer` installed globally (no browser download; the system Chromium from Debian is used), wkhtmltopdf
0.12.6.1-3 patched Qt (same install as `../Dockerfile`), poppler, ImageMagick, GNU time, fonts (DejaVu, Liberation,
Noto). A fresh Laravel 12 app is created at build time with `composer create-project` and the five packages are
installed at pinned versions (build arguments at the top of the Dockerfile; ours is a path repository to a copy of
`src/`, `config/` and `composer.json` staged by `run.sh`). The only code on top of the skeleton is
`app-overlay/` (the artisan commands and the adapters). Versions are printed into every results file.

`run.sh` copies `bin/htmlpdf-linux-<arch>` into `.stage/` first, so rebuilding `bin/` during a run cannot change it.

Containers run with `--cpus 4 --memory 4g --memory-swap 4g` (OOM kills are detected from the cgroup's `oom_kill`
counter and recorded as `OOM`), per-render timeout 900 s (`TIMEOUT`).

## Running it

```bash
# prerequisites: Docker, and bin/htmlpdf-linux-<arch> (scripts/rust.sh build)
bash benchmarks/laravel-packages/run.sh                       # public fixtures: results/, RESULTS.md
bash benchmarks/laravel-packages/run.sh --wait-quiet          # first wait until no rust build containers are running
bash benchmarks/laravel-packages/run.sh --fixture invoice,dashboard --packages dompdf,rustpdf --rounds 1   # quick
```

A second data point on a different machine: the `benchmark` workflow (`.github/workflows/benchmark.yml`, manual
`workflow_dispatch` only) builds `htmlpdf` and runs this benchmark on a GitHub-hosted Linux x86_64 runner, and uploads
`results/` and `RESULTS.md` as an artifact. Nothing is committed automatically.

Output of a run: `results/results.json` (every run), `results/env.json` (versions, options), `results/fidelity.json`,
`results/pdf/*` (not committed), `RESULTS.md`.

Timing is only meaningful on an otherwise idle machine: close other containers and builds first (`--wait-quiet`
polls for the Rust build containers only).

## Caveats

- **Browsershot is Node + Chromium per call.** Every `->pdf()` spawns `node`, which launches Chromium, loads the page
  and exits. There is no persistent browser, so the "warm" case does not get faster the way a PHP-only package does:
  the cost is the process start. (A persistent browser needs your own Puppeteer server, which is outside what these
  packages do by themselves.) The same applies to `spatie/laravel-pdf`, which is Browsershot underneath.
- **`--no-sandbox`.** Chromium refuses to start as root in a container without it, so Browsershot and laravel-pdf are
  run with `noSandbox()` and `--disable-dev-shm-usage`, as every Docker deployment of these packages does. It is not
  a performance flag, but it is a security trade-off the other packages do not impose.
- **Browsershot's default timeout is 60 s**; it is raised to 900 s here to match the harness. laravel-rustpdf's
  default (120 s) is raised the same way. Snappy and dompdf have no default timeout.
- **Assets.** `Browsershot::html()` loads the HTML from a temporary file and refuses `file://` URLs, so a
  `<base href="file:///docs/">` is injected for Browsershot and laravel-pdf, with `allowLocalFileAccess()` (Browsershot blocks local files for `html()` by default, which silently drops local CSS, images and fonts). wkhtmltopdf runs through
  `loadFile()` with `enable-local-file-access`.
- **`php artisan` boot** (about 0.1-0.3 s of Laravel and the service providers of all five packages) is inside every
  cold figure for every package. In a real web request the framework is already booted by then; the warm column is
  the closest to render-only time. The boot cost is the same for all five packages, so it compresses ratios between
  the fast ones in the cold table.
- **dompdf and PHP memory.** The CLI `memory_limit` here is Debian's `-1`; a default FPM pool (128 MB) would fail
  sooner. The 4 GB container cap is what bounds PHP.
- **One engine, one page-1 RMSE.** RMSE is a coarse similarity score of page 1 only; the check files are the finer
  instrument for what differs. Chrome cannot render `table-20k` (see `../RESULTS.md`), so there is no reference for it.
- Single machine, single architecture (arm64 in a Docker Desktop VM on Apple silicon). Compare packages with each
  other, not absolute times with other hardware.
