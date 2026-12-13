# Benchmark results

> Start with the **Viability scorecard** below: it answers the owner's three questions (speed, styles and complex rendering, page breaks) against wkhtmltopdf and dompdf. The rules are in `docs/viability.md`.
>
> Two Rust columns: **fulgur-cli** is the raw `fulgur` 0.41 CLI (plus a shell runner that registers assets), **htmlpdf** is our own binary (`rust/`, fulgur 0.41 as a library) with no asset scanning in the runner. The difference between them is the cost of our layer. dompdf and Chrome are the real competitors.

## Environment

| | |
|---|---|
| Date | 2026-12-10 13:22 UTC |
| Host | Apple M1 Pro, macOS 27.2.1 |
| Docker | Docker 29.8.2 (VM: 4 CPUs, 7.7 GB RAM), image `rustpdf-bench`, base `debian:trixie`, arm64 |
| Container memory cap | **`--memory 4g`** (OOM kills are recorded as failures) |
| Per-run timeout | 900 s |
| dompdf | dompdf v3.1.6 (PHP 8.4.28), `memory_limit=-1`, `chroot` = fixtures dir, `isRemoteEnabled=false`, A4 |
| Chrome | Chromium 156.0.8078.129 built on Debian GNU/Linux 13 (trixie), `--headless --no-sandbox --disable-gpu --no-pdf-header-footer --print-to-pdf` |
| wkhtmltopdf | wkhtmltopdf 0.12.6.1 (with patched qt) (official patched-Qt 0.12.6.1-3 build from github.com/wkhtmltopdf/packaging; `--quiet --enable-local-file-access -s A4`, everything else default: smart shrinking on, 10 mm margins, no `--print-media-type`) |
| fulgur-cli | fulgur 0.41.0 (prebuilt CLI, `fulgur render`; the runner scans the HTML and passes `-i` / `-f`) |
| htmlpdf | htmlpdf 0.1.2 / fulgur 0.41.0 (static musl binary from `scripts/rust.sh build`, `render --options {base_path: <fixtures dir>}`: no fonts configured, the embedded DejaVu set is used; paper from each fixture's `@page`) |
| Measured | dompdf: 2026-12-10 13:21 UTC; Chrome (headless): 2026-12-10 13:21 UTC; wkhtmltopdf: 2026-12-10 13:21 UTC; fulgur-cli 0.41 (raw engine): 2026-12-10 13:21 UTC; htmlpdf (our CLI on fulgur 0.41): 2026-12-13 01:03 UTC |
| Method | 1-3 run(s) per (fixture, engine), median reported; `table-20k` 1 run. Wall time and max RSS from GNU `time` around the whole process (all engines measured the same way). |

Notes: Chrome's RSS is approximate (multi-process; GNU time reports the largest single process it waited for, not the sum). `PHP peak` is `memory_get_peak_usage(true)` inside the dompdf process. Wall time includes process start-up (PHP/Chromium/fulgur/htmlpdf).

## Viability scorecard

The bar (owner): htmlpdf must beat **both** wkhtmltopdf and dompdf on speed, on styles/complex rendering, and on page breaks. Rules: `docs/viability.md`. Verdicts are computed from the data below.

| Criterion | vs wkhtmltopdf | vs dompdf |
|---|---|---|
| Speed | **BEATS**: htmlpdf is faster on 7 of 8 fixtures, geometric mean wall ratio 0.22x (htmlpdf / wkhtmltopdf; below 1 is better) | **BEATS**: htmlpdf is faster on 7 of 7 fixtures, geometric mean wall ratio 0.15x (htmlpdf / dompdf; below 1 is better) |
| Styles and complex rendering | **BEATS**: style checks 23/25 vs 17/25; mean page-1 RMSE vs Chrome 0.168 vs 0.217 (wkhtmltopdf) | **BEATS**: style checks 23/25 vs 15/25; mean page-1 RMSE vs Chrome 0.168 vs 0.205 (dompdf) |
| Page breaks | **BEATS**: break checks 27/29 vs 11/29 (wkhtmltopdf) | **BEATS**: break checks 27/29 vs 12/29 (dompdf) |

**Current verdict: htmlpdf beats both wkhtmltopdf and dompdf on all three criteria.**

Per fixture and engine (checks: `benchmarks/checks/<fixture>.json`; diff = page-1 RMSE against Chrome, 0 is identical; time and RSS are medians of the runs; status is the suite status):

| Fixture | Engine | Checks passed | Diff vs Chrome | Wall (s) | Max RSS (MB) | Status |
|---|---|---:|---:|---:|---:|---|
| invoice | dompdf | 9/9 | 0.164 | 0.23 | 52 | ok |
| invoice | Chrome (headless) | 9/9 | reference | 1.56 | 216 | ok |
| invoice | wkhtmltopdf | 9/9 | 0.192 | 0.29 | 41 | ok |
| invoice | fulgur-cli 0.41 (raw engine) | 7/9 | 0.160 | 0.05 | 18 | ok |
| invoice | htmlpdf (our CLI on fulgur 0.41) | 8/9 | 0.158 | 0.03 | 21 | ok |
| report-50-fixed | dompdf | 1/2 | 0.239 | 1.67 | 80 | ok |
| report-50-fixed | Chrome (headless) | 1/2 | reference | 2.05 | 233 | ok |
| report-50-fixed | wkhtmltopdf | 0/2 | 0.231 | 0.64 | 48 | ok |
| report-50-fixed | fulgur-cli 0.41 (raw engine) | 1/2 | 0.130 | 0.25 | 37 | ok |
| report-50-fixed | htmlpdf (our CLI on fulgur 0.41) | 2/2 | 0.119 | 0.35 | 54 | ok |
| report-50-gcpm | dompdf | 1/5 | 0.235 | 1.72 | 72 | ok |
| report-50-gcpm | Chrome (headless) | 5/5 | reference | 3.03 | 228 | ok |
| report-50-gcpm | wkhtmltopdf | 0/5 | 0.229 | 0.81 | 50 | ok |
| report-50-gcpm | fulgur-cli 0.41 (raw engine) | 5/5 | 0.123 | 1.55 | 68 | ok |
| report-50-gcpm | htmlpdf (our CLI on fulgur 0.41) | 5/5 | 0.111 | 0.39 | 66 | ok |
| table-20k | dompdf | 0/4 | - | - | - | FAILED: timeout |
| table-20k | Chrome (headless) | 0/4 | - | - | - | FAILED: error |
| table-20k | wkhtmltopdf | 4/4 | - | 10.56 | 175 | ok |
| table-20k | fulgur-cli 0.41 (raw engine) | 4/4 | - | 13.61 | 713 | ok |
| table-20k | htmlpdf (our CLI on fulgur 0.41) | 4/4 | - | 16.77 | 1,014 | ok |
| dashboard | dompdf | 3/7 | 0.132 | 0.64 | 49 | ok |
| dashboard | Chrome (headless) | 7/7 | reference | 5.19 | 217 | ok |
| dashboard | wkhtmltopdf | 4/7 | 0.147 | 0.68 | 41 | ok |
| dashboard | fulgur-cli 0.41 (raw engine) | 7/7 | 0.110 | 0.16 | 19 | ok |
| dashboard | htmlpdf (our CLI on fulgur 0.41) | 7/7 | 0.109 | 0.05 | 21 | ok |
| fonts-images | dompdf | 5/5 | 0.218 | 0.41 | 49 | ok |
| fonts-images | Chrome (headless) | 5/5 | reference | 1.23 | 217 | ok |
| fonts-images | wkhtmltopdf | 5/5 | 0.225 | 0.29 | 43 | ok |
| fonts-images | fulgur-cli 0.41 (raw engine) | 4/5 | 0.209 | 0.05 | 18 | ok |
| fonts-images | htmlpdf (our CLI on fulgur 0.41) | 5/5 | 0.165 | 0.04 | 24 | ok |
| tailwind | dompdf | 7/13 | 0.305 | 0.11 | 39 | ok |
| tailwind | Chrome (headless) | 13/13 | reference | 2.57 | 221 | ok |
| tailwind | wkhtmltopdf | 8/13 | 0.306 | 0.49 | 41 | ok |
| tailwind | fulgur-cli 0.41 (raw engine) | 11/13 | 0.240 | 0.06 | 19 | ok |
| tailwind | htmlpdf (our CLI on fulgur 0.41) | 12/13 | 0.240 | 0.04 | 24 | ok |
| breaks | dompdf | 10/19 | 0.080 | 0.48 | 58 | ok |
| breaks | Chrome (headless) | 19/19 | reference | 1.36 | 218 | ok |
| breaks | wkhtmltopdf | 8/19 | 0.067 | 0.29 | 41 | ok |
| breaks | fulgur-cli 0.41 (raw engine) | 17/19 | 0.010 | 0.06 | 19 | ok |
| breaks | htmlpdf (our CLI on fulgur 0.41) | 17/19 | 0.010 | 0.04 | 22 | ok |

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

**fulgur-cli 0.41 (raw engine)** (8 failed)

- `breaks` / break-after: avoid: heading is not orphaned at the page bottom (`breaks`): [[HEAD-AVOID]] p6, [[HEAD-AVOID-BODY]] p7
- `breaks` / ...and the paragraph did break (9 lines then 3) (`breaks`): [[WID-L01]] p17, [[WID-L12]] p17
- `fonts-images` / PNG and JPEG both embedded (`styles`): 1 image(s) (want >= 2)
- `invoice` / key texts present (`content`): missing: Oficina Aurora Serviços Técnicos Ltda.
- `invoice` / float left notes and float right totals side by side (`styles`): never on one line
- `report-50-fixed` / dompdf idiom: Página 2 de 50 on page 2 (Chrome cannot render this idiom) (`breaks`): not on page 2
- `tailwind` / text with fi ligatures is extractable (Oficina Aurora Serviços Técnicos Ltda.) (`content`): not found
- `tailwind` / text-uppercase applied (VEÍCULOS ATIVOS) (`styles`): not found

**htmlpdf (our CLI on fulgur 0.41)** (4 failed)

- `breaks` / break-after: avoid: heading is not orphaned at the page bottom (`breaks`): [[HEAD-AVOID]] p6, [[HEAD-AVOID-BODY]] p7
- `breaks` / ...and the paragraph did break (9 lines then 3) (`breaks`): [[WID-L01]] p17, [[WID-L12]] p17
- `invoice` / float left notes and float right totals side by side (`styles`): never on one line
- `tailwind` / text-uppercase applied (VEÍCULOS ATIVOS) (`styles`): not found

## Results

| Fixture | Engine | Status | Wall (s) | Max RSS (MB) | PHP peak (MB) | PDF (KB) | Pages | Diff vs Chrome (RMSE) |
|---|---|---|---:|---:|---:|---:|---:|---:|
| invoice | dompdf | ok | 0.23 | 52 | 22 | 29 | 1 | 0.164 |
| invoice | Chrome (headless) | ok | 1.56 | 216 | - | 53 | 1 | reference |
| invoice | wkhtmltopdf | ok | 0.29 | 41 | - | 28 | 1 | 0.192 |
| invoice | fulgur-cli 0.41 (raw engine) | ok | 0.05 | 18 | - | 37 | 1 | 0.160 |
| invoice | htmlpdf (our CLI on fulgur 0.41) | ok | 0.03 | 21 | - | 37 | 1 | 0.158 |
| report-50-fixed | dompdf | ok | 1.67 | 80 | 48 | 186 | 50 | 0.239 |
| report-50-fixed | Chrome (headless) | ok | 2.05 | 233 | - | 681 | 50 | reference |
| report-50-fixed | wkhtmltopdf | ok | 0.64 | 48 | - | 268 | 25 | 0.231 |
| report-50-fixed | fulgur-cli 0.41 (raw engine) | ok | 0.25 | 37 | - | 222 | 50 | 0.130 |
| report-50-fixed | htmlpdf (our CLI on fulgur 0.41) | ok | 0.35 | 54 | - | 223 | 50 | 0.119 |
| report-50-gcpm | dompdf | ok | 1.72 | 72 | 42 | 176 | 50 | 0.235 |
| report-50-gcpm | Chrome (headless) | ok | 3.03 | 228 | - | 675 | 50 | reference |
| report-50-gcpm | wkhtmltopdf | ok | 0.81 | 50 | - | 268 | 25 | 0.229 |
| report-50-gcpm | fulgur-cli 0.41 (raw engine) | ok | 1.55 | 68 | - | 215 | 50 | 0.123 |
| report-50-gcpm | htmlpdf (our CLI on fulgur 0.41) | ok | 0.39 | 66 | - | 216 | 50 | 0.111 |
| table-20k | dompdf | FAILED: timeout | (died at 600.6) | (peak 2,296) | - | - | - | - |
| table-20k | Chrome (headless) | FAILED: error | (died at 138.0) | (peak 159) | - | - | - | - |
| table-20k | wkhtmltopdf | ok | 10.56 | 175 | - | 1,821 | 313 | - |
| table-20k | fulgur-cli 0.41 (raw engine) | ok | 13.61 | 713 | - | 2,193 | 385 | - |
| table-20k | htmlpdf (our CLI on fulgur 0.41) | ok | 16.77 | 1,014 | - | 2,181 | 385 | - |
| dashboard | dompdf | ok | 0.64 | 49 | 20 | 38 | 2 | 0.132 |
| dashboard | Chrome (headless) | ok | 5.19 | 217 | - | 56 | 1 | reference |
| dashboard | wkhtmltopdf | ok | 0.68 | 41 | - | 33 | 1 | 0.147 |
| dashboard | fulgur-cli 0.41 (raw engine) | ok | 0.16 | 19 | - | 34 | 1 | 0.110 |
| dashboard | htmlpdf (our CLI on fulgur 0.41) | ok | 0.05 | 21 | - | 43 | 1 | 0.109 |
| fonts-images | dompdf | ok | 0.41 | 49 | 20 | 38 | 1 | 0.218 |
| fonts-images | Chrome (headless) | ok | 1.23 | 217 | - | 50 | 1 | reference |
| fonts-images | wkhtmltopdf | ok | 0.29 | 43 | - | 35 | 1 | 0.225 |
| fonts-images | fulgur-cli 0.41 (raw engine) | ok | 0.05 | 18 | - | 32 | 1 | 0.209 |
| fonts-images | htmlpdf (our CLI on fulgur 0.41) | ok | 0.04 | 24 | - | 44 | 1 | 0.165 |
| tailwind | dompdf | ok | 0.11 | 39 | 8 | 5 | 2 | 0.305 |
| tailwind | Chrome (headless) | ok | 2.57 | 221 | - | 225 | 1 | reference |
| tailwind | wkhtmltopdf | ok | 0.49 | 41 | - | 25 | 1 | 0.306 |
| tailwind | fulgur-cli 0.41 (raw engine) | ok | 0.06 | 19 | - | 45 | 1 | 0.240 |
| tailwind | htmlpdf (our CLI on fulgur 0.41) | ok | 0.04 | 24 | - | 45 | 1 | 0.240 |
| breaks | dompdf | ok | 0.48 | 58 | 32 | 34 | 15 | 0.080 |
| breaks | Chrome (headless) | ok | 1.36 | 218 | - | 136 | 17 | reference |
| breaks | wkhtmltopdf | ok | 0.29 | 41 | - | 38 | 10 | 0.067 |
| breaks | fulgur-cli 0.41 (raw engine) | ok | 0.06 | 19 | - | 211 | 17 | 0.010 |
| breaks | htmlpdf (our CLI on fulgur 0.41) | ok | 0.04 | 22 | - | 211 | 17 | 0.010 |

- `table-20k` / Chrome (headless): FAILED: error (runner exited 0 but wrote no PDF)
- `table-20k` / dompdf: FAILED: timeout

The diff score is the normalized RMSE of page 1 (72 dpi) against Chrome (0 = identical, higher = further). It measures layout distance, not quality: Chrome itself is wrong for `report-50-fixed` (see below), so that row's score is not meaningful.

## Summary (computed from the runs above)

- **invoice**: fulgur-cli 0.05 s, 18 MB RSS, 1 pages; htmlpdf 0.03 s, 21 MB RSS, 1 pages; dompdf 0.23 s (4.6x), 52 MB RSS, 1 pages; Chrome 1.56 s (31.2x), 216 MB RSS (approx.).
- **report-50-fixed**: fulgur-cli 0.25 s, 37 MB RSS, 50 pages; htmlpdf 0.35 s, 54 MB RSS, 50 pages; dompdf 1.67 s (6.7x), 80 MB RSS, 50 pages; Chrome 2.05 s (8.2x), 233 MB RSS (approx.).
- **report-50-gcpm**: fulgur-cli 1.55 s, 68 MB RSS, 50 pages; htmlpdf 0.39 s, 66 MB RSS, 50 pages; dompdf 1.72 s (1.1x), 72 MB RSS, 50 pages; Chrome 3.03 s (2.0x), 228 MB RSS (approx.).
- **table-20k**: fulgur-cli 13.61 s, 713 MB RSS, 385 pages; htmlpdf 16.77 s, 1,014 MB RSS, 385 pages; dompdf FAILED: timeout after 600.6 s at ~2,296 MB RSS; Chrome FAILED: error.
- **dashboard**: fulgur-cli 0.16 s, 19 MB RSS, 1 pages; htmlpdf 0.05 s, 21 MB RSS, 1 pages; dompdf 0.64 s (4.0x), 49 MB RSS, 2 pages; Chrome 5.19 s (32.4x), 217 MB RSS (approx.).
- **fonts-images**: fulgur-cli 0.05 s, 18 MB RSS, 1 pages; htmlpdf 0.04 s, 24 MB RSS, 1 pages; dompdf 0.41 s (8.2x), 49 MB RSS, 1 pages; Chrome 1.23 s (24.6x), 217 MB RSS (approx.).
- **tailwind**: fulgur-cli 0.06 s, 19 MB RSS, 1 pages; htmlpdf 0.04 s, 24 MB RSS, 1 pages; dompdf 0.11 s (1.8x), 39 MB RSS, 2 pages; Chrome 2.57 s (42.8x), 221 MB RSS (approx.).
- **breaks**: fulgur-cli 0.06 s, 19 MB RSS, 17 pages; htmlpdf 0.04 s, 22 MB RSS, 17 pages; dompdf 0.48 s (8.0x), 58 MB RSS, 15 pages; Chrome 1.36 s (22.7x), 218 MB RSS (approx.).

## Overhead of our layer (htmlpdf vs fulgur-cli)

Same engine, same fixtures. fulgur-cli is the raw CLI driven by a shell/grep runner; htmlpdf adds options parsing, an HTML parse to find assets (skipped when the document has no `<img>`, `url(` or `<link`), chroot checks, stdout capture and an atomic file write.

| Fixture | fulgur-cli wall (s) | htmlpdf wall (s) | Delta | fulgur-cli RSS (MB) | htmlpdf RSS (MB) | Pages (cli / htmlpdf) | PDF KB (cli / htmlpdf) |
|---|---:|---:|---:|---:|---:|---:|---:|
| invoice | 0.05 | 0.03 | -0.02 s (-40%) | 18 | 21 | 1 / 1 | 37 / 37 |
| report-50-fixed | 0.25 | 0.35 | +0.10 s (+40%) | 37 | 54 | 50 / 50 | 222 / 223 |
| report-50-gcpm | 1.55 | 0.39 | -1.16 s (-75%) | 68 | 66 | 50 / 50 | 215 / 216 |
| table-20k | 13.61 | 16.77 | +3.16 s (+23%) | 713 | 1,014 | 385 / 385 | 2,193 / 2,181 |
| dashboard | 0.16 | 0.05 | -0.11 s (-69%) | 19 | 21 | 1 / 1 | 34 / 43 |
| fonts-images | 0.05 | 0.04 | -0.01 s (-20%) | 18 | 24 | 1 / 1 | 32 / 44 |
| tailwind | 0.06 | 0.04 | -0.02 s (-33%) | 19 | 24 | 1 / 1 | 45 / 45 |
| breaks | 0.06 | 0.04 | -0.02 s (-33%) | 19 | 22 | 17 / 17 | 211 / 211 |

Wall times of a few tens of milliseconds are dominated by process start-up and noise (3 runs, median); the large fixtures show the real overhead. fonts-images is larger in htmlpdf because it draws the JPEG that fulgur-cli drops (see the visual findings). htmlpdf is faster on report-50-gcpm; not investigated (likely reason: fulgur-cli resolves system fonts through fontconfig, htmlpdf registers the font files itself). The extra ~10-30 ms on tiny documents is the font directory scan plus the asset parse.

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

htmlpdf stderr: 101 JSON diagnostic line(s) (`engine` x8); the PDF is the only thing on stdout.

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

## Visual findings (hand-written from the montages above, page 1 unless noted)

These are observations from this run's PNGs and `pdftotext`, not scores. Chrome is the reference except where noted.

- **invoice**: dompdf and fulgur-cli both keep the overall layout. dompdf: `float: right` badge overlaps the box below it, rows are taller
  than Chrome (looser line-height). fulgur-cli: `border-collapse: collapse` is ignored (cell borders drawn doubled, thicker than Chrome),
  the `PENDENTE` badge (`float: right`) is stretched to the full cell width, and the totals table (`float: right; width: 45%`) is
  placed on the left under the notes box with black row borders instead of the specified light grey.
- **report-50-fixed** (dompdf idiom): **Chrome is not a valid reference here.** It does not render negative-offset `position: fixed`
  blocks in the margin: the header and footer land mid-page and `counter(page)` is not generated. dompdf places header and footer correctly
  but prints **`Página 1 de 0`** (`counter(pages)` is 0; `counter(page)` works, the last page reads `Página 50 de 0`). fulgur-cli repeats the
  fixed header on every page (checked on page 2), ignores the `float: right` inside it (the two header texts stack on the left), and prints only
  **`Página`** in the footer: neither `counter(page)` nor `counter(pages)` is generated from `:before` content on a regular element. All three give 50 pages.
  *Update 2026-12-12:* htmlpdf (patched fulgur-blitz, `rust/patches/README.md`) now prints **`Página N de 50`** on every page (checked pages 1, 2 and 50), reference dompdf
  `Página N de 0`. On page 2 the footer words sit at x 494.0-544.3 pt, baseline-box y 792.0-798.7 pt in htmlpdf against x 498.0-544.6, y 794.6-802.5 in dompdf (right edge
  within 0.4 pt; dompdf's footer font is about 1.2 pt taller). Pixel diffs against dompdf are not meaningful for this fixture (different text layout); page-2 footer strip RMSE
  vs dompdf is 0.026 (before the fix 0.022, because there was less ink to differ). The `float: right` is still ignored: the header reads `Ofcina Aurora Serviços Técnicos` then
  `Relatório operacional 2026` stacked at x = 51 pt, where dompdf has the left text at x 51 and the right text ending at x 544. Cause: blitz-dom 0.2.4 builds on Taffy 0.9.2, which
  has no float layout (Taffy 0.15 does), and `stylo_taffy` 0.2.0 does not map `float` / `clear`; only `damage.rs` mentions `float`. It is the same cause as the invoice floats,
  not specific to fixed blocks (checked: a `float: right` span and div in the body are also ignored).
- **report-50-gcpm** (`@page` margin boxes): Chrome renders `Relatório operacional 2026` top-center and `Página N de 50` bottom-right on every page.
  dompdf renders **no** margin boxes (no header, no page numbers; page 2 has none either). fulgur-cli renders both with the correct text and
  `Página 2 de 50` on page 2, but at the wrong place: top-center appears at the top-left corner and bottom-right at the bottom-left
  (the known `:right`-page margin-box bug). It prints `ERROR: Unexpected token` on stderr (7 lines) for this stylesheet. The body text layout is
  close to Chrome in fulgur-cli and looser in dompdf (taller lines, so dompdf breaks pages earlier and its table is split differently).
- **table-20k**: only fulgur-cli finished: 385 pages in 8.2 s, `thead` repeated on every page (checked on page 2), last row present.
  dompdf did not finish within the 900 s timeout and was holding ~3.6 GB RSS under the 4 GB cap. Chromium exited 0 after ~14 s **without writing a PDF**
  (no stderr output); in a side test (not part of the suite) it did write PDFs for the first 5,000, 10,000 and 15,000 rows (91, 182, 273 pages),
  so on this setup the silent failure begins somewhere between 15,000 and 20,000 rows. fulgur-cli renders the row separators black instead of the
  specified light grey and gives the first column more width than Chrome would for the other fixtures' tables.
- **dashboard**: **dompdf has no flexbox and no CSS grid**: KPI tiles and cards stack in one column, it needs 2 pages instead of 1, flex rows
  collapse (`Norte18`), and the inline SVG chart is reduced to its labels as plain text (`JunJulAgo...`) with no drawing. fulgur-cli is close to Chrome: flex,
  grid, CSS bars and the SVG chart all render; differences: `text-transform: uppercase` on the KPI labels is not applied and the KPI tiles'
  coloured `border-left` is drawn black.
- **fonts-images**: the `@font-face` font (Pacifico) applies in Chrome (headline and the accented lines are clearly the script face, not DejaVu),
  in dompdf and in fulgur-cli (once the runner passes `-f`; without it fulgur silently falls back to DejaVu Serif). Accents render correctly in all three,
  including `Relatório de Manutenção – São Paulo`. The PNG renders in all three. **The JPEG does not render in fulgur-cli**: with only a CSS width the
  image has zero height (see NOTES.md).
- **htmlpdf** (fourth tile): same engine, so the same CSS gaps as fulgur-cli (`border-collapse`, border colours, margin-box corners, floats are all unchanged: they are
  documented, not patched). *Update 2026-12-11: the border colours are fixed in htmlpdf by a patched fulgur-blitz (`rust/patches/`, upstream fulgur-rs/fulgur#906); the fulgur-cli tiles above still show the bug because that is the raw upstream engine.* What differs is what our layer adds: on **fonts-images the JPEG now renders** (the zero-height workaround; the page-1 diff vs Chrome drops
  from RMSE 0.209 to 0.171), assets are found by the binary instead of the runner, and the engine's `ERROR: ...` lines are reported as JSON diagnostics instead of text.
- **tailwind** (Tailwind v4 compiled CSS, linked): Chrome renders the dark header with logo and pill, three KPI cards, a two-column client/technician block, the divided service list, the dark total bar, a gradient progress bar and the amber note. **dompdf** applies almost none of it: no flex, no grid, no gap, no rounded cards, no ring or shadow, everything stacks in one serif column (`--font-sans` is a CSS variable it does not resolve, so the font is Times), the logo is huge, and the page overflows to 2. **wkhtmltopdf** also ignores flex and grid (everything stacks, the list becomes a plain bullet list, the totals run into the text), shows the logo unstyled and huge. **htmlpdf** is close to Chrome: header, KPI grid, two columns, rows with right-aligned prices, ring and shadow, total bar and the dashed note all render; differences: the title wraps ("São / Paulo", DejaVu bold is wider than Chrome's metrics), `text-transform: uppercase` is not applied on the KPI labels, the gradient fill of the progress bar is missing (only the track shows), and the page background (`bg-slate-50`) only covers part of the page.
- **breaks**: Chrome gives 17 pages and passes all 19 checks by construction. **dompdf** (15 pages) honours `page-break-before/after: always` and the empty-div idiom but **ignores `break-before: page` and `break-after: page`** (the first three blocks share page 1), does not repeat `thead` on the long table, lets tall rows split, and ignores `orphans`. **wkhtmltopdf** (10 pages): smart shrinking scales the content so nothing lines up; it ignores `break-before: page` too, does repeat `thead` and keeps the card and rows whole, but because of the scaling none of it lands on the expected pages (the card is not moved, it simply fits beside the spacer), and the widows paragraph is not split. **htmlpdf** matches Chrome's 17 pages and every forced break, the unsplittable card, the repeating `thead`, the unsplit `tr`s and the orphans move; it fails two: **`break-after: avoid` is not honoured** (the heading stays orphaned at the bottom of page 6, its text starts on page 7) and **`widows` is not honoured** (11 lines on one page, 1 on the next).

## 2026-12-11: `border-collapse: collapse` in htmlpdf

The invoice and report tables above were rendered before this change; the fulgur-cli tiles keep the doubled borders because that is the raw upstream engine. htmlpdf now collapses them (vendored fulgur-blitz, `rust/patches/README.md`). Checked against Chrome on `rust/tests/fixtures/table-collapse.html` (invoice table with `thead`, 1px cell borders, 3px outer border, a red cell border and a `tfoot`) and `table-collapse-pages.html` (the same table over two pages), rasterised with `pdftoppm` at 144 dpi: the table is 162.0 CSS px tall against Chrome's 161.3 and 168.7 before; the row lines are within 1 device px of Chrome's (9 px off by the last row before); the mean row pitch over 35 rows is 26.25 CSS px against 26.06. The border colours follow CSS 2.1 conflict resolution (the red cell wins on its right and bottom, the grey on its top and left, as in Chrome). At the page break the first page closes with the table's outer border and the second starts with the repeated `thead` and the outer border, with no doubled lines. Still different from Chrome: column widths (Blitz distributes them differently), Chrome repeats `tfoot` on each page (33 rows on page 1 against htmlpdf's 34), and at a few rows a 1px step in the line from Blitz's pixel rounding.

## 2026-12-12: `border-spacing` in htmlpdf

Blitz never read `border-spacing`, so `border-collapse: separate` tables (the default) had no gap between cells. htmlpdf now maps it to the table grid gap and the table padding (vendored `blitz-dom`, `rust/patches/README.md`); the fulgur-cli tiles still show the old behaviour. Against Chrome (`getBoundingClientRect`) a 3 x 2 table with `border-spacing: 10px 6px` has cells at x = 30 / 82 / 134 and y = 26 / 52 in Chrome and in htmlpdf, and the default 2px sits at x = 22 / 66 in both; `fonts-images` (the only fixture with a default table) puts the caption of the second image at 232.5pt in Chrome and now in htmlpdf (229.5pt before). `border-collapse: collapse` still ignores the spacing. Not covered: percentage / calc padding on the table.


*Update 2026-12-12 (ligatures):* the "Ofcina" above is the `fi` ligature losing its `i` in text extraction. htmlpdf now keeps it (patched fulgur-blitz, `rust/patches/README.md`: the ligature glyph gets the text range of all its characters), so `pdftotext` reads "Oficina Aurora". The raw fulgur-cli tiles still show it.

## 2026-12-12: `rowspan` in htmlpdf

Blitz placed every cell in one row, so the next row's cells slid under a `rowspan` cell. The vendored `blitz-dom` now implements the HTML occupied-slot matrix (`rust/patches/README.md`); the fulgur-cli tiles still show the old behaviour. A 3 x 3 table whose first cell has `rowspan="2"` (cells 42 x 20, 1px borders, `getBoundingClientRect` in Chrome): separate with `border-spacing: 10px 6px`, Chrome puts the spanning cell at (30, 26) 42 x 46 and the second row's cells at x = 82 / 134, y = 52, and htmlpdf draws the same lines (x = 30.5 / 71.5 / 82.5 / 123.5 / 134.5 / 175.5, y = 26.5 ... 97.5, the spanning cell's side a single 46px line); collapsed, Chrome has the cell at (20.5, 20.5) 42 x 40 and htmlpdf draws lines at x = 20.5 / 62.5 / 104.5 / 146.5, y = 20.5 / 40.5 / 60.5 / 80.5, again with the spanning side one 40px line. `rowspan="0"` and a `rowspan` larger than its `thead` / `tbody` match Chrome's 44px / 20px cells. A `rowspan` cell cut by a page break (page 130px, repeated `thead`): Chrome 2 pages, htmlpdf 3 (the repeated header takes room, as for any table); the cell text is printed once on page 1, every other cell is in its column, nothing is lost; the continuation of the spanning cell is not drawn on pages 2 and 3 (Chrome splits the cell and keeps drawing it).

## 2026-12-12: repeated `tfoot` in htmlpdf

fulgur repeated `thead` but printed `tfoot` once at the end of the table; Chrome repeats it under the last row of every page. htmlpdf now does too (vendored fulgur-blitz, `rust/patches/README.md`); the fulgur-cli tiles keep the old behaviour. `rust/tests/fixtures/table-collapse-pages.html` (55 rows, `thead` + `tfoot`, A4, `border-collapse: collapse` and a `separate` copy), measured with `pdftotext -bbox`: rows per page are the same as Chrome's (R001-R033 / R034-R055 collapsed, R001-R030 / R031-R055 separate; before the change htmlpdf had one row too many on page 1, R001-R034 / R001-R031, because the footer was not reserved), and the "Total" row sits 19.5pt under the last row on both pages (collapsed) and 21.75pt (separate), the same as Chrome. Absolute y differs from Chrome by the existing 0.2pt-per-row Blitz rounding (collapsed page 1 footer at 762.2pt, Chrome 755.8pt; page 2 516.2 vs 512.1). A 130px page with a one-row `thead` and `tfoot` and 8 rows: Chrome 3 pages, rows 1-3 / 4-6 / 7-8, footer under each (y = 71 / 71 / 56 in Chrome, 69 / 69 / 54 in htmlpdf, the same 2px offset as the header); same in htmlpdf. Chrome repeats a footer only up to a quarter of the page height; sweeping page heights 110-400px with 1-4 footer rows, htmlpdf makes the same decision as Chrome in all 28 cases (a two-row footer on the 110px page is printed once; Chrome and htmlpdf agree on 4 pages with `rowspan` in the footer too). A `tfoot` written before the `tbody` is still laid out in place (the engine does not reorder); Chrome puts it at the end.

## Reproduce

```bash
bash benchmarks/run.sh            # everything
bash benchmarks/run.sh --fixture invoice --engine htmlpdf,fulgur --runs 1   # filtered: other engines' results are kept
```

See `benchmarks/NOTES.md` for methodology, fulgur behaviour notes and known limitations.
