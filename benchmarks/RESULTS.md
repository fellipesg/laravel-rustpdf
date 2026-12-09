# Benchmark results

> Two Rust columns: **fulgur-cli** is the raw `fulgur` 0.41 CLI (plus a shell runner that registers assets), **htmlpdf** is our own binary (`rust/`, fulgur 0.41 as a library) with no asset scanning in the runner. The difference between them is the cost of our layer. dompdf and Chrome are the real competitors.

## Environment

| | |
|---|---|
| Date | 2026-12-09 21:56 UTC |
| Host | Apple M1 Pro, macOS 27.2.1 |
| Docker | Docker 29.8.2 (VM: 4 CPUs, 7.7 GB RAM), image `rustpdf-bench`, base `debian:trixie`, arm64 |
| Container memory cap | **`--memory 4g`** (OOM kills are recorded as failures) |
| Per-run timeout | 900 s |
| dompdf | dompdf v3.1.6 (PHP 8.4.28), `memory_limit=-1`, `chroot` = fixtures dir, `isRemoteEnabled=false`, A4 |
| Chrome | Chromium 156.0.8078.129 built on Debian GNU/Linux 13 (trixie), `--headless --no-sandbox --disable-gpu --no-pdf-header-footer --print-to-pdf` |
| fulgur-cli | fulgur 0.41.0 (prebuilt CLI, `fulgur render`; the runner scans the HTML and passes `-i` / `-f`) |
| htmlpdf | htmlpdf 0.1.0 / fulgur 0.41.0 (static musl binary from `scripts/rust.sh build`, `render --options {base_path: <fixtures dir>, system_fonts: true}`, paper from each fixture's `@page`) |
| Measured | dompdf: earlier full run (2026-12-09 21:56 UTC); Chrome (headless): earlier full run (2026-12-09 21:56 UTC); fulgur-cli 0.41 (raw engine): 2026-12-09 23:11 UTC; htmlpdf (our CLI on fulgur 0.41): 2026-12-09 23:11 UTC |
| Method | 3 runs per (fixture, engine), median reported; `table-20k` 1 run. Wall time and max RSS from GNU `time` around the whole process (all engines measured the same way). |

Notes: Chrome's RSS is approximate (multi-process; GNU time reports the largest single process it waited for, not the sum). `PHP peak` is `memory_get_peak_usage(true)` inside the dompdf process. Wall time includes process start-up (PHP/Chromium/fulgur/htmlpdf).

## Results

| Fixture | Engine | Status | Wall (s) | Max RSS (MB) | PHP peak (MB) | PDF (KB) | Pages | Diff vs Chrome (RMSE) |
|---|---|---|---:|---:|---:|---:|---:|---:|
| invoice | dompdf | ok | 0.12 | 50 | 22 | 29 | 1 | 0.164 |
| invoice | Chrome (headless) | ok | 0.43 | 211 | - | 53 | 1 | reference |
| invoice | fulgur-cli 0.41 (raw engine) | ok | 0.02 | 18 | - | 37 | 1 | 0.160 |
| invoice | htmlpdf (our CLI on fulgur 0.41) | ok | 0.04 | 19 | - | 37 | 1 | 0.160 |
| report-50-fixed | dompdf | ok | 1.04 | 76 | 48 | 186 | 50 | 0.239 |
| report-50-fixed | Chrome (headless) | ok | 0.93 | 228 | - | 681 | 50 | reference |
| report-50-fixed | fulgur-cli 0.41 (raw engine) | ok | 0.13 | 37 | - | 222 | 50 | 0.130 |
| report-50-fixed | htmlpdf (our CLI on fulgur 0.41) | ok | 0.15 | 39 | - | 222 | 50 | 0.130 |
| report-50-gcpm | dompdf | ok | 0.95 | 72 | 42 | 176 | 50 | 0.235 |
| report-50-gcpm | Chrome (headless) | ok | 0.68 | 228 | - | 675 | 50 | reference |
| report-50-gcpm | fulgur-cli 0.41 (raw engine) | ok | 0.65 | 69 | - | 215 | 50 | 0.123 |
| report-50-gcpm | htmlpdf (our CLI on fulgur 0.41) | ok | 0.36 | 64 | - | 215 | 50 | 0.123 |
| table-20k | dompdf | FAILED: oom | (died at 736.3) | (peak 4,078) | - | - | - | - |
| table-20k | Chrome (headless) | FAILED: error | (died at 21.7) | (peak 217) | - | - | - | - |
| table-20k | fulgur-cli 0.41 (raw engine) | ok | 5.01 | 714 | - | 2,193 | 385 | - |
| table-20k | htmlpdf (our CLI on fulgur 0.41) | ok | 5.05 | 752 | - | 2,193 | 385 | - |
| dashboard | dompdf | ok | 0.12 | 50 | 20 | 38 | 2 | 0.132 |
| dashboard | Chrome (headless) | ok | 0.43 | 211 | - | 56 | 1 | reference |
| dashboard | fulgur-cli 0.41 (raw engine) | ok | 0.02 | 19 | - | 34 | 1 | 0.110 |
| dashboard | htmlpdf (our CLI on fulgur 0.41) | ok | 0.03 | 19 | - | 34 | 1 | 0.110 |
| fonts-images | dompdf | ok | 0.08 | 49 | 18 | 38 | 1 | 0.218 |
| fonts-images | Chrome (headless) | ok | 0.42 | 212 | - | 50 | 1 | reference |
| fonts-images | fulgur-cli 0.41 (raw engine) | ok | 0.02 | 18 | - | 32 | 1 | 0.209 |
| fonts-images | htmlpdf (our CLI on fulgur 0.41) | ok | 0.04 | 19 | - | 44 | 1 | 0.171 |

- `table-20k` / Chrome (headless): FAILED: error (runner exited 0 but wrote no PDF)
- `table-20k` / dompdf: FAILED: oom

The diff score is the normalized RMSE of page 1 (72 dpi) against Chrome (0 = identical, higher = further). It measures layout distance, not quality: Chrome itself is wrong for `report-50-fixed` (see below), so that row's score is not meaningful.

## Summary (computed from the runs above)

- **invoice**: fulgur-cli 0.02 s, 18 MB RSS, 1 pages; htmlpdf 0.04 s, 19 MB RSS, 1 pages; dompdf 0.12 s (6.0x), 50 MB RSS, 1 pages; Chrome 0.43 s (21.5x), 211 MB RSS (approx.).
- **report-50-fixed**: fulgur-cli 0.13 s, 37 MB RSS, 50 pages; htmlpdf 0.15 s, 39 MB RSS, 50 pages; dompdf 1.04 s (8.0x), 76 MB RSS, 50 pages; Chrome 0.93 s (7.2x), 228 MB RSS (approx.).
- **report-50-gcpm**: fulgur-cli 0.65 s, 69 MB RSS, 50 pages; htmlpdf 0.36 s, 64 MB RSS, 50 pages; dompdf 0.95 s (1.5x), 72 MB RSS, 50 pages; Chrome 0.68 s (1.0x), 228 MB RSS (approx.).
- **table-20k**: fulgur-cli 5.01 s, 714 MB RSS, 385 pages; htmlpdf 5.05 s, 752 MB RSS, 385 pages; dompdf FAILED: oom after 736.3 s at ~4,078 MB RSS; Chrome FAILED: error.
- **dashboard**: fulgur-cli 0.02 s, 19 MB RSS, 1 pages; htmlpdf 0.03 s, 19 MB RSS, 1 pages; dompdf 0.12 s (6.0x), 50 MB RSS, 2 pages; Chrome 0.43 s (21.5x), 211 MB RSS (approx.).
- **fonts-images**: fulgur-cli 0.02 s, 18 MB RSS, 1 pages; htmlpdf 0.04 s, 19 MB RSS, 1 pages; dompdf 0.08 s (4.0x), 49 MB RSS, 1 pages; Chrome 0.42 s (21.0x), 212 MB RSS (approx.).

## Overhead of our layer (htmlpdf vs fulgur-cli)

Same engine, same fixtures. fulgur-cli is the raw CLI driven by a shell/grep runner; htmlpdf adds options parsing, an HTML parse to find assets (skipped when the document has no `<img>`, `url(` or `<link`), chroot checks, stdout capture and an atomic file write.

| Fixture | fulgur-cli wall (s) | htmlpdf wall (s) | Delta | fulgur-cli RSS (MB) | htmlpdf RSS (MB) | Pages (cli / htmlpdf) | PDF KB (cli / htmlpdf) |
|---|---:|---:|---:|---:|---:|---:|---:|
| invoice | 0.02 | 0.04 | +0.02 s (+100%) | 18 | 19 | 1 / 1 | 37 / 37 |
| report-50-fixed | 0.13 | 0.15 | +0.02 s (+15%) | 37 | 39 | 50 / 50 | 222 / 222 |
| report-50-gcpm | 0.65 | 0.36 | -0.29 s (-45%) | 69 | 64 | 50 / 50 | 215 / 215 |
| table-20k | 5.01 | 5.05 | +0.04 s (+1%) | 714 | 752 | 385 / 385 | 2,193 / 2,193 |
| dashboard | 0.02 | 0.03 | +0.01 s (+50%) | 19 | 19 | 1 / 1 | 34 / 34 |
| fonts-images | 0.02 | 0.04 | +0.02 s (+100%) | 18 | 19 | 1 / 1 | 32 / 44 |

Wall times of a few tens of milliseconds are dominated by process start-up and noise (3 runs, median); the large fixtures show the real overhead. fonts-images is larger in htmlpdf because it draws the JPEG that fulgur-cli drops (see the visual findings). htmlpdf is faster on report-50-gcpm; not investigated (likely reason: fulgur-cli resolves system fonts through fontconfig, htmlpdf registers the font files itself). The extra ~10-30 ms on tiny documents is the font directory scan plus the asset parse.

## Visual comparison (page 1, 72 dpi: Chrome | dompdf | fulgur-cli | htmlpdf)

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
  documented, not patched). What differs is what our layer adds: on **fonts-images the JPEG now renders** (the zero-height workaround; the page-1 diff vs Chrome drops
  from RMSE 0.209 to 0.171), assets are found by the binary instead of the runner, and the engine's `ERROR: ...` lines are reported as JSON diagnostics instead of text.

## Reproduce

```bash
bash benchmarks/run.sh            # everything
bash benchmarks/run.sh --fixture invoice --engine htmlpdf,fulgur --runs 1   # filtered: other engines' results are kept
```

See `benchmarks/NOTES.md` for methodology, fulgur behaviour notes and known limitations.
