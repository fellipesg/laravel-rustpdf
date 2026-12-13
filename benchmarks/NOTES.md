# Benchmark notes

Methodology, observed engine behaviour and known limitations. The numbers are in `RESULTS.md` (generated).

## How it works

`bash benchmarks/run.sh` builds `benchmarks/Dockerfile` (`debian:trixie`, arm64 or x86_64), then runs everything inside one
container started with `--memory 4g` (and the same value as `--memory-swap`, so there is no swap to hide behind):

0. (host) `run.sh` builds the image (it also installs wkhtmltopdf 0.12.6.1-3 and the Tailwind v4 standalone CLI, see Engines) and checks that `bin/htmlpdf-linux-<arch>` exists (build it with `scripts/rust.sh build`) and mounts `bin/` read-only at `/opt/htmlpdf`.
1. `fixtures/generate.php` writes the three large fixtures (`report-50-fixed`, `report-50-gcpm`, `table-20k`); they are gitignored.
2. `runners/suite.php` runs every (fixture, engine) pair `--runs` times (default 3; `table-20k` defaults to 1 via `--runs-big`).
   Every runner is wrapped identically: `/usr/bin/time` around `timeout -k 10 900 <runner>`. So wall time and max RSS come from GNU time
   for all engines, and a timeout or an OOM kill still yields a JSON row with `status` = `timeout` / `oom` instead of a missing row.
   Status rules: exit 124 = `timeout`; SIGKILL / exit 137 = `oom` (the container cap); exit 0 and a PDF on disk = `ok`; anything else = `error`.
3. `compare/compare.php` rasterizes page 1 at 72 dpi (`pdftoppm`), scores each engine against Chrome with ImageMagick
   (`compare -metric RMSE`, normalized 0..1, and the share of pixels differing under a 10% fuzz) and builds the montage (Chrome | dompdf | wkhtmltopdf | htmlpdf; fulgur-cli is scored and in the tables but not drawn, five tiles are too wide and htmlpdf is the same engine).
4. `checks/run.php` evaluates `checks/<fixture>.json` on every engine's PDF with poppler (`pdftotext -layout` per page, `pdfinfo`, `pdffonts`, `pdfimages -list`) and writes `results/checks.json`; it prints `BROKEN CHECK` if Chrome (the reference) fails a check that is not `chrome_exempt`. Rules and check types: `docs/viability.md`.
5. `report.php` turns `results/*.json` into `RESULTS.md`. Its first section is the **Viability scorecard** (checks passed, diff, time, RSS per fixture and engine, plus the three computed criterion verdicts). Hand-written visual findings are in `visual-findings.md` and are included verbatim.

A filtered run (`--engine` and/or `--fixture`) only replaces the (fixture, engine) pairs it re-measures: it deletes those pairs' old run files first, leaves every
other engine's JSON alone, keeps the full run's date in `results/env.json`, and rebuilds the montages and `RESULTS.md` from everything on disk (the `Measured`
row of `RESULTS.md` says which engine was measured when). Page-1 PNGs are re-rasterized from `results/pdf/`, which is local and gitignored: a filtered run
needs the other engines' PDFs from an earlier run on the same machine to rebuild their tiles.

Raw JSON (one file per run) and the page-1 PNGs/montages are committed; PDFs are not (`results/pdf/` is gitignored; only run 1's PDF is kept).

Per-run JSON fields: fixture, engine, engine_version, run, status, exit_code, wall_seconds, inprocess_seconds (dompdf only),
rss_kb, php_peak_bytes (dompdf only), pdf_bytes, pages (pdfinfo), stderr_lines, stderr_tail.

## Engines

- **dompdf**: plain `dompdf/dompdf` ^3, the library laravel-dompdf wraps. `setPaper('A4')`, `chroot` = the fixtures directory, `setBasePath`
  = the same directory, `isRemoteEnabled=false`, font dir in `/tmp`. `php -d memory_limit=-1`. `php_peak_bytes` is
  `memory_get_peak_usage(true)` at the end; `inprocess_seconds` is hrtime around load + render + output. If the process is killed
  there is no metrics file, so those two fields are `null` and the row is a failure.
- **chrome**: `chromium --headless --no-sandbox --disable-gpu --no-pdf-header-footer --print-to-pdf`, plus `--disable-dev-shm-usage`
  (Docker's small `/dev/shm`) and a throw-away `--user-data-dir`. It is the fidelity reference. **Its RSS is approximate**: Chromium is
  multi-process, and GNU time reports the largest process it waited for, not the sum. Chromium also prints dbus/UPower errors in
  every container run; the suite drops those lines from `stderr_tail`.
- **wkhtmltopdf**: the **official patched-Qt build 0.12.6.1-3** from github.com/wkhtmltopdf/packaging (the one people run in production through Snappy; Debian's package is the unpatched build without `--footer-*` and with weaker `@page` support). The release has no trixie package, so the Dockerfile unpacks the bookworm `.deb` (arm64 or amd64) with `dpkg-deb -x` and installs its runtime libraries from trixie (`libssl3t64`, `libpng16-16t64` are the renamed bookworm packages); `ldd` is checked at build time. Runner (`runners/wkhtmltopdf.sh`): `wkhtmltopdf --quiet --enable-local-file-access -s A4 in.html out.pdf`. **Everything else is the default** on purpose, because that is how it is used: **smart shrinking ON** (the default; it scales the page content to fit, which changes where pages break and makes text smaller than in a browser), 10 mm margins (so the `@page` margins of the fixtures are not what it uses), no `--print-media-type`, no `--dpi`, JavaScript on. `--enable-local-file-access` is required in 0.12.6.1 for relative assets.
- **fulgur**: the raw `fulgur render` CLI (prebuilt, glibc), labelled `fulgur-cli 0.41 (raw engine)`. Its runner (`runners/fulgur.sh`) greps the HTML for
  assets and passes `-i` / `-f`; that scanning is part of its time.
- **htmlpdf**: our own binary (`rust/`, fulgur 0.41 as a library), the static musl build from `scripts/rust.sh build`, run as
  `htmlpdf render --input <html> --output <pdf> --options '{"base_path":"<fixtures dir>"}'` (`runners/htmlpdf.sh`). **No asset scanning in the
  runner**: finding, chroot-checking and registering assets is the binary's job. **No fonts are configured**: the fixtures ask for DejaVu Sans (or only generic families), which the binary embeds (`default_fonts`, on by default),
  i.e. what a user who sets nothing gets. fulgur-cli still sees the container's system DejaVu. Paper comes from each fixture's `@page`. The gap between this row and fulgur-cli is the cost of our layer (options, an HTML parse
  for asset discovery when the document has `<img`/`url(`/`<link`, the stdout capture, the atomic write).

## Fixtures added for the viability criteria

- **`tailwind.html`**: a Tailwind **v4** report card (flex, grid, gap, rounded, shadow, ring, `divide-y`, oklch colours, an arbitrary-value colour, CSS variables, `@layer components`, a gradient). The CSS is *compiled*, not hand-written: `tailwind/input.css` (`@import "tailwindcss"`, `@source` the HTML, a small `@theme`) is compiled by `tailwind/build.sh` with the official standalone CLI (v4.3.5, pinned in the Dockerfile) into `fixtures/assets/tailwind.css`, which is committed and linked with `<link rel="stylesheet" href="assets/tailwind.css">`, so it tests stylesheet linking too. No `print:` variants: the point is "use the same CSS as your app".
- **`breaks.html`** (written by `fixtures/make-breaks.php`, committed): only page-break behaviour, 17 pages in Chrome, unique `[[MARKERS]]`, every block a fixed pixel height so breaks do not depend on font metrics. Each construct was verified to matter by removing the property and re-running Chrome (the card straddles, the heading is orphaned, a row splits, orphans and widows leave 2 and 1 lines). Notable engine behaviour (see RESULTS.md for the numbers): dompdf honours `page-break-before/after: always` and the empty-div idiom but ignores `break-before: page` / `break-after: page`; wkhtmltopdf's smart shrinking changes the page budget, so nothing lines up.

## Known limitation found by the checks

Text drawn with DejaVu by fulgur loses the `fi`/`fl`/`ff` characters in `pdftotext` ("Oficina" becomes "Ofcina") although the page looks right. It is the engine (the raw fulgur CLI does the same), it affects copy and search, and a `content` check (`tailwind` / `ligatures`, `invoice` / `texts`) shows it. dompdf and wkhtmltopdf extract it correctly. **Update 2026-12-12:** fixed in the vendored fulgur-blitz for `htmlpdf` (`rust/patches/README.md`): Parley gave the ligature glyph a one-character text range, so ToUnicode lost the `i` / `l`. `pdftotext` now reads "Oficina fluxo affair". The raw `fulgur` engine in the runs below still shows the problem.

## fulgur behaviour our `htmlpdf` has to handle

Observed with fulgur 0.41.0 (prebuilt CLI, Debian trixie), all by experiment. `htmlpdf` now handles items 1 to 3 (see `rust/README.md`: what fulgur's `base_path`
does by itself, what the binary adds, and the JPEG workaround); items 4 to 7 are engine limitations that are documented, not patched.

1. **No relative asset resolution.** `<img src="assets/logo.png">` and `@font-face { src: url("assets/x.ttf") }` are **not** resolved against
   the HTML file's directory, neither when run from the same directory nor from another one. With no flags the PDF is written, exit code 0,
   **no warning**, the font silently falls back (DejaVu Serif/Sans) and the images are simply absent. Assets must be registered up front:
   `-f path/to/font.ttf` and `-i <name>=<path>`, where `<name>` must equal the `src` string **verbatim** (`-i assets/logo.png=/abs/logo.png`;
   `-i logo.png=...` does not match `src="assets/logo.png"`). The font family comes from the font file, so `-f` plus `font-family: "Pacifico"` works.
   `fulgur.sh` therefore scans the HTML for `<img src="...">` and `url(...)` and passes the local files it finds (skipping `data:` and `http(s):`).
   If the file named in `-i` does not exist fulgur prints `Warning: failed to load image ...`; if the image is never registered there is no message at all.
   Our CLI needs a base-path resolver (and a policy for remote URLs and for `chroot`-style escapes, like dompdf's).
   **Update (library API):** `Engine::builder().base_path(..)` makes fulgur resolve `<link rel="stylesheet">` and `@import` itself (refusing paths outside the base),
   but still not `<img>`, CSS `url()` images or `@font-face`; `@font-face` is not implemented at all (fonts match by the name inside the font file), and `data:`
   URIs do not work for `<img>` or CSS images. `htmlpdf` implements all of that on top.
2. **JPEG without explicit dimensions collapses.** `<img src="photo.jpg" style="width:300px">` (or `width=` only, or no size) renders nothing and
   takes zero height, even though the file is registered and valid. The same JPEG with both `width` and `height` attributes renders. PNG and GIF
   size correctly from CSS `width` alone. `fonts-images.html` deliberately uses CSS width only (that is how templates are written), so
   fulgur shows no JPEG there. **Update:** adding `width`/`height` attributes is not enough (attributes plus a CSS `width` still collapse); `htmlpdf` adds
   `aspect-ratio: w/h` from the file header (and the attributes when the author gave neither). Details and the guard test: `rust/README.md`.
3. **`ERROR: ...` noise.** `ERROR: Unexpected token` is printed, exit code 0, PDF written and correct. It is html5ever's HTML parse-error report, which blitz-html
   prints with `println!`, i.e. on **stdout** (an earlier version of this note said stderr). `htmlpdf` therefore captures
   fd 1 during the render and reports each line as an `engine` warning, so a PDF on stdout is never corrupted. It appears for the `@page { @top-center ... }`
   block in `report-50-gcpm` (7 lines) and for any document with misnested or unusual markup. The CLI also prints `PDF written to <path>` on stderr;
   `htmlpdf` has no such line. Our CLI must not treat engine output as failure; use the exit code and the output file.
4. **Margin boxes ignored their default alignment** (corrected 2026-12-11; this was first reported as a `:right`-page bug, which is wrong): on every page, `@top-center` was drawn at the left of its box and `@bottom-right` at the bottom-left, and top boxes sat at the very top of the paper instead of the middle of the margin. fulgur never applied the CSS Paged Media default `text-align` / `vertical-align` of each margin box. Fixed in the vendored fulgur-blitz (`rust/patches/README.md`); no upstream issue is known.
5. **`position: fixed` header/footer (dompdf idiom).** The fixed block *is* repeated on every page; what was wrong was the content. `.pagenum:before { content: "Página " counter(page) " de " counter(pages) }` printed only "Página" (the selector spelling `:before` and the descendant selector `footer .pagenum` were not recognised, and `counter(page)`/`counter(pages)` only resolved in margin boxes), and `float: right` in the header is ignored. **Update 2026-12-12:** the footer is fixed in the vendored fulgur-blitz for `htmlpdf` (`rust/patches/README.md`): `Página N de 50` on each of the 50 pages (dompdf: `Página N de 0`). The raw `fulgur` engine in the runs below still prints "Página". `float: right` is **not** fixed: Blitz (blitz-dom 0.2.4, Taffy 0.9.2) has no float layout at all, see `visual-findings.md` and `PLANO.md` item 2.
6. **`border-collapse: collapse` was ignored** (borders doubled, rows 1px taller each). **Update 2026-12-11:** fixed in the vendored fulgur-blitz for `htmlpdf` (`rust/patches/README.md`); the raw `fulgur` engine in the runs below still shows it. Rowspan, column borders and per-segment borders next to a colspan are not covered. Floats and `display: table` blocks in the invoice still differ from Chrome (see findings).
6b. **`border-spacing` was ignored** (`border-collapse: separate`, the default, drew cells edge to edge; Chrome's UA sheet gives `table` 2px). **Update 2026-12-12:** fixed in `htmlpdf` by a vendored `blitz-dom` (`rust/patches/README.md`, section "blitz-dom: `border-spacing`"); the raw `fulgur` engine in the runs below still ignores it. The gap and the spacing at the table edges now match Chrome to the pixel; only `fonts-images` has a default (separate) table among the fixtures, so the other fixtures are unchanged (their tables use `border-collapse: collapse` or `border-spacing: 0`).
6c. **`rowspan` was ignored** (a cell never covered the rows below it and the next row's cells moved under it). **Update 2026-12-12:** fixed in `htmlpdf` by the vendored `blitz-dom` (occupied-slot matrix, `rowspan="0"` and overflow clamped to the row group) and `table_collapse.rs`, see `rust/patches/README.md`; the raw `fulgur` engine in the runs below still ignores it. None of the benchmark fixtures uses `rowspan`, so their numbers are unchanged.
6d. **`tfoot` was printed once, at the end of the table** (Chrome repeats it at the bottom of every page, like `thead` at the top). **Update 2026-12-12:** repeated in `htmlpdf` by the vendored fulgur-blitz (`rust/patches/README.md`, "repeated `tfoot`"), with Chrome's limit (a footer over a quarter of the page is not repeated); the raw `fulgur` engine in the runs below still prints it once. `report-50-*` and `table-20k` have no `tfoot`; the invoice fixture fits one page, so their numbers are unchanged.
7. **glibc >= 2.39** for the prebuilt gnu binaries (hence `debian:trixie`). `htmlpdf` is a static musl build and runs on `debian:bookworm-slim` and `alpine`.
   A static binary cannot use the engine's system-font discovery (fontconfig via `dlopen`), so `htmlpdf` scans the font directories itself for `system_fonts: true`.
8. Performance and memory: see `RESULTS.md`. The memory is in the Rust process; PHP memory stays flat.

## Fixture notes

- Paper is A4 portrait everywhere, set with `@page { size: A4 }` in each file (Chromium otherwise defaults to Letter) and with the engines' own
  A4 settings (`setPaper('A4')` for dompdf).
- Zebra rows use an explicit `class="alt"` rather than `:nth-child`, so no engine is penalized for selector support.
- `report-50-fixed.html` uses the pattern from the dompdf docs: `@page` margins, `header`/`footer` with `position: fixed` and **negative**
  `top`/`bottom` offsets that move them into the page margin, and `.pagenum:before { content: "Página " counter(page) " de " counter(pages); }`.
  **Chrome does not render this idiom correctly** (it positions the fixed blocks against the whole document, so they land mid-page and the
  numbers are not generated). I did not change the fixture to make Chrome look right, because this is exactly the markup dompdf users have.
  Consequence: Chrome is not a valid fidelity reference for `report-50-fixed`, and its diff scores there are not meaningful. `report-50-gcpm`
  is the same document with margin boxes and is the valid Chrome comparison for the report layout. Chrome gives 50 pages for both.
- The two report fixtures are 25 chapters (~2 pages each) and come out at exactly 50 pages in Chrome. `table-20k` is 20,000 rows.
- Font: Pacifico (SIL OFL 1.1, from github.com/google/fonts), license in `fixtures/assets/OFL-Pacifico.txt`. Its script look makes a fallback
  to DejaVu obvious. The PNG/JPEG are generated by `fixtures/assets/make-assets.php` (PHP GD) and committed.

## 2026-12-13: real-world invoices (wkhtmltopdf HTML) found three more engine gaps

Running the real real-world invoice HTML (made for wkhtmltopdf) through htmlpdf showed three bugs, all fixed in the vendored crates (`rust/patches/README.md`): (1) `tr { background; color: #fff }` was not painted (white text on white; Blitz gives `<tr>` / `<tbody>` / `<col>` no box), now copied onto the cells; (2) table column widths ignored everything but the first row's percentages (`<table width="100%">` with 10% / 5% / 20% cells was 35% wide, text overlapped), now min-content / percentage / fixed / table width as in CSS 2.1 and Chrome (surplus shared like Chrome; `table-layout: fixed` from the first row); (3) a `position: running()` element kept its height in the flow (the 98mm paystub pushed the invoice down 290pt and onto a second page), now out of the flow. `invoice_single_small` and `invoice_paystub_single` (Letter, 12mm) went from "overlapping text, no header bars" and 2 pages to the wkhtmltopdf layout and 1 page. Cost: none measurable (`table-20k` 10.3 -> 10.6 s, 385 pages, same count). Still different from wkhtmltopdf on the paystub: the margin-box font size (fulgur inherits the body's, Chrome the root's) and the stub table's cell spacing.

## 2026-12-13 (2): real-world audit, three more gaps

An audit of the 18 real-world cases against wkhtmltopdf (text diff with `pdftotext`, side by side PNGs) found, besides the bugs above, text that disappeared: (1) the "SERVICE DESCRIPTIONS" badge (a single-line `inline-block` that does not fit at the page end) was dropped in 132 of 158 `preview_bulk_158` documents, (2) logos and the PAID stamp (`data:` PNG, `width: 150px; height: auto`) were not drawn, (3) in a table without repeated header a row straddling the page end sent its single-line cells to the next page and lost the last line of the cut cell. All three are fixed (`rust/patches/README.md`, new sections of 2026-12-13); the measurements against Chrome are in `visual-findings.md`. A text-completeness guard (characters of `pdftotext`, case, whitespace and hyphens ignored; each real-world document vs wkhtmltopdf and v0.2.0, every fixture vs v0.2.0) found one more loss from the avoid alias (the totals block of `invoice_bulk_010` part_003 left below the page end) and now reports zero lost characters. Still different from wkhtmltopdf and not engine bugs: `text-transform` (separate item), DejaVu instead of Helvetica metrics (about 8% wider), blank pages after `page-break-after: always` + `page-break-before: always` on an empty block (Chrome gives them too).

## 2026-12-13 (3): `<br>`, `text-transform`, inline-block baseline, row groups, Helvetica metrics

Five more differences from the audit of the real-world cases (details and Chrome numbers in `rust/patches/README.md`): a trailing `<br>` (every address cell) added an empty line, so rows were 12px too tall and invoices ran onto extra pages; `text-transform` was ignored (text layer too); an `inline-block` badge hung over the next block (its baseline was not the box's bottom, and Parley's line did not make room); the Good / Better / Best cards were laid out sideways (a `table-row-group` outside a table became a flex-like row); and `Helvetica` / `Arial` fell to DejaVu Sans, 12% wider. All five are fixed (the font one by embedding Liberation Sans, OFL). Cost: the binary is 1.6 MB larger; no measurable time change.

## 2026-12-13 (4): table widths, `!important` breaks

Real HTML again: tables were 30px too wide in a padded container, a `max-width: 50%` cell was half its column, a fixed-layout `tr` bar was 80% wide, and every `page-break-inside: avoid !important` was ignored (cssparser leaves `!important` in the value). All four fixed (`rust/patches/README.md`). Not changed: the blank pages that `page-break-before: always` + `page-break-after: always` on an empty div give (Chrome gives them too, wkhtmltopdf collapses them; see the CHANGELOG discussion and `rust/patches/README.md`), and the inline-block that sits in the middle of a paragraph (the next line of that paragraph still overlaps it).

## Limitations

- One machine, one Docker VM (see the environment block). Absolute numbers are for comparison between engines in the same run only.
- Wall time includes process start-up; Chrome's includes launching the browser every time (no warm instance).
- Page-1 diff scores are a rough signal. Pixel differences from anti-aliasing and 1 px sizing (595 vs 596 px page width) contribute a floor
  of a few percent, which is why Chrome-vs-itself is 0 and everything else is not.
- The suite compares only page 1 visually. Later pages (header repetition, thead repetition on `table-20k`) were checked by hand, see findings.

## Pattern: border colours (reviewer note)

Across fixtures, fulgur draws several borders in the wrong colour: the orange `border-bottom` under the report `h1` comes out navy, table row separators come out black instead of light grey (invoice, report, table-20k), and the coloured `border-left` on the dashboard KPI tiles comes out black. Finding: this is a single bug. fulgur-blitz 0.41.0 paints every side of a box's border with the top border colour (its source says "use top border color for all sides for simplicity"; upstream issue [fulgur-rs/fulgur#906](https://github.com/fulgur-rs/fulgur/issues/906)). A box with only a `border-bottom` has a transparent top, hence the wrong colours above. It is fixed in htmlpdf by a patched copy of fulgur-blitz (`rust/patches/fulgur-blitz`, diff in `rust/patches/fulgur-blitz.diff`), guarded by `border_sides_are_stroked_in_their_own_colours` in `rust/tests/golden.rs`. The fulgur-cli column of the benchmark still shows the bug, because it is the raw upstream engine.
