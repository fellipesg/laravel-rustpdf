# Laravel PDF packages benchmark

Measured 2026-12-14 23:30 UTC. Docker `--cpus 4 --memory 4g`, 3 cold rounds, timeout 900 s. Method, options and caveats: see `README.md`.

## Versions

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
| htmlpdf | htmlpdf 0.5.0 / fulgur 0.41.0 (table-20k: htmlpdf 0.5.1) |
| kernel | Linux 7.0.14-linuxkit aarch64 |

## Cold: one fresh `php artisan bench:one` process per render (seconds: median / p95 over the rounds; with 3 rounds p95 is the slowest)

Wall time of the whole process (Laravel boot + render + write), measured by the parent. This is the web request or one-off job case.

| Document | dompdf | snappy (wkhtmltopdf) | Browsershot | spatie/laravel-pdf | laravel-rustpdf |
|---|---|---|---|---|---|
| invoice | 0.27 / 0.32 | 0.37 / 0.39 | 1.02 / 1.22 | 0.96 / 1.04 | 0.12 / 0.13 |
| report-50-fixed | 1.06 / 1.10 | 0.57 / 0.61 | 1.22 / 1.25 | 1.23 / 1.25 | 0.28 / 0.29 |
| report-50-gcpm | 1.08 / 1.20 | 0.56 / 0.68 | 1.28 / 1.63 | 1.28 / 1.68 | 0.24 / 0.25 |
| table-20k | **OOM** (306 s) | 8.01 / 8.67 | **OOM** (11.8 s) | **OOM** (10.9 s) | 2.89 / 3.26 |
| dashboard | 0.31 / 0.31 | 0.40 / 0.44 | 1.58 / 1.96 | 1.05 / 1.15 | 0.15 / 0.15 |
| fonts-images | 0.22 / 0.23 | 0.38 / 0.38 | 1.11 / 1.12 | 1.27 / 2.07 | 0.13 / 0.16 |
| tailwind | 0.15 / 0.16 | 0.37 / 0.39 | 1.15 / 1.24 | 1.14 / 1.14 | 0.13 / 0.14 |
| breaks | 0.32 / 0.32 | 0.38 / 0.60 | 1.02 / 1.39 | 1.00 / 1.12 | 0.12 / 0.16 |

## Warm: one long-lived PHP process rendering the same document N times (seconds: first render / median / p95 of the following renders)

A queue worker that stays up. Laravel is already booted and the package's classes loaded; each render builds a new document through the facade. N is 10, 5 or 3 depending on cost; documents whose cold render took over 30 s get a single process.

| Document | dompdf | snappy (wkhtmltopdf) | Browsershot | spatie/laravel-pdf | laravel-rustpdf |
|---|---|---|---|---|---|
| invoice | 0.14 / 0.13 / 0.13 (n=10) | 0.26 / 0.26 / 0.30 (n=10) | 0.99 / 1.01 / 1.52 (n=5) | 0.89 / 0.97 / 1.82 (n=10) | 0.01 / 0.01 / 0.03 (n=10) |
| report-50-fixed | 1.06 / 1.09 / 1.77 (n=5) | 0.48 / 0.47 / 0.57 (n=10) | 1.15 / 1.21 / 1.68 (n=5) | 1.15 / 1.17 / 1.52 (n=5) | 0.16 / 0.15 / 0.17 (n=10) |
| report-50-gcpm | 0.93 / 1.02 / 1.49 (n=5) | 0.46 / 0.46 / 0.48 (n=10) | 1.09 / 1.06 / 1.46 (n=5) | 1.03 / 1.04 / 1.08 (n=5) | 0.11 / 0.11 / 0.12 (n=10) |
| table-20k | - | 7.41 / 7.59 / 9.04 (n=3) | - | - | 2.86 / 2.83 / 3.04 (n=5) |
| dashboard | 0.15 / 0.13 / 0.18 (n=10) | 0.27 / 0.27 / 0.28 (n=10) | 0.88 / 0.89 / 1.53 (n=5) | 0.92 / 0.88 / 1.24 (n=5) | 0.01 / 0.01 / 0.02 (n=10) |
| fonts-images | 0.10 / 0.08 / 0.08 (n=10) | 0.27 / 0.27 / 0.28 (n=10) | 0.87 / 0.85 / 0.89 (n=5) | 1.04 / 1.08 / 2.61 (n=5) | 0.02 / 0.01 / 0.03 (n=10) |
| tailwind | 0.04 / 0.02 / 0.03 (n=10) | 0.26 / 0.26 / 0.26 (n=10) | 1.09 / 1.08 / 2.08 (n=5) | 1.08 / 1.08 / 1.99 (n=5) | 0.02 / 0.02 / 0.03 (n=10) |
| breaks | 0.24 / 0.21 / 0.25 (n=10) | 0.26 / 0.27 / 0.28 (n=10) | 0.92 / 0.88 / 1.70 (n=5) | 0.95 / 0.91 / 1.17 (n=10) | 0.02 / 0.01 / 0.02 (n=10) |

## Memory (MB): PHP peak / max RSS of the largest process (GNU time) / peak of the summed PSS of the whole process tree

PHP peak = `memory_get_peak_usage(true)` inside the render process. GNU time's max RSS is the largest single process it waited for. The tree figure is sampled every 20 ms from `/proc/*/smaps_rollup` over php + node + Chromium (or wkhtmltopdf / htmlpdf) in one extra cold run, PSS so shared pages are counted once.

| Document | dompdf | snappy (wkhtmltopdf) | Browsershot | spatie/laravel-pdf | laravel-rustpdf |
|---|---|---|---|---|---|
| invoice | 38 / 74 / 61 | 26 / 61 / 84 | 26 / 211 / 504 | 26 / 212 / 503 | 26 / 61 / 76 |
| report-50-fixed | 60 / 97 / 84 | 26 / 61 / 92 | 30 / 227 / 586 | 30 / 228 / 589 | 26 / 103 / 146 |
| report-50-gcpm | 60 / 97 / 84 | 26 / 61 / 92 | 28 / 229 / 588 | 30 / 229 / 593 | 26 / 113 / 158 |
| table-20k | - | 30 / 176 / 220 | - | - | 33 / 835 / 883 |
| dashboard | 36 / 71 / 58 | 26 / 61 / 85 | 26 / 215 / 508 | 26 / 212 / 513 | 26 / 61 / 78 |
| fonts-images | 34 / 70 / 57 | 26 / 61 / 86 | 26 / 215 / 505 | 26 / 213 / 505 | 26 / 61 / 49 |
| tailwind | 32 / 69 / 54 | 26 / 61 / 84 | 26 / 219 / 549 | 28 / 218 / 546 | 28 / 63 / 102 |
| breaks | 44 / 79 / 66 | 26 / 61 / 83 | 26 / 213 / 513 | 26 / 213 / 516 | 26 / 61 / 47 |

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
| tailwind | 7/13, RMSE 0.303 | 8/13, RMSE 0.301 | 13/13, RMSE 0.000 | 13/13, RMSE 0.000 | 13/13, RMSE 0.252 |
| breaks | 10/19, RMSE 0.080 | 8/19, RMSE 0.066 | 19/19, RMSE 0.000 | 19/19, RMSE 0.000 | 17/19, RMSE 0.010 |

## Bulk: 100 invoices to 100 separate files, in one long-lived PHP process (warm)

The `invoice` fixture rendered again and again, each package the natural way: a loop of facade calls; laravel-rustpdf also with `Pdf::batch()->jobs(4)` (one `htmlpdf batch` process, 4 workers). A loop that passes a 180 s budget stops and reports how many documents it did render (N). Total = wall time of the loop inside the process (median of the rounds). Memory: PHP peak / max RSS of the largest process / peak summed PSS of the whole process tree.

| Approach | N rendered | Total (s) | docs/s | Memory (MB) | ok rounds |
|---|---|---|---|---|---|
| dompdf (loop) | 100 | 13.2 | 7.6 | 68 / 105 / 92 | 3/3 |
| snappy (loop) | 100 | 26.8 | 3.7 | 26 / 61 / 84 | 3/3 |
| Browsershot (loop) | 100 | 90.9 | 1.1 | 26 / 217 / 547 | 3/3 |
| spatie/laravel-pdf (loop) | 100 | 97.4 | 1.0 | 26 / 218 / 529 | 3/3 |
| laravel-rustpdf (loop) | 100 | 0.97 | 103.4 | 26 / 60 / 85 | 3/3 |
| laravel-rustpdf `Pdf::batch()` jobs(4) | 100 | 0.37 | 272.6 | 26 / 61 / 193 | 3/3 |

## Failures

- `table-20k` / dompdf: **OOM** after 306 s
- `table-20k` / Browsershot: **OOM** after 11.8 s: Symfony\Component\Process\Exception\ProcessFailedException: The command "PATH=$PATH:/usr/local/bin:/opt/homebrew/bin NODE_PATH=`npm root -g`  "node" '/app/vendor/spatie/browsershot/src/../bin/browser.cjs' '{"url":"file:\/\/\/tmp\/1315770387-0672456001797291363\/index.html","action":"pdf","options":{
- `table-20k` / spatie/laravel-pdf: **OOM** after 10.9 s: Symfony\Component\Process\Exception\ProcessFailedException: The command "PATH=$PATH:/usr/local/bin:/opt/homebrew/bin NODE_PATH=`npm root -g`  "node" '/app/vendor/spatie/browsershot/src/../bin/browser.cjs' '-f file:///tmp/995788437-0438102001797291375/command.js'" failed.  Exit Code: 1(General error)

## Options used (exactly as run)

- **barryvdh/laravel-dompdf**: `Pdf::loadHTML($html)->setBasePath($dir)->setOption(['chroot' => $dir])->setPaper('a4')->output()   [margins: the document's @page; a document without one gets '@page { margin: 10mm }' prepended]. Defaults otherwise (enable_remote=false, font subsetting on, html5 parser on).`
- **barryvdh/laravel-snappy (wkhtmltopdf)**: `SnappyPdf::loadFile($path)->setPaper('a4')->setOption('enable-local-file-access', true)->setOption('encoding', 'UTF-8')->setOption('margin-top|right|bottom|left', '<mm>mm')->output()   [margin: the document's @page margin, else 10mm; wkhtmltopdf has no @page margin support]. Snappy defaults otherwise (config/snappy.php: binary /usr/local/bin/wkhtmltopdf, no timeout).`
- **spatie/browsershot (Chromium)**: `Browsershot::html($htmlWithBaseHref)->setChromePath('/usr/bin/chromium')->noSandbox()->allowLocalFileAccess()->addChromiumArguments(['disable-dev-shm-usage'])->timeout(900)->format('A4')->showBackground() + (document has @page margin ? setOption('preferCSSPageSize', true) : margins(10,10,10,10,'mm'))->pdf()   [html(): relative assets need a <base href="file://dir/"> injected, file:// URLs are refused by Browsershot]. Node 20, puppeteer 24, one Node+Chromium launch per call.`
- **spatie/laravel-pdf (Browsershot driver)**: `SpatiePdf::html($htmlWithBaseHref)->format('a4') + (no @page margin ? margins(10,10,10,10) : nothing)->withBrowsershot(fn ($b) => $b->setChromePath('/usr/bin/chromium')->noSandbox()->allowLocalFileAccess()->addChromiumArguments(['disable-dev-shm-usage'])->timeout(900) + (@page margin ? setOption('preferCSSPageSize', true) : ()))->base64()   [default 'browsershot' driver, which adds showBackground()].`
- **rustpdf/laravel-rustpdf**: `Pdf::loadHTML($html)->setBasePath($dir)->setPaper('a4') + (no @page margin ? setOption('margin', 10) : nothing)->output()   [margins: the document's @page; RUSTPDF_TIMEOUT=900, binary htmlpdf static musl].`
- **rustpdf/laravel-rustpdf, bulk batch**: `Pdf::batch()->setPaper('a4')->jobs(4)->addFile($path, $out, [], $i) x100 ->run()   [bulk scenario only: one htmlpdf batch process, 4 workers].`

## Machine and method

Apple M1 Pro, macOS 27.2.1, Docker Desktop VM (4 CPUs, 7.7 GB), container limited with `--cpus 4 --memory 4g --memory-swap 4g`, arm64, image `rustpdf-laravel-bench` (debian trixie). The run started after `docker ps` showed no Rust build containers (`run.sh --wait-quiet`). The `htmlpdf` binary (0.5.0) is copied into the image, not bind-mounted. 3 cold rounds interleaved across packages, then a sampled-memory run and the warm loop per (document, package), then the bulk scenario (3 rounds plus one sampled run per approach). Full method, options and caveats: `README.md`.

## Notes

These notes are hand-written (`NOTES.md`, appended by `report.php`); the tables above are generated by `run.sh`.

- **Cold vs warm.** Every cold figure includes `php artisan` boot (about 0.1 s, identical for all five packages). Warm figures are closest to render-only cost: laravel-rustpdf renders the small fixtures in 10-20 ms, dompdf in 20-240 ms, wkhtmltopdf in about 270 ms (a process spawn each time), Browsershot and laravel-pdf in 0.9-1.1 s (a Node + Chromium launch each time; there is no warm state to exploit).
- **Bulk.** 100 invoices to 100 files in one PHP process: laravel-rustpdf renders them in 0.97 s as a loop (103 docs/s, a process per document) and in 0.37 s with `Pdf::batch()->jobs(4)` (273 docs/s, one `htmlpdf` process, 4 workers). dompdf takes 13.2 s (7.6 docs/s), wkhtmltopdf 26.8 s (3.7 docs/s), Browsershot 90.9 s (1.1 docs/s) and laravel-pdf 97.4 s (1.0 docs/s). All five finished all 100 documents (N = 100, below the 180 s budget) in all 3 rounds. Memory: the batch peaks at about 190 MB PSS across its workers, the loops of the Chromium packages at about 550 MB.
- **table-20k.** wkhtmltopdf (8 s, 328 pages) and laravel-rustpdf (2.9 s, 364 pages) finish; laravel-rustpdf was measured with htmlpdf 0.5.1, the first release that lays out tables of more than 10,000 rows in full; page counts differ because the engines paginate differently, and there is no Chrome reference. Browsershot and laravel-pdf are killed by the cgroup OOM killer within 11-12 s (Chromium in the 4 GB cap). dompdf was OOM-killed after 306 s in this run (an earlier run of the same configuration hit the 900 s timeout, another stopped at 267 s: it is slow and memory-hungry, so which limit fires first varies). laravel-rustpdf's peak (about 0.85 GB RSS) is the highest of the packages that finished.
- **Memory.** Browsershot and laravel-pdf: about 210 MB in the largest process and 500-600 MB PSS across the process tree for any document, plus 26 MB of PHP. laravel-rustpdf and wkhtmltopdf: 60 MB largest process, 50-100 MB tree on small documents. dompdf: PHP 32-60 MB. The tree figure is a 20 ms sample of one extra run, so a short-lived peak can be missed (laravel-rustpdf's tree figure is below its own max RSS on `fonts-images` and `breaks` for that reason).
- **Fidelity.** Browsershot and laravel-pdf give identical pages (RMSE 0.000) with these options. laravel-rustpdf passes at least as many checks as dompdf and wkhtmltopdf on every fixture except that it misses 1 check on `invoice` (8/9) and 2 on `breaks` (17/19), and has the lowest RMSE of the non-Chrome packages on every fixture (`tailwind` 0.252 against 0.30: on that page RMSE is dominated by colour and layout differences and the checks are the better signal, 13/13 for laravel-rustpdf against 7-8/13). dompdf and wkhtmltopdf paginate `breaks` into 15 and 10 pages against Chrome's 17, and wkhtmltopdf halves the `report-50-*` documents to 25 pages. `table-20k` has check results only.
- **`chrome_exempt` checks** (see `../RESULTS.md`) count as failures for Browsershot, which is why it is at 1/2 on `report-50-fixed`.
- **A pitfall found on the way:** `Browsershot::html()` blocks local files by default, so relative CSS, images and fonts silently do not load (a first run of this benchmark had Chrome at 7/13 and 2 pages on `tailwind`). The adapters call `allowLocalFileAccess()`; a real user with local assets has to do the same.
- **PDF size.** dompdf output is 0.6-1 MB for one-page fixtures (it embeds the fonts without subsetting); the others are 20-230 KB. laravel-rustpdf's `tailwind` file is 443 KB (it embeds a larger font set).
- Single machine, one architecture: compare packages with each other, not absolute numbers elsewhere.

