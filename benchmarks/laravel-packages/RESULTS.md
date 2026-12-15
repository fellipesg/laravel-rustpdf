# Laravel PDF packages benchmark

- **Measured:** 2026-12-15 13:52 UTC (laravel-rustpdf rows; the other packages were measured on an earlier day in the same configuration)
- **htmlpdf:** htmlpdf 0.5.1 / fulgur 0.41.0

Five ways to render HTML to PDF in a Laravel 12 application, each called through its own Laravel API the way an application would call it: barryvdh/laravel-dompdf, barryvdh/laravel-snappy (wkhtmltopdf), spatie/browsershot, spatie/laravel-pdf (both Chromium) and rustpdf/laravel-rustpdf (the `htmlpdf` binary). The engine-level companion, which calls the engines directly, is [`../RESULTS.md`](../RESULTS.md).

## Scope and caveats

- Single machine: Apple M1 Pro (arm64) running Docker Desktop (VM with 4 CPUs, 7.7 GB); the benchmark container is limited with `--cpus 4 --memory 4g --memory-swap 4g`. Absolute numbers will differ on other hardware, operating systems and documents; compare packages with each other.
- Eight documents (`benchmarks/fixtures`). Results on other documents can differ in either direction.
- Browsershot (Chromium) is the fidelity reference. The checks (`benchmarks/checks`) were written for this benchmark and are not an exhaustive conformance suite; RMSE is a layout distance on page 1, not a quality score.
- Cold figures include `php artisan` boot (about 0.1 s, the same for every package). Warm and bulk figures are closer to render-only cost.
- Failures (timeout, out of memory, crash) are recorded once and not retried.

## Environment

| Component | Version |
|---|---|
| `laravel/framework` | v12.77.0 |
| `barryvdh/laravel-dompdf` | v3.1.2 (dompdf/dompdf v3.1.6) |
| `barryvdh/laravel-snappy` | v1.0.5 (knplabs/knp-snappy v1.7.5) |
| `spatie/browsershot` | 5.5.4 |
| `spatie/laravel-pdf` | 2.14.0 |
| `rustpdf/laravel-rustpdf` | path repository @ dev-main |
| php | 8.4.28 (memory_limit=-1, opcache.cli off) |
| node | v20.19.2 |
| puppeteer | `-- puppeteer@24.43.0 |
| chromium | Chromium 156.0.8078.149 built on Debian GNU/Linux 13 (trixie) |
| wkhtmltopdf | wkhtmltopdf 0.12.6.1 (with patched qt) |
| htmlpdf | htmlpdf 0.5.1 / fulgur 0.41.0 |
| kernel | Linux 7.0.14-linuxkit aarch64 |

## Method

- Every package is called through its facade or builder in a real Laravel 12 app (production mode, `APP_DEBUG=false`); the exact calls are under *Options used*. All documents are rendered with the package's A4 setting, using the document's own `@page` margin where it has one and 10 mm otherwise.
- **Cold:** a fresh `php artisan bench:one <package> <document>` process per render; wall time of the whole process measured by the parent. 3 rounds, interleaved across packages; median and p95 reported (with 3 rounds, p95 is the slowest). Timeout 900 s.
- **Warm:** one long-lived PHP process renders the same document N times (10, 5 or 3 depending on cold cost; one process for documents whose cold render takes over 30 s, three otherwise).
- **Memory:** PHP peak (`memory_get_peak_usage(true)`); max RSS of the largest process (GNU `time`); and the peak of the summed PSS of the whole process tree (php + node + Chromium, or wkhtmltopdf, or htmlpdf), sampled every 20 ms from `/proc/*/smaps_rollup` in one extra cold run. A short-lived peak can be missed between samples.
- **Bulk:** 100 renders of the `invoice` fixture to 100 files from one long-lived PHP process, each package as a loop of facade calls; laravel-rustpdf is also measured with `Pdf::batch()->jobs(4)`. A loop that exceeds a 180 s budget stops and reports how many documents it rendered.
- Browsershot and spatie/laravel-pdf are given the HTML plus a `<base href>` and `allowLocalFileAccess()`, because `Browsershot::html()` does not load local CSS, images or fonts by default.

## Cold results: one fresh `php artisan bench:one` process per render (seconds: median / p95 over the rounds; with 3 rounds p95 is the slowest)

Wall time of the whole process (Laravel boot + render + write), measured by the parent. This is the web request or one-off job case.

| Document | dompdf | snappy (wkhtmltopdf) | Browsershot | spatie/laravel-pdf | laravel-rustpdf |
|---|---|---|---|---|---|
| invoice | 0.27 / 0.32 | 0.37 / 0.39 | 1.02 / 1.22 | 0.96 / 1.04 | 0.12 / 0.17 |
| report-50-fixed | 1.06 / 1.10 | 0.57 / 0.61 | 1.22 / 1.25 | 1.23 / 1.25 | 0.28 / 0.30 |
| report-50-gcpm | 1.08 / 1.20 | 0.56 / 0.68 | 1.28 / 1.63 | 1.28 / 1.68 | 0.25 / 0.34 |
| table-20k | failed: out of memory (4g cap) after 306 s | 8.01 / 8.67 | failed: out of memory (4g cap) after 11.8 s | failed: out of memory (4g cap) after 10.9 s | 3.53 / 3.70 |
| dashboard | 0.31 / 0.31 | 0.40 / 0.44 | 1.58 / 1.96 | 1.05 / 1.15 | 0.15 / 0.18 |
| fonts-images | 0.22 / 0.23 | 0.38 / 0.38 | 1.11 / 1.12 | 1.27 / 2.07 | 0.17 / 0.19 |
| tailwind | 0.20 / 0.28 | 0.39 / 0.69 | 1.75 / 4.66 | 1.79 / 2.74 | 0.16 / 0.20 |
| breaks | 0.32 / 0.32 | 0.38 / 0.60 | 1.02 / 1.39 | 1.00 / 1.12 | 0.12 / 0.13 |

## Warm results: one long-lived PHP process rendering the same document N times (seconds: first render / median / p95 of the following renders)

A queue worker that stays up. Laravel is already booted and the package's classes loaded; each render builds a new document through the facade. N is 10, 5 or 3 depending on cost; documents whose cold render took over 30 s get a single process.

| Document | dompdf | snappy (wkhtmltopdf) | Browsershot | spatie/laravel-pdf | laravel-rustpdf |
|---|---|---|---|---|---|
| invoice | 0.14 / 0.13 / 0.13 (n=10) | 0.26 / 0.26 / 0.30 (n=10) | 0.99 / 1.01 / 1.52 (n=5) | 0.89 / 0.97 / 1.82 (n=10) | 0.01 / 0.01 / 0.01 (n=10) |
| report-50-fixed | 1.06 / 1.09 / 1.77 (n=5) | 0.48 / 0.47 / 0.57 (n=10) | 1.15 / 1.21 / 1.68 (n=5) | 1.15 / 1.17 / 1.52 (n=5) | 0.16 / 0.15 / 0.16 (n=10) |
| report-50-gcpm | 0.93 / 1.02 / 1.49 (n=5) | 0.46 / 0.46 / 0.48 (n=10) | 1.09 / 1.06 / 1.46 (n=5) | 1.03 / 1.04 / 1.08 (n=5) | 0.13 / 0.12 / 0.15 (n=10) |
| table-20k | - | 7.41 / 7.59 / 9.04 (n=3) | - | - | 2.90 / 2.92 / 3.30 (n=5) |
| dashboard | 0.15 / 0.13 / 0.18 (n=10) | 0.27 / 0.27 / 0.28 (n=10) | 0.88 / 0.89 / 1.53 (n=5) | 0.92 / 0.88 / 1.24 (n=5) | 0.02 / 0.02 / 0.02 (n=10) |
| fonts-images | 0.10 / 0.08 / 0.08 (n=10) | 0.27 / 0.27 / 0.28 (n=10) | 0.87 / 0.85 / 0.89 (n=5) | 1.04 / 1.08 / 2.61 (n=5) | 0.01 / 0.01 / 0.01 (n=10) |
| tailwind | 0.04 / 0.02 / 0.03 (n=10) | 0.26 / 0.26 / 0.27 (n=10) | 1.36 / 1.23 / 2.19 (n=5) | 1.14 / 1.17 / 1.38 (n=5) | 0.02 / 0.02 / 0.07 (n=10) |
| breaks | 0.24 / 0.21 / 0.25 (n=10) | 0.26 / 0.27 / 0.28 (n=10) | 0.92 / 0.88 / 1.70 (n=5) | 0.95 / 0.91 / 1.17 (n=10) | 0.02 / 0.01 / 0.01 (n=10) |

## Memory (MB): PHP peak / max RSS of the largest process (GNU time) / peak of the summed PSS of the whole process tree

PHP peak = `memory_get_peak_usage(true)` inside the render process. GNU time's max RSS is the largest single process it waited for. The tree figure is sampled every 20 ms from `/proc/*/smaps_rollup` over php + node + Chromium (or wkhtmltopdf / htmlpdf) in one extra cold run, PSS so shared pages are counted once.

| Document | dompdf | snappy (wkhtmltopdf) | Browsershot | spatie/laravel-pdf | laravel-rustpdf |
|---|---|---|---|---|---|
| invoice | 38 / 74 / 61 | 26 / 61 / 84 | 26 / 211 / 504 | 26 / 212 / 503 | 26 / 60 / 84 |
| report-50-fixed | 60 / 97 / 84 | 26 / 61 / 92 | 30 / 227 / 586 | 30 / 228 / 589 | 26 / 97 / 146 |
| report-50-gcpm | 60 / 97 / 84 | 26 / 61 / 92 | 28 / 229 / 588 | 30 / 229 / 593 | 26 / 113 / 160 |
| table-20k | - | 30 / 176 / 220 | - | - | 33 / 834 / 884 |
| dashboard | 36 / 71 / 58 | 26 / 61 / 85 | 26 / 215 / 508 | 26 / 212 / 513 | 26 / 60 / 79 |
| fonts-images | 34 / 70 / 57 | 26 / 61 / 86 | 26 / 215 / 505 | 26 / 213 / 505 | 26 / 60 / 88 |
| tailwind | 32 / 69 / 53 | 26 / 60 / 84 | 26 / 219 / 546 | 26 / 218 / 550 | 28 / 62 / 97 |
| breaks | 44 / 79 / 66 | 26 / 61 / 83 | 26 / 213 / 513 | 26 / 213 / 516 | 26 / 60 / 88 |

## Pages / PDF size (KB)

| Document | dompdf | snappy (wkhtmltopdf) | Browsershot | spatie/laravel-pdf | laravel-rustpdf |
|---|---|---|---|---|---|
| invoice | 1 / 862 | 1 / 28 | 1 / 53 | 1 / 53 | 1 / 37 |
| report-50-fixed | 50 / 1,021 | 25 / 267 | 50 / 681 | 50 / 681 | 50 / 222 |
| report-50-gcpm | 50 / 1,011 | 25 / 267 | 50 / 675 | 50 / 675 | 50 / 216 |
| table-20k | - | 328 / 1,856 | - | - | 364 / 2,124 |
| dashboard | 2 / 871 | 2 / 34 | 1 / 56 | 1 / 56 | 1 / 44 |
| fonts-images | 1 / 610 | 1 / 35 | 1 / 50 | 1 / 50 | 1 / 44 |
| tailwind | 2 / 5 | 1 / 21 | 1 / 226 | 1 / 226 | 1 / 443 |
| breaks | 15 / 867 | 10 / 38 | 17 / 136 | 17 / 136 | 17 / 211 |

## Fidelity: style and page-break checks passed / total, page-1 RMSE against Browsershot's PDF (0 = identical)

Checks are `benchmarks/checks/*.json`, evaluated with the existing `checks/run.php`; RMSE is the existing `compare/compare.php` (72 dpi, ImageMagick). Browsershot is Chrome, so it is the reference (RMSE 0; the few `chrome_exempt` checks count against it, see `../RESULTS.md`). Where Browsershot produced no PDF there is no RMSE. spatie/laravel-pdf drives the same Chrome with different defaults, so its RMSE shows how far two Chrome setups drift.

| Document | dompdf | snappy (wkhtmltopdf) | Browsershot | spatie/laravel-pdf | laravel-rustpdf |
|---|---|---|---|---|---|
| invoice | 9/9, RMSE 0.164 | 9/9, RMSE 0.187 | 9/9, RMSE 0.000 | 9/9, RMSE 0.000 | 8/9, RMSE 0.089 |
| report-50-fixed | 1/2, RMSE 0.239 | 0/2, RMSE 0.226 | 1/2, RMSE 0.000 | 1/2, RMSE 0.000 | 2/2, RMSE 0.118 |
| report-50-gcpm | 1/5, RMSE 0.235 | 0/5, RMSE 0.224 | 5/5, RMSE 0.000 | 5/5, RMSE 0.000 | 5/5, RMSE 0.109 |
| table-20k | - | 4/4, RMSE - | - | - | 4/4, RMSE - |
| dashboard | 3/7, RMSE 0.132 | 3/7, RMSE 0.143 | 7/7, RMSE 0.000 | 7/7, RMSE 0.000 | 7/7, RMSE 0.049 |
| fonts-images | 5/5, RMSE 0.218 | 5/5, RMSE 0.209 | 5/5, RMSE 0.000 | 5/5, RMSE 0.000 | 5/5, RMSE 0.048 |
| tailwind | 7/13, RMSE 0.303 | 8/13, RMSE 0.300 | 13/13, RMSE 0.000 | 13/13, RMSE 0.000 | 13/13, RMSE 0.034 |
| breaks | 10/19, RMSE 0.080 | 8/19, RMSE 0.066 | 19/19, RMSE 0.000 | 19/19, RMSE 0.000 | 17/19, RMSE 0.010 |

## Bulk: 100 invoices to 100 separate files, in one long-lived PHP process (warm)

The `invoice` fixture rendered again and again, each package the natural way: a loop of facade calls; laravel-rustpdf also with `Pdf::batch()->jobs(4)` (one `htmlpdf batch` process, 4 workers: the batch row uses 4 workers in parallel, while every other package renders one document at a time, so the loop rows, including laravel-rustpdf's loop, are the like-for-like comparison). A loop that passes a 180 s budget stops and reports how many documents it did render (N). Total = wall time of the loop inside the process (median of the rounds). Memory: PHP peak / max RSS of the largest process / peak summed PSS of the whole process tree.

| Approach | N rendered | Total (s) | docs/s | Memory (MB) | ok rounds |
|---|---|---|---|---|---|
| dompdf (loop) | 100 | 13.2 | 7.6 | 68 / 105 / 92 | 3/3 |
| snappy (loop) | 100 | 26.8 | 3.7 | 26 / 61 / 84 | 3/3 |
| Browsershot (loop) | 100 | 90.9 | 1.1 | 26 / 217 / 547 | 3/3 |
| spatie/laravel-pdf (loop) | 100 | 97.4 | 1.0 | 26 / 218 / 529 | 3/3 |
| laravel-rustpdf (loop) | 100 | 0.92 | 108.2 | 26 / 60 / 87 | 3/3 |
| laravel-rustpdf `Pdf::batch()` jobs(4) | 100 | 0.33 | 306.6 | 26 / 60 / 182 | 3/3 |

## Failures

- `table-20k` / dompdf: failed: out of memory (4g cap) after 306 s
- `table-20k` / Browsershot: failed: out of memory (4g cap) after 11.8 s: Symfony\Component\Process\Exception\ProcessFailedException: The command "PATH=$PATH:/usr/local/bin:/opt/homebrew/bin NODE_PATH=`npm root -g`  "node" '/app/vendor/spatie/browsershot/src/../bin/browser.cjs' '{"url":"file:\/\/\/tmp\/1315770387-0672456001797291363\/index.html","action":"pdf","options":{
- `table-20k` / spatie/laravel-pdf: failed: out of memory (4g cap) after 10.9 s: Symfony\Component\Process\Exception\ProcessFailedException: The command "PATH=$PATH:/usr/local/bin:/opt/homebrew/bin NODE_PATH=`npm root -g`  "node" '/app/vendor/spatie/browsershot/src/../bin/browser.cjs' '-f file:///tmp/995788437-0438102001797291375/command.js'" failed.  Exit Code: 1(General error)

## Options used (exactly as run)

- **barryvdh/laravel-dompdf**: `Pdf::loadHTML($html)->setBasePath($dir)->setOption(['chroot' => $dir])->setPaper('a4')->output()   [margins: the document's @page; a document without one gets '@page { margin: 10mm }' prepended]. Defaults otherwise (enable_remote=false, font subsetting on, html5 parser on).`
- **barryvdh/laravel-snappy (wkhtmltopdf)**: `SnappyPdf::loadFile($path)->setPaper('a4')->setOption('enable-local-file-access', true)->setOption('encoding', 'UTF-8')->setOption('margin-top|right|bottom|left', '<mm>mm')->output()   [margin: the document's @page margin, else 10mm; wkhtmltopdf has no @page margin support]. Snappy defaults otherwise (config/snappy.php: binary /usr/local/bin/wkhtmltopdf, no timeout).`
- **spatie/browsershot (Chromium)**: `Browsershot::html($htmlWithBaseHref)->setChromePath('/usr/bin/chromium')->noSandbox()->allowLocalFileAccess()->addChromiumArguments(['disable-dev-shm-usage'])->timeout(900)->format('A4')->showBackground() + (document has @page margin ? setOption('preferCSSPageSize', true) : margins(10,10,10,10,'mm'))->pdf()   [html(): relative assets need a <base href="file://dir/"> injected, file:// URLs are refused by Browsershot]. Node 20, puppeteer 24, one Node+Chromium launch per call.`
- **spatie/laravel-pdf (Browsershot driver)**: `SpatiePdf::html($htmlWithBaseHref)->format('a4') + (no @page margin ? margins(10,10,10,10) : nothing)->withBrowsershot(fn ($b) => $b->setChromePath('/usr/bin/chromium')->noSandbox()->allowLocalFileAccess()->addChromiumArguments(['disable-dev-shm-usage'])->timeout(900) + (@page margin ? setOption('preferCSSPageSize', true) : ()))->base64()   [default 'browsershot' driver, which adds showBackground()].`
- **rustpdf/laravel-rustpdf**: `Pdf::loadHTML($html)->setBasePath($dir)->setPaper('a4') + (no @page margin ? setOption('margin', 10) : nothing)->output()   [margins: the document's @page; RUSTPDF_TIMEOUT=900, binary htmlpdf static musl].`
- **rustpdf/laravel-rustpdf, bulk batch**: `Pdf::batch()->setPaper('a4')->jobs(4)->addFile($path, $out, [], $i) x100 ->run()   [bulk scenario only: one htmlpdf batch process, 4 workers].`

## Notes on the results

These notes are hand-written (`NOTES.md`, appended by `report.php`); the tables above are generated by `run.sh`. The laravel-rustpdf rows (including the bulk scenario) were re-measured with htmlpdf 0.5.1; the other packages were measured earlier with the same configuration and unchanged versions, except the `tailwind` row, which was re-measured for every package after the adapters began reading `@page` margins from linked stylesheets (that fixture declares its 14 mm margin in `assets/tailwind.css`).

- **Cold vs warm.** Every cold figure includes `php artisan` boot (about 0.1 s, identical for all five packages). Warm figures are closest to render-only cost: laravel-rustpdf renders the small fixtures in 10-20 ms, dompdf in 20-240 ms, wkhtmltopdf in about 270 ms (a process spawn each time), Browsershot and laravel-pdf in 0.9-1.1 s (a Node + Chromium launch each time; there is no warm state to exploit).
- **Bulk.** 100 invoices to 100 files in one PHP process: laravel-rustpdf renders them in 0.92 s as a loop (108 docs/s, a process per document) and in 0.33 s with `Pdf::batch()->jobs(4)` (307 docs/s, one `htmlpdf` process, 4 workers). dompdf takes 13.2 s (7.6 docs/s), wkhtmltopdf 26.8 s (3.7 docs/s), Browsershot 90.9 s (1.1 docs/s) and laravel-pdf 97.4 s (1.0 docs/s). All packages finished all 100 documents (N = 100, below the 180 s budget) in all 3 rounds. Memory: the batch peaks at about 180 MB PSS across its workers, the loops of the Chromium packages at about 530-550 MB.
- **table-20k.** wkhtmltopdf (8.0 s, 328 pages) and laravel-rustpdf (3.5 s, 364 pages) finish; page counts differ because the engines paginate differently, and there is no Chrome reference. Browsershot and laravel-pdf are killed by the cgroup OOM killer within 11-12 s (Chromium in the 4 GB cap). dompdf was OOM-killed after 306 s in this run (an earlier run of the same configuration hit the 900 s timeout, another stopped at 267 s: it is slow and memory-hungry, so which limit fires first varies). laravel-rustpdf's peak (about 0.83 GB RSS, 0.88 GB across the process tree) is the highest of the packages that finished. The engine-level benchmark (`../RESULTS.md`) shows the same document through the `htmlpdf` binary directly (3.18 s, 364 pages); the difference here is the `artisan` boot and PHP overhead.
- **Memory.** Browsershot and laravel-pdf: about 210-230 MB in the largest process and 500-600 MB PSS across the process tree for any document, plus 26-30 MB of PHP. laravel-rustpdf and wkhtmltopdf: about 60 MB largest process, 75-95 MB tree on small documents. dompdf: PHP 32-60 MB. The tree figure is a 20 ms sample of one extra run, so a short-lived peak can be missed.
- **Fidelity.** Browsershot and laravel-pdf give identical pages (RMSE 0.000) with these options. laravel-rustpdf has the lowest RMSE of the non-Chrome packages on every fixture and passes at least as many checks as dompdf and wkhtmltopdf on every fixture except `invoice`, where it fails 1 check (8/9; dompdf and wkhtmltopdf pass 9/9: the floated notes and totals are not laid out side by side). On `breaks` it passes 17/19 against 10/19 for dompdf and 8/19 for wkhtmltopdf. On `tailwind` RMSE is 0.034 against 0.30 for dompdf and wkhtmltopdf, and the checks are 13/13 against 7-8/13. dompdf and wkhtmltopdf paginate `breaks` into 15 and 10 pages against Chrome's 17, and wkhtmltopdf halves the `report-50-*` documents to 25 pages. `table-20k` has check results only.
- **`chrome_exempt` checks** (see `../RESULTS.md`) count as failures for Browsershot, which is why it is at 1/2 on `report-50-fixed`.
- **PDF size.** dompdf output is 0.6-1 MB for one-page fixtures (it embeds the fonts without subsetting); the others are 20-230 KB. laravel-rustpdf's `tailwind` file is 443 KB (the same size as the `htmlpdf` binary's output in the engine benchmark).
- Single machine, one architecture: compare packages with each other, not absolute numbers elsewhere.

## Reproduce

Prerequisites: Docker, and the htmlpdf binary for the container architecture at `bin/htmlpdf-linux-<arch>`. The script stages the package and the binary into the image, so a rebuild of `bin/` cannot change a run halfway. Do not run other heavy containers or builds during a run.

```bash
bash benchmarks/laravel-packages/run.sh                       # all packages, all documents, 3 rounds, --cpus 4 --memory 4g
bash benchmarks/laravel-packages/run.sh --packages rustpdf    # one package (see the note on results/ below)
```

Options: `--rounds`, `--timeout`, `--cpus`, `--memory`, `--packages`, `--fixture`, `--skip-build`. A run rewrites `results/`; to refresh a single package, back up `results/` first and merge that package's entries into `results.json` and `bulk.json`.

## Known limitations

- One machine, one architecture, 3 rounds per cell: differences of a few milliseconds are noise.
- Each document is a single fixture; the page counts and fidelity figures apply to these documents only.
- The memory tree figure is one sampled run (20 ms interval), not a distribution.
- Chromium runs with `--no-sandbox` and `--disable-dev-shm-usage` inside the container; a different container configuration can change its memory behaviour.
- The packages' default options are used apart from the ones listed under *Options used*; tuned configurations can perform differently.

