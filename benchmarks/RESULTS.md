# Benchmark results

- **Measured:** 2026-12-15 13:51 UTC
- **htmlpdf:** htmlpdf 0.5.1 / fulgur 0.41.0

Five HTML-to-PDF engines render the same fixtures in the same container: dompdf (PHP), headless Chrome, wkhtmltopdf, fulgur-cli (the upstream fulgur 0.41 command-line tool) and htmlpdf (the binary behind laravel-rustpdf, `rust/`, which uses fulgur 0.41 as a library). For every (fixture, engine) the tables report wall time, peak memory, page count and output size, the result of automated checks on the PDF, and the pixel difference of page 1 against Chrome. A companion benchmark that drives the Laravel packages through their own APIs is in `laravel-packages/RESULTS.md`.

## Scope and caveats

- Single machine: Apple M1 Pro (arm64) running Docker with a 4-CPU / 7.7 GB VM; every engine runs inside one Debian container limited with `--memory 4g`. Absolute times will differ on other hardware, operating systems and documents; compare engines with each other, not with numbers measured elsewhere.
- Each fixture is one document. Results on other documents (different CSS, fonts, images, sizes) can differ in either direction.
- Chrome is used as the fidelity reference. The checks (`benchmarks/checks/<fixture>.json`) were written for this benchmark; they inspect the PDF text and layout (text present, page count, page breaks, elements on one line, repeated headers, fonts, images, colours) and are not an exhaustive conformance suite. The diff against Chrome is a layout distance on page 1, not a quality score.
- Timings include process start-up. Each engine is invoked once per document as a fresh process; a long-lived renderer (a warm PHP worker, a persistent browser) is not measured here.
- A run that fails (out of memory, timeout, no PDF) is reported as failed with the time and memory reached; it is not retried.

## Environment

| | |
|---|---|
| Host | Apple M1 Pro, macOS 27.2.1 |
| Docker | Docker 29.8.2 (VM: 4 CPUs, 7.7 GB RAM), image `rustpdf-bench`, base `debian:trixie`, arm64 |
| Container limits | `--memory 4g`, per-run timeout 900 s |
| dompdf | dompdf v3.1.6 (PHP 8.4.28), `memory_limit=-1`, `chroot` = fixtures dir, `isRemoteEnabled=false`, A4 |
| Chrome | Chromium 156.0.8078.129 built on Debian GNU/Linux 13 (trixie), `--headless --no-sandbox --disable-gpu --no-pdf-header-footer --print-to-pdf` |
| wkhtmltopdf | wkhtmltopdf 0.12.6.1 (with patched qt) (official patched-Qt 0.12.6.1-3 build from github.com/wkhtmltopdf/packaging; `--quiet --enable-local-file-access -s A4`, everything else default: smart shrinking on, 10 mm margins, no `--print-media-type`) |
| fulgur-cli | fulgur 0.41.0 (prebuilt upstream CLI, `fulgur render`; the runner scans the HTML and passes `-i` / `-f`) |
| htmlpdf | htmlpdf 0.5.1 / fulgur 0.41.0 (static musl binary from `scripts/rust.sh build`, `render --options {base_path: <fixtures dir>}`: no fonts configured, the embedded DejaVu set is used; paper from each fixture's `@page`) |

## Method

- 3 run(s) per (fixture, engine), median reported; `table-20k` is 1 run per engine. Runs are sequential, never concurrent.
- Wall time and max RSS come from GNU `time` around the whole process, the same way for every engine. Chrome's RSS is approximate: it is multi-process and GNU `time` reports the largest single process it waited for, not the sum.
- The notes under the summary table list a fixture only where an engine finished faster than htmlpdf by more than 20% and more than 0.05 s; smaller differences are within run-to-run noise.
- `PHP peak` is `memory_get_peak_usage(true)` inside the dompdf process.
- Checks: each PDF is converted to text/layout and evaluated against `benchmarks/checks/<fixture>.json`. Checks marked `chrome_exempt` cover cases Chrome cannot render or renders differently (see below); an engine without a PDF fails all its checks.
- Diff vs Chrome: normalized RMSE of page 1 rasterised at 72 dpi (0 = identical).

## Summary

Median wall time in seconds and checks passed per fixture. `failed` = the run did not produce a PDF (reason and time in the tables below).

| Fixture | dompdf wall (s) | Chrome (headless) wall (s) | wkhtmltopdf wall (s) | fulgur-cli 0.41 wall (s) | htmlpdf wall (s) | dompdf checks | wkhtmltopdf checks | fulgur-cli 0.41 checks | htmlpdf checks |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| invoice | 0.11 | 0.33 | 0.26 | 0.02 | 0.03 | 9/9 | 9/9 | 7/9 | 8/9 |
| report-50-fixed | 1.02 | 0.57 | 0.46 | 0.11 | 0.18 | 1/2 | 0/2 | 1/2 | 2/2 |
| report-50-gcpm | 0.85 | 0.55 | 0.50 | 0.64 | 0.14 | 1/5 | 0/5 | 5/5 | 5/5 |
| table-20k | failed | failed | 6.97 | 5.43 | 3.18 | 0/4 | 4/4 | 4/4 | 4/4 |
| dashboard | 0.11 | 0.49 | 0.26 | 0.02 | 0.03 | 3/7 | 4/7 | 7/7 | 7/7 |
| fonts-images | 0.08 | 0.30 | 0.25 | 0.02 | 0.03 | 5/5 | 5/5 | 4/5 | 5/5 |
| tailwind | 0.06 | 0.48 | 0.24 | 0.02 | 0.04 | 7/13 | 8/13 | 11/13 | 13/13 |
| breaks | 0.17 | 0.31 | 0.26 | 0.02 | 0.03 | 10/19 | 8/19 | 17/19 | 17/19 |

Notes on the table:

- `invoice`: htmlpdf passed 8/9 checks (see the failed checks list below).
- `report-50-fixed`: fulgur-cli 0.11 s, htmlpdf 0.18 s.
- `breaks`: htmlpdf passed 17/19 checks (see the failed checks list below).
- `table-20k`: dompdf failed: out of memory (4g cap) after 318 s.
- `table-20k`: Chrome (headless) failed: no PDF produced after 10.4 s.

## Checks and diff per fixture

Checks: `benchmarks/checks/<fixture>.json`; diff = page-1 RMSE against Chrome (0 is identical); time and RSS are medians of the runs; status is the suite status.

| Fixture | Engine | Checks passed | Diff vs Chrome | Wall (s) | Max RSS (MB) | Status |
|---|---|---:|---:|---:|---:|---|
| invoice | dompdf | 9/9 | 0.164 | 0.11 | 53 | ok |
| invoice | Chrome (headless) | 9/9 | reference | 0.33 | 212 | ok |
| invoice | wkhtmltopdf | 9/9 | 0.192 | 0.26 | 42 | ok |
| invoice | fulgur-cli 0.41 | 7/9 | 0.160 | 0.02 | 18 | ok |
| invoice | htmlpdf | 8/9 | 0.089 | 0.03 | 37 | ok |
| report-50-fixed | dompdf | 1/2 | 0.239 | 1.02 | 80 | ok |
| report-50-fixed | Chrome (headless) | 1/2 | reference | 0.57 | 230 | ok |
| report-50-fixed | wkhtmltopdf | 0/2 | 0.231 | 0.46 | 52 | ok |
| report-50-fixed | fulgur-cli 0.41 | 1/2 | 0.130 | 0.11 | 37 | ok |
| report-50-fixed | htmlpdf | 2/2 | 0.118 | 0.18 | 97 | ok |
| report-50-gcpm | dompdf | 1/5 | 0.235 | 0.85 | 74 | ok |
| report-50-gcpm | Chrome (headless) | 5/5 | reference | 0.55 | 230 | ok |
| report-50-gcpm | wkhtmltopdf | 0/5 | 0.229 | 0.50 | 48 | ok |
| report-50-gcpm | fulgur-cli 0.41 | 5/5 | 0.123 | 0.64 | 68 | ok |
| report-50-gcpm | htmlpdf | 5/5 | 0.109 | 0.14 | 113 | ok |
| table-20k | dompdf | 0/4 | - | - | - | failed: out of memory (4g cap) after 318 s |
| table-20k | Chrome (headless) | 0/4 | - | - | - | failed: no PDF produced after 10.4 s |
| table-20k | wkhtmltopdf | 4/4 | - | 6.97 | 175 | ok |
| table-20k | fulgur-cli 0.41 | 4/4 | - | 5.43 | 715 | ok |
| table-20k | htmlpdf | 4/4 | - | 3.18 | 839 | ok |
| dashboard | dompdf | 3/7 | 0.132 | 0.11 | 50 | ok |
| dashboard | Chrome (headless) | 7/7 | reference | 0.49 | 211 | ok |
| dashboard | wkhtmltopdf | 4/7 | 0.147 | 0.26 | 41 | ok |
| dashboard | fulgur-cli 0.41 | 7/7 | 0.110 | 0.02 | 19 | ok |
| dashboard | htmlpdf | 7/7 | 0.049 | 0.03 | 37 | ok |
| fonts-images | dompdf | 5/5 | 0.218 | 0.08 | 49 | ok |
| fonts-images | Chrome (headless) | 5/5 | reference | 0.30 | 211 | ok |
| fonts-images | wkhtmltopdf | 5/5 | 0.225 | 0.25 | 44 | ok |
| fonts-images | fulgur-cli 0.41 | 4/5 | 0.209 | 0.02 | 18 | ok |
| fonts-images | htmlpdf | 5/5 | 0.048 | 0.03 | 46 | ok |
| tailwind | dompdf | 7/13 | 0.305 | 0.06 | 40 | ok |
| tailwind | Chrome (headless) | 13/13 | reference | 0.48 | 221 | ok |
| tailwind | wkhtmltopdf | 8/13 | 0.306 | 0.24 | 41 | ok |
| tailwind | fulgur-cli 0.41 | 11/13 | 0.240 | 0.02 | 19 | ok |
| tailwind | htmlpdf | 13/13 | 0.033 | 0.04 | 53 | ok |
| breaks | dompdf | 10/19 | 0.080 | 0.17 | 62 | ok |
| breaks | Chrome (headless) | 19/19 | reference | 0.31 | 213 | ok |
| breaks | wkhtmltopdf | 8/19 | 0.067 | 0.26 | 40 | ok |
| breaks | fulgur-cli 0.41 | 17/19 | 0.010 | 0.02 | 19 | ok |
| breaks | htmlpdf | 17/19 | 0.010 | 0.03 | 39 | ok |

Chrome is the reference: every check it is evaluated on passes. Checks marked `chrome_exempt` (report-50-fixed: 1, table-20k: 4) cover cases Chrome cannot render or renders wrongly (`table-20k` has no Chrome PDF; the dompdf `position: fixed` idiom in `report-50-fixed`), so Chrome is shown as failing them; they still count for the other engines. An engine without a PDF fails all its checks.

### Failed checks, per engine

**dompdf** (28 failed)

- `breaks` / 17 pages, like Chrome (`breaks`): 15 pages (want 17-17)
- `breaks` / break-before: page starts a new page (first thing on p2) (`breaks`): page 1 starts with: [[P1-TOP]] Quebras de página
- `breaks` / ...and it is not on page 1 (`breaks`): [[BEFORE-PAGE]] on page 1 (want 2)
- `breaks` / page-break-before: always starts p3 (`breaks`): [[BEFORE-ALWAYS]] on page 2 (want 3)
- `breaks` / break-after: page: next block starts p4 (`breaks`): [[AFTER-NEXT]] on page 2 (want 4)
- `breaks` / <div style="page-break-after: always"> then next block on p5 (`breaks`): [[IDIOM-NEXT]] on page 3 (want 5)
- `breaks` / thead repeats on every page of the 70-row table (p8-10) (`breaks`): missing on pages 8,9,10
- `breaks` / last table row is on the third table page (`breaks`): [[LROW-070]] on page 7 (want 10)
- `breaks` / ...and rows are spread over p11-13 (5 per page) (`breaks`): [[TROW-14-L1]] on page 11 (want 13)
- `dashboard` / one page (`styles`): 2 pages (want 1-1)
- `dashboard` / KPI tiles in one row (flex) (`styles`): never on one line
- `dashboard` / three cards in one row (grid) (`styles`): never on one line
- `dashboard` / bar label and value on one line (`styles`): never on one line
- `report-50-fixed` / dompdf idiom: Página 2 de 50 on page 2 (Chrome cannot render this idiom) (`breaks`): not on page 2
- `report-50-gcpm` / margin-box header on every page (`breaks`): missing on pages 1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17,18,19,20,21,22,23,24,25,26,27,28,29,30,31,32,33,34,35,36,37,38,39,40,41,42,43,44,45,46,47,48,49,50
- `report-50-gcpm` / Página 1 de 50 on page 1 (`breaks`): not on page 1
- `report-50-gcpm` / Página 2 de 50 on page 2 (`breaks`): not on page 2
- `report-50-gcpm` / Página 50 de 50 on the last page (`breaks`): not on page 50
- `table-20k` / between 300 and 500 pages (Chrome cannot render 20,000 rows) (`breaks`): no PDF produced
- `table-20k` / thead repeated on page 2 (`breaks`): no PDF produced
- `table-20k` / thead repeated on the last page (`breaks`): no PDF produced
- `table-20k` / last row present (`content`): no PDF produced
- `tailwind` / fits on one page (`styles`): 2 pages (want 1-1)
- `tailwind` / grid-cols-3: three KPI values on one line (`styles`): never on one line
- `tailwind` / ...including the third (oklch colour card) (`styles`): never on one line
- `tailwind` / grid-cols-2: client and technician side by side (`styles`): never on one line
- `tailwind` / flex justify-between header: title and pill (`styles`): never on one line
- `tailwind` / text-uppercase applied (VEÍCULOS ATIVOS) (`styles`): not found

**wkhtmltopdf** (26 failed)

- `breaks` / 17 pages, like Chrome (`breaks`): 10 pages (want 17-17)
- `breaks` / break-before: page starts a new page (first thing on p2) (`breaks`): page 1 starts with: [[P1-TOP]] Quebras de página
- `breaks` / ...and it is not on page 1 (`breaks`): [[BEFORE-PAGE]] on page 1 (want 2)
- `breaks` / page-break-before: always starts p3 (`breaks`): [[BEFORE-ALWAYS]] on page 2 (want 3)
- `breaks` / break-after: page: next block starts p4 (`breaks`): [[AFTER-NEXT]] on page 2 (want 4)
- `breaks` / <div style="page-break-after: always"> then next block on p5 (`breaks`): [[IDIOM-NEXT]] on page 3 (want 5)
- `breaks` / ...and moved to the next page, not left straddling (`breaks`): [[CARD-SPACER]] p3, [[CARD-A-TOP]] p3
- `breaks` / thead repeats on every page of the 70-row table (p8-10) (`breaks`): missing on pages 8,9,10
- `breaks` / last table row is on the third table page (`breaks`): [[LROW-070]] on page 6 (want 10)
- `breaks` / ...and rows are spread over p11-13 (5 per page) (`breaks`): [[TROW-14-L1]] on page 8 (want 13)
- `breaks` / ...and the paragraph did break (9 lines then 3) (`breaks`): [[WID-L01]] p10, [[WID-L12]] p10
- `dashboard` / KPI tiles in one row (flex) (`styles`): never on one line
- `dashboard` / three cards in one row (grid) (`styles`): never on one line
- `dashboard` / bar label and value on one line (`styles`): never on one line
- `report-50-fixed` / 50 pages (`breaks`): 25 pages (want 50-50)
- `report-50-fixed` / dompdf idiom: Página 2 de 50 on page 2 (Chrome cannot render this idiom) (`breaks`): not on page 2
- `report-50-gcpm` / 50 pages (`breaks`): 25 pages (want 50-50)
- `report-50-gcpm` / margin-box header on every page (`breaks`): missing on pages 1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17,18,19,20,21,22,23,24,25
- `report-50-gcpm` / Página 1 de 50 on page 1 (`breaks`): not on page 1
- `report-50-gcpm` / Página 2 de 50 on page 2 (`breaks`): not on page 2
- `report-50-gcpm` / Página 50 de 50 on the last page (`breaks`): not on page 25
- `tailwind` / grid-cols-3: three KPI values on one line (`styles`): never on one line
- `tailwind` / ...including the third (oklch colour card) (`styles`): never on one line
- `tailwind` / grid-cols-2: client and technician side by side (`styles`): never on one line
- `tailwind` / flex justify-between header: title and pill (`styles`): never on one line
- `tailwind` / text-uppercase applied (VEÍCULOS ATIVOS) (`styles`): not found

**fulgur-cli 0.41** (8 failed)

- `breaks` / break-after: avoid: heading is not orphaned at the page bottom (`breaks`): [[HEAD-AVOID]] p6, [[HEAD-AVOID-BODY]] p7
- `breaks` / ...and the paragraph did break (9 lines then 3) (`breaks`): [[WID-L01]] p17, [[WID-L12]] p17
- `fonts-images` / PNG and JPEG both embedded (`styles`): 1 image(s) (want >= 2)
- `invoice` / key texts present (`content`): missing: Oficina Aurora Serviços Técnicos Ltda.
- `invoice` / float left notes and float right totals side by side (`styles`): never on one line
- `report-50-fixed` / dompdf idiom: Página 2 de 50 on page 2 (Chrome cannot render this idiom) (`breaks`): not on page 2
- `tailwind` / text with fi ligatures is extractable (Oficina Aurora Serviços Técnicos Ltda.) (`content`): not found
- `tailwind` / text-uppercase applied (VEÍCULOS ATIVOS) (`styles`): not found

**htmlpdf** (3 failed)

- `breaks` / break-after: avoid: heading is not orphaned at the page bottom (`breaks`): [[HEAD-AVOID]] p6, [[HEAD-AVOID-BODY]] p7
- `breaks` / ...and the paragraph did break (9 lines then 3) (`breaks`): [[WID-L01]] p17, [[WID-L12]] p17
- `invoice` / float left notes and float right totals side by side (`styles`): never on one line

## Results

| Fixture | Engine | Status | Wall (s) | Max RSS (MB) | PHP peak (MB) | PDF (KB) | Pages | Diff vs Chrome (RMSE) |
|---|---|---|---:|---:|---:|---:|---:|---:|
| invoice | dompdf | ok | 0.11 | 53 | 22 | 29 | 1 | 0.164 |
| invoice | Chrome (headless) | ok | 0.33 | 212 | - | 53 | 1 | reference |
| invoice | wkhtmltopdf | ok | 0.26 | 42 | - | 28 | 1 | 0.192 |
| invoice | fulgur-cli 0.41 | ok | 0.02 | 18 | - | 37 | 1 | 0.160 |
| invoice | htmlpdf | ok | 0.03 | 37 | - | 37 | 1 | 0.089 |
| report-50-fixed | dompdf | ok | 1.02 | 80 | 48 | 186 | 50 | 0.239 |
| report-50-fixed | Chrome (headless) | ok | 0.57 | 230 | - | 681 | 50 | reference |
| report-50-fixed | wkhtmltopdf | ok | 0.46 | 52 | - | 268 | 25 | 0.231 |
| report-50-fixed | fulgur-cli 0.41 | ok | 0.11 | 37 | - | 222 | 50 | 0.130 |
| report-50-fixed | htmlpdf | ok | 0.18 | 97 | - | 222 | 50 | 0.118 |
| report-50-gcpm | dompdf | ok | 0.85 | 74 | 42 | 176 | 50 | 0.235 |
| report-50-gcpm | Chrome (headless) | ok | 0.55 | 230 | - | 675 | 50 | reference |
| report-50-gcpm | wkhtmltopdf | ok | 0.50 | 48 | - | 268 | 25 | 0.229 |
| report-50-gcpm | fulgur-cli 0.41 | ok | 0.64 | 68 | - | 215 | 50 | 0.123 |
| report-50-gcpm | htmlpdf | ok | 0.14 | 113 | - | 216 | 50 | 0.109 |
| table-20k | dompdf | failed: out of memory (4g cap) after 318 s | - | (peak 4,074) | - | - | - | - |
| table-20k | Chrome (headless) | failed: no PDF produced after 10.4 s | - | (peak 217) | - | - | - | - |
| table-20k | wkhtmltopdf | ok | 6.97 | 175 | - | 1,821 | 313 | - |
| table-20k | fulgur-cli 0.41 | ok | 5.43 | 715 | - | 2,193 | 385 | - |
| table-20k | htmlpdf | ok | 3.18 | 839 | - | 2,124 | 364 | - |
| dashboard | dompdf | ok | 0.11 | 50 | 20 | 38 | 2 | 0.132 |
| dashboard | Chrome (headless) | ok | 0.49 | 211 | - | 56 | 1 | reference |
| dashboard | wkhtmltopdf | ok | 0.26 | 41 | - | 33 | 1 | 0.147 |
| dashboard | fulgur-cli 0.41 | ok | 0.02 | 19 | - | 34 | 1 | 0.110 |
| dashboard | htmlpdf | ok | 0.03 | 37 | - | 44 | 1 | 0.049 |
| fonts-images | dompdf | ok | 0.08 | 49 | 18 | 38 | 1 | 0.218 |
| fonts-images | Chrome (headless) | ok | 0.30 | 211 | - | 50 | 1 | reference |
| fonts-images | wkhtmltopdf | ok | 0.25 | 44 | - | 35 | 1 | 0.225 |
| fonts-images | fulgur-cli 0.41 | ok | 0.02 | 18 | - | 32 | 1 | 0.209 |
| fonts-images | htmlpdf | ok | 0.03 | 46 | - | 44 | 1 | 0.048 |
| tailwind | dompdf | ok | 0.06 | 40 | 8 | 5 | 2 | 0.305 |
| tailwind | Chrome (headless) | ok | 0.48 | 221 | - | 225 | 1 | reference |
| tailwind | wkhtmltopdf | ok | 0.24 | 41 | - | 25 | 1 | 0.306 |
| tailwind | fulgur-cli 0.41 | ok | 0.02 | 19 | - | 45 | 1 | 0.240 |
| tailwind | htmlpdf | ok | 0.04 | 53 | - | 443 | 1 | 0.033 |
| breaks | dompdf | ok | 0.17 | 62 | 32 | 34 | 15 | 0.080 |
| breaks | Chrome (headless) | ok | 0.31 | 213 | - | 136 | 17 | reference |
| breaks | wkhtmltopdf | ok | 0.26 | 40 | - | 38 | 10 | 0.067 |
| breaks | fulgur-cli 0.41 | ok | 0.02 | 19 | - | 211 | 17 | 0.010 |
| breaks | htmlpdf | ok | 0.03 | 39 | - | 211 | 17 | 0.010 |

The diff score is the normalized RMSE of page 1 (72 dpi) against Chrome (0 = identical, higher = further). It measures layout distance, not quality: Chrome does not render the `report-50-fixed` idiom as intended (see the `chrome_exempt` note), so that row's score is not meaningful.

## htmlpdf vs fulgur-cli

Both use fulgur 0.41. fulgur-cli is the upstream CLI driven by a shell runner that scans the HTML for assets and passes them with `-i` / `-f`; htmlpdf is a separate binary that uses fulgur as a library, parses options as JSON, scans the HTML for assets itself (skipped when the document has no `<img>`, `url(` or `<link`) and writes the PDF atomically.

| Fixture | fulgur-cli wall (s) | htmlpdf wall (s) | Delta | fulgur-cli RSS (MB) | htmlpdf RSS (MB) | Pages (cli / htmlpdf) | PDF KB (cli / htmlpdf) |
|---|---:|---:|---:|---:|---:|---:|---:|
| invoice | 0.02 | 0.03 | +0.01 s (+50%) | 18 | 37 | 1 / 1 | 37 / 37 |
| report-50-fixed | 0.11 | 0.18 | +0.07 s (+64%) | 37 | 97 | 50 / 50 | 222 / 222 |
| report-50-gcpm | 0.64 | 0.14 | -0.50 s (-78%) | 68 | 113 | 50 / 50 | 215 / 216 |
| table-20k | 5.43 | 3.18 | -2.25 s (-41%) | 715 | 839 | 385 / 364 | 2,193 / 2,124 |
| dashboard | 0.02 | 0.03 | +0.01 s (+50%) | 19 | 37 | 1 / 1 | 34 / 44 |
| fonts-images | 0.02 | 0.03 | +0.01 s (+50%) | 18 | 46 | 1 / 1 | 32 / 44 |
| tailwind | 0.02 | 0.04 | +0.02 s (+100%) | 19 | 53 | 1 / 1 | 45 / 443 |
| breaks | 0.02 | 0.03 | +0.01 s (+50%) | 19 | 39 | 17 / 17 | 211 / 211 |

Wall times of a few tens of milliseconds are dominated by process start-up and noise (median of the runs).

## Visual comparison (page 1, 72 dpi: Chrome | dompdf | wkhtmltopdf | htmlpdf; fulgur-cli is in the tables but not drawn)

### invoice

Invoice (1 page, tables + floats + logo)

![invoice](results/montage/invoice.png)

### report-50-fixed

Report, dompdf idiom (`position: fixed` header/footer, `counter(page)`)

![report-50-fixed](results/montage/report-50-fixed.png)

### report-50-gcpm

Report, CSS Paged Media (`@page` margin boxes)

![report-50-gcpm](results/montage/report-50-gcpm.png)

fulgur stderr: `ERROR: Unexpected token` (7 line(s) in the last 8 kept); exit code 0 and PDF written.

### table-20k

Table, 20,000 rows (repeating `thead`)

![table-20k](results/montage/table-20k.png)

### dashboard

Dashboard (flexbox, grid, CSS bars, inline SVG)

![dashboard](results/montage/dashboard.png)

### fonts-images

Custom font + PNG/JPEG

![fonts-images](results/montage/fonts-images.png)

### tailwind

Tailwind v4 report card (linked compiled CSS: flex, grid, ring, oklch, `@layer`)

![tailwind](results/montage/tailwind.png)

### breaks

Page-break behaviour (forced breaks, `break-inside`/`break-after: avoid`, repeating `thead`, `orphans`/`widows`)

![breaks](results/montage/breaks.png)

## Reproduce

Prerequisites: Docker, and the htmlpdf binary for the container architecture at `bin/htmlpdf-linux-<arch>` (`scripts/rust.sh build`, or the release binary). Everything else is built into the benchmark image. Do not run other heavy containers or builds during a run: timings are wall-clock.

```bash
bash benchmarks/run.sh                      # all fixtures, all engines, 3 runs (1 for table-20k), --memory 4g, 900 s timeout
bash benchmarks/run.sh --fixture invoice,breaks --engine htmlpdf,fulgur --runs 1   # filtered: other results are kept
```

Options: `--fixture`, `--engine`, `--runs`, `--runs-big`, `--timeout`, `--memory`, `--skip-build`. `report.php` regenerates this page from `results/*.json`.

## Known limitations

- Eight fixtures, one machine, one architecture (arm64 in a Docker VM), 3 runs per cell: small differences (a few milliseconds) are noise.
- Process start-up dominates the one-page fixtures; those rows say little about throughput. See the Laravel packages benchmark for warm and bulk figures.
- Chrome's memory figure is the largest single process, not the process tree.
- The checks are specific to these fixtures. An engine can pass every check and still differ visually from Chrome (see the diff column and the montages).
- `table-20k` is one run per engine; Chrome produced no PDF for it in this configuration and so has no page count or diff.
- Fonts: htmlpdf uses its embedded DejaVu set unless fonts are configured, which affects output size (see `tailwind`) and text metrics.

