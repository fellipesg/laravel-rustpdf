# Changelog

All notable changes to the `htmlpdf` binary and the Laravel package. The image tag (`fellipesg/htmlpdf:<major>.<minor>`) matches `htmlpdf --version`.

## 0.8.0 — 2026-12-24

PDF snapshots, and page and body margins like dompdf. `htmlpdf` 0.8.0 (image tag `0.8`) and package `v0.8.0`.

Install: `COPY --from=fellipesg/htmlpdf:0.8.0 /htmlpdf /usr/local/bin/htmlpdf`, or `php artisan rustpdf:install-binary`.

### Added

- `RustPdf\Testing\InteractsWithPdfSnapshots`: `assertPdfMatchesSnapshot()` pins a PDF's text lines, positions and page breaks (and optionally its pixels) in `tests/__snapshots__/rustpdf`, and fails with a readable diff when they change. Reads the PDF with poppler.
- `php artisan rustpdf:snapshot {view} --data= --name= --from=rustpdf|dompdf --visual --update --check --strict`, and `--all` over `config('rustpdf.snapshots.documents')`: the same snapshots without PHPUnit. `--check` never writes and exits non-zero on a difference, for CI. `--from=dompdf` renders the baseline with barryvdh/laravel-dompdf (now a dev dependency of the package, still only suggested for apps).
- `docs/snapshots.md`: requirements (poppler), the dompdf migration workflow and its tolerances, the everyday workflow, the command reference, determinism, a GitHub Actions example and how to update the engine.
- Docs recommend pinning the exact binary version (`fellipesg/htmlpdf:0.8.0`, not `0.8`) in production and CI, and updating it together with the package and the snapshots.

### Changed

- `php artisan rustpdf:install-binary` and the "not on the PATH" error print the exact image tag (`fellipesg/htmlpdf:0.8.0`) instead of `0.8`.
- README "When it fits" describes the dompdf-compatible defaults; the Tailwind numbers are labelled as browser-model (`css`) numbers.

### Fixed

- A document with no `@page { margin }` was laid out with fulgur's 20 mm margins, while dompdf 3.1.4's stylesheet gives every page `@page { margin: 1.2cm }`, so the usable width and the page breaks differed. New `default_margin` option (same syntax as `margin`): the base the `@page` cascade starts from, overlaid per side by the document's own `@page` margins (`@page { margin-top: 2cm }` keeps `default_margin` on the other three sides, like dompdf); `margin` still overrides everything and an omitted `default_margin` keeps the binary's 20 mm. The Laravel package sends `1.2cm` by default (`config('rustpdf.options.default_margin')`, `RUSTPDF_DEFAULT_MARGIN`, `->defaultMargin()` on `Pdf` and `Batch`). `box_sizing: dompdf` also resets the `body` margin to 0 (the browser default is 8px, dompdf has none; an author `body { margin }` wins), so the first text sits exactly where dompdf puts it. Engine patches `fulgur-blitz 0016-default-margin` and `blitz-dom 0012-dompdf-body-margin`.

**Upgrade note:** documents without an `@page` margin now get 12 mm margins on every page instead of 20 mm (like dompdf), so lines are wider and page breaks can move. Documents without a `body` margin rule also lose the browser's 8px around the body in `box_sizing: dompdf` mode, like dompdf. Set `RUSTPDF_DEFAULT_MARGIN=20mm` and `RUSTPDF_BOX_SIZING=css` to keep the old layout.

## 0.7.2 — 2026-12-22

Fixes found comparing a real document against dompdf 3.1.4. `htmlpdf` 0.7.2 (image tag `0.7`) and package `v0.7.2`.

### Fixed

- `line_height: dompdf`: an image (or inline-block) that is the only thing on its line is no longer moved up by 0.2 times its height. dompdf skips the baseline alignment for such a frame (white space and `<br>` do not count), so a logo alone in a padded `div` sits at the padding. Lines with text or a second box keep the 0.8 baseline. Engine patch `fulgur-blitz 0014-dompdf-lone-inline-box`.
- `box_sizing: dompdf`: tables stay border-box, as in dompdf, so `width: 100%` (or a fixed or percentage width) is the outer width. A collapsed table with side borders overflowed its container by half their sum, and a `separate` one with a border and padding by all of it. Engine patch `blitz-dom 0011-dompdf-tables-are-border-box`.
- A table that continues on the next page lost its bottom border (and the top one of the continuation) when the row next to that edge had a background: the cell backgrounds covered the table frame. The border of a split table is now painted after its cells. Engine patch `fulgur-blitz 0015-table-border-over-split-cell-backgrounds`.
- An `<img>` without a size, in a file inside `chroot` but outside `base_path`, was not drawn (any format but JPEG); it gets its intrinsic size like a `data:` image. `width: auto; height: auto` on `data:` and outside-`base_path` images is still not drawn: see `docs/limitations.md`.

## 0.7.1 — 2026-12-22

Package release only: the same code as 0.7.0, which never reached Packagist (its `v0.7.0` was tagged on the 0.6.1 code by mistake and had to be deleted, and Packagist does not reuse a deleted version). `htmlpdf` stays 0.7.0 (image tag `0.7`); see 0.7.0 below for the changes.

## 0.7.0 — 2026-12-19

Closer to dompdf: dashed and dotted borders fitted like dompdf, table cell `vertical-align`, a dompdf line height model, and text extraction of letter-spaced text. `htmlpdf` 0.7.0 (image tag `0.7`).

Install: `COPY --from=fellipesg/htmlpdf:0.7 /htmlpdf /usr/local/bin/htmlpdf`, or `php artisan rustpdf:install-binary`.

**Upgrade note:** the Laravel package now sends `line_height: dompdf` by default, so text lines are taller than in 0.6 (like dompdf) and page breaks can move. Set `RUSTPDF_LINE_HEIGHT=css` to keep the 0.6 layout.

**Upgrade note:** the package also sends `box_sizing: dompdf` by default: `box-sizing` is ignored and every box is content-box, like dompdf, so a `* { box-sizing: border-box }` reset no longer applies and boxes with padding or borders grow. Set `RUSTPDF_BOX_SIZING=css` to keep the 0.6 behaviour.

### Added

- `line_height` option (`"css"`, the default of the binary, or `"dompdf"`). `"dompdf"` sizes text lines like dompdf 3.1.4: a line is `line-height / font-size * fontHeight` tall (`fontHeight` = ascent + descent of the font times 1.1, `normal` = 1.2 times the font size) and the text sits on a baseline 0.8 of the line box below its top, so 9pt DejaVu Sans lines are 13.83pt apart (the browser model: 10.5pt) and an items table has dompdf's row heights (within 1px for the same font). The Laravel package sends `dompdf` by default (`config('rustpdf.options.line_height')`, `RUSTPDF_LINE_HEIGHT`, `->lineHeight('css')` to go back). Engine patches `blitz-dom 0009-dompdf-line-height` and `fulgur-blitz 0011-cell-valign-and-dompdf-line-height`.

- `box_sizing` option (`"css"`, the default of the binary, or `"dompdf"`). dompdf 3.1.4 does not implement `box-sizing`, so every box there is content-box even with `* { box-sizing: border-box }`; `"dompdf"` does the same. The Laravel package sends `dompdf` by default (`config('rustpdf.options.box_sizing')`, `RUSTPDF_BOX_SIZING`, `->boxSizing('css')` on `Pdf` and `Batch`). Engine patch `blitz-dom 0010-dompdf-box-sizing-and-no-strut` and `fulgur-blitz 0012-dompdf-box-sizing`.
- With `line_height: "dompdf"` there is no CSS strut, like in dompdf: a line is as tall as the tallest of its items, so a padded div holding only an `<img>` is the image plus the padding, `span<br>span` lines take their height from the spans and not from the parent's font, and white space between items adds no height. `"css"` is unchanged.

### Fixed

- A table row that fits a page is never cut at a page end any more: it moves to the next page whole, like dompdf (a series of small one-row tables with a dot above a date had the dots at the bottom of one page and the dates at the top of the next). A row taller than a page is still cut, and `page-break-inside: avoid` on `tr` keeps working. This replaces the browser behaviour of splitting a row between its lines. Engine patch `fulgur-blitz 0013-table-rows-do-not-split`.

- Text extraction no longer loses the rest of a line after the glyphs for `(` and `)` of the font subset (glyph numbers 40 and 41, found in any text with more than 40 distinct characters) meet in one PDF string: smalot/pdfparser ended the string at the first `)`. Every parenthesis in a glyph string is now escaped (krilla patch `0002-escape-parens`); the pages look the same.

- Text with `letter-spacing` can be extracted again: PDF readers that treat a large negative `TJ` number as a space (smalot/pdfparser, so anything that searches or parses the PDF in PHP) returned "V E R E D I T O" for `letter-spacing: 2px` text, because the engine's PDF writer (krilla) wrote the spacing as a gap after every glyph. The spacing is now the PDF character spacing operator (`Tc`) and the `TJ` array only keeps kerning and `word-spacing`; the page looks exactly the same (pixel-identical renders), and pdftotext was already fine. krilla is now vendored in `rust/patches/krilla` (one patch, `series/krilla/0001-char-spacing.patch`), like `blitz-dom` and `fulgur-blitz`.

- A table cell's `vertical-align` is honoured for text: `td` / `th` take `middle` from the row group like in browsers and dompdf, `top` and `bottom` work too (a one-line quantity next to a two-line item name used to sit at the top). Blitz already moved the line boxes of the cell (`align-content`); fulgur-blitz never drew that offset. Engine patch `0011-cell-valign-and-dompdf-line-height`; `baseline` is laid out like `top`.

- `border: 2px dashed` and `dotted` on a small box with `border-radius` no longer render as one or two short dashes (a 10px "provenance dot" looked like a chevron): dashed and dotted borders are now drawn the way dompdf 3.1.4 does, one side at a time with the pattern fitted to the side (an odd number of dashes, so the corners are filled and the pattern is symmetric; dots touch both ends) and a half arc at each rounded corner, so a small ring comes out whole. A small dashed square without a radius no longer starts its dashes at a corner. Solid, double and 3D borders are unchanged. Engine patch `0010-fitted-dashes`.

## 0.6.1 — 2026-12-16

Fixes: the remote_asset_skipped text, rustpdf:try with a file and laravel-dompdf, the macOS quarantine docs. `htmlpdf` 0.6.1 (the binary changed: image tag `0.6`).

Install: `COPY --from=fellipesg/htmlpdf:0.6 /htmlpdf /usr/local/bin/htmlpdf`, or `php artisan rustpdf:install-binary`.

### Fixed

- The `remote_asset_skipped` warning said remote assets were "not supported yet and are never fetched", which has been wrong since 0.6.0. It now reads `<url>: not fetched, remote assets are off (set remote_enabled to fetch them)`. The code is unchanged. `SECURITY.md` no longer claims the binary never fetches remote URLs.
- `rustpdf:try` with a file input and laravel-dompdf installed no longer fails on the dompdf side with "The communication protocol is not supported": dompdf gets the file's HTML and its directory as base path. The "Written to" path of a file input is now absolute.

### Changed

- CI: `release-binaries.yml` no longer runs on pull requests (macOS runners are often unavailable and blocked them); it runs on `htmlpdf-v*` tags and manually (dry run, artifacts only). `cargo test` on macOS arm64 now runs in `rust.yml` on push to `main` instead.

### Docs

- The macOS quarantine note in `docs/installation.md` now describes what happens: a quarantined, not notarized binary hangs silently from Terminal, and `xattr -d com.apple.quarantine` works only before the first launch.
- The README requirements no longer say macOS binaries "come with the next release": 0.6.0 ships them.

## 0.6.0 — 2026-12-16

Remote assets, `rustpdf:try` and downloadable binaries. `htmlpdf` 0.6.0 (the binary changed: image tag `0.6`).

Install: `COPY --from=fellipesg/htmlpdf:0.6 /htmlpdf /usr/local/bin/htmlpdf`, or `php artisan rustpdf:install-binary`.

### Added

- Remote assets: with `remote_enabled` (still off by default) `htmlpdf` fetches `http(s)` images, stylesheets (`<link>` and `@import`), CSS `url()` images and `@font-face` fonts. Only public hosts: DNS answers are checked and the connection goes to the checked address, loopback, private, link-local and reserved ranges are refused (redirects included), `allowed_remote_hosts` (`example.com`, `*.example.com`) restricts hosts and redirect targets, with `remote_timeout`, `remote_total_timeout`, `remote_max_bytes`, `remote_max_assets`, `remote_max_redirects` and `remote_concurrency`. New warnings `asset_remote_blocked`, `asset_remote_failed`, `asset_remote_timeout`, `asset_remote_too_large`, `asset_remote_limit` (all count for `--strict`); warning URLs lose their query string. Environment proxies are ignored. The `unsupported_option` warning for `remote_enabled` is gone. Adds ureq, rustls (ring) and webpki-roots to the binary.
- Laravel: URLs of the application (`asset()`, `url()`, `config('app.url')`) in `<img src>`, `<link href>` and `url()` are rewritten to the matching file under `public_path()` before rendering, so they need no network (`rustpdf.options.local_app_urls`, default `true`). `allowedRemoteHosts` / `allowed_remote_hosts` are now translated instead of dropped, and `config/rustpdf.php` gains the `allowed_remote_hosts` and `remote_*` keys (`RUSTPDF_REMOTE_ENABLED`).
- `php artisan rustpdf:install-binary` downloads the `htmlpdf` binary for the current OS and architecture (Linux and macOS, x86_64 and arm64) from the GitHub Release `htmlpdf-v<version>`, verifies it against `SHA256SUMS` (it refuses to install on a mismatch), writes it to `bin/htmlpdf` (or `--path`) and prints the `RUSTPDF_BINARY=` line. It never runs on its own.
- `.github/workflows/release-binaries.yml` builds the four binaries (static musl on Linux; macOS arm64 and x86_64) and `SHA256SUMS`, smoke-tests each, and attaches them to the Release when a `htmlpdf-v*` tag is pushed. Pull requests and manual runs only produce workflow artifacts.
- `php artisan rustpdf:try {file-or-view}` renders one of your own documents and prints time, pages, warnings and peak PHP memory, side by side with laravel-dompdf when it is installed. See `docs/usage.md`.
- A manually dispatched benchmark workflow (`.github/workflows/benchmark.yml`) runs the Laravel package benchmark on a GitHub Linux x86_64 runner and uploads the results as an artifact.

`rustpdf:install-binary` needs the binaries of the `htmlpdf-v0.6.0` release (the 0.5.1 release has none). The macOS binaries are not signed or notarized.

### Changed

- Benchmark pages state that the `Pdf::batch()->jobs(4)` figure uses 4 workers while the other packages render one document at a time; the loop is the like-for-like comparison. No number changed.
- Engine patches: `rust/patches/*.diff` are now ordered per-fix patch series (`rust/patches/series/`), each documented in `rust/patches/README.md` with its test and upstream status; drafts of upstream issue / PR texts are in `rust/patches/upstream/`. The vendored trees are unchanged (byte-identical), so the binary is too.
- `scripts/update-engine.sh <fulgur-version> <blitz-version>` fetches the pristine crates, applies the patch series in order, reports which patches fail and can run the golden tests in Docker (never commits). A weekly `engine-updates` workflow opens an issue when crates.io has a newer fulgur, fulgur-blitz or blitz-dom.
- New `rust` workflow: `cargo fmt --check`, `cargo clippy -D warnings` and `cargo test --locked` (unit, integration and golden tests) on every pull request and push to `main`, and a job that builds the static musl binary and runs `tests/Integration` (the package against the real `htmlpdf`, with poppler) on PHP 8.4 and Laravel 12.
- `tests/Integration` still skips when no `htmlpdf` or poppler is available, but with `RUSTPDF_REQUIRE_BINARY=1` (set in CI) that is a failure instead.
- The Rust sources are now `rustfmt`-formatted and clippy-clean (formatting and three small clippy fixes, no behaviour change).

### Docs

- `docs/roadmap.md` lists what is still open (Next, Later, Not planned), linked from the README. The bug report template now asks for the install method, OS and architecture, the options used and the warnings output.

### Notes

Versions 0.3.0, 0.4.0, 0.5.0 and 0.5.1 were removed from Packagist on 2026-12-15 after the repository history was rewritten: their tags now point to different commits, which Packagist does not accept for an existing stable version. The git tags still exist.

0.5.2 ships the same `htmlpdf` binary as 0.5.1 (image tag `0.5`); `^0.5` resolves to it. 0.6.0 is the first release since the Packagist cleanup that changes the binary.

## 0.5.2 — 2026-12-15

Package and documentation release; the `htmlpdf` binary is unchanged (0.5.1, image tag `0.5`).

### Changed

- The image is also published on Docker Hub as `fellipesg/htmlpdf` (same tags); `ghcr.io/fellipesg/htmlpdf` stays as a mirror. Install: `COPY --from=fellipesg/htmlpdf:0.5 /htmlpdf /usr/local/bin/htmlpdf`
- Benchmark pages and the README refreshed.
- CI test workflow runs the package tests on PHP 8.2–8.5 with Laravel 12 and 13.

## 0.5.1 — 2026-12-15

Fixes the pagination of very long tables and lowers the memory of large `border-collapse` tables.

Install: `COPY --from=fellipesg/htmlpdf:0.5 /htmlpdf /usr/local/bin/htmlpdf`

### Fixed

- A table with more than 10,000 rows no longer piles every later row onto the last page. Since 0.4.0 the rows past 10,000 were drawn over each other on the last page; tables of any length now paginate like Chrome.

### Performance

- Large `border-collapse` tables use less memory (about 15% on a 20,000-row table).

## 0.5.0 — 2026-12-14

Batch mode: many documents from one invocation.

Install: `COPY --from=ghcr.io/fellipesg/htmlpdf:0.5 /htmlpdf /usr/local/bin/htmlpdf`

### Added

- `htmlpdf batch [--jobs <n>]` reads jobs as JSON Lines on stdin (`id`, `input` or `html`, `output`, `options`, `strict`) and writes one JSON result line per job to stdout, in completion order. A failing job does not stop the others. Exit code `0` when all succeed, new code `6` when any failed. Details: `rust/README.md`, "Batch mode".
- Each document is rendered as `htmlpdf render` would: the PDF is byte-identical to the single-document run.
- `--jobs` (default: the CPU count) renders documents in parallel, one worker process each. A worker that dies fails only its in-flight job and is replaced. Memory stays bounded however many documents a batch holds.
- Laravel: `Pdf::batch()` returns a `RustPdf\Batch` with `addView()`, `addHtml()`, `addFile()`, `addMany()`, the usual paper and option defaults, `jobs()`, `timeout()` and `run()`. `run()` returns a `BatchResult` with one `BatchItemResult` per document, in the order added, carrying warnings and errors; `throwIfFailed()` raises one `RenderException` naming every failed document.

## 0.4.0 — 2026-12-14

The engine moves from Blitz 0.2 to **Blitz 0.3.0-beta.7** (a pre-release), which lays out `float` natively. fulgur 0.41 has no Blitz 0.3 release, so `fulgur-blitz` and `blitz-dom` are vendored and ported (`rust/patches/README.md`). Documents that use floats, tables or inline-blocks can render slightly differently: check them before upgrading.

Install: `COPY --from=ghcr.io/fellipesg/htmlpdf:0.4 /htmlpdf /usr/local/bin/htmlpdf`

### Changed (may alter existing PDFs)

- General `float: left | right`: text wraps around floats, `clear` works, floats that do not fit a row wrap to the next, and floats inside table cells or taller than their paragraph push the following blocks aside, as in Chrome. The simple shapes supported before (a price `float: right` in a cell, a floated check box beside a title) look the same.
- A `tfoot` written before the `tbody` is displayed after it and repeats on every page, as in Chrome.
- `@font-face { font-family: "Brand"; src: url(Pacifico.ttf) }` plus `font-family: "Brand"` draws in Pacifico, as in Chrome; `font_family_mismatch` is still reported.
- Text lines use the real font metrics for `line-height: normal`, and the default stylesheet spaces headings and paragraphs slightly differently.
- html5ever parse errors are no longer printed by the engine, so the `engine` warning for misnested markup is gone.
- The binary is larger (27.0 MB static musl, was 23.0 MB).

### Fixed

- Inline images are placed even when no font matches the document's families.
- A paragraph that holds a float is split at the page end like any other paragraph.
- A table cell `min-width` is a floor of its column; the last characters of the column were pushed off the page.
- A block of at most three lines that does not fit under the bottom margin moves whole to the next page (widows / orphans), as in Chrome; its last line used to be drawn below the page.
- Inline `<svg>` text keeps drawing with the system fonts.
- A `<link rel="stylesheet">` that cannot be read no longer blanks the page.

### Performance

- Faster startup and style resolution with the same output: mimalloc replaces musl's malloc, fonts are shared with the engine instead of copied, and large documents use parallel style resolution and text shaping. New dependency: `mimalloc` 0.1 (MIT).

### Known differences

- A float across a page end goes to the next page with its line; Chrome keeps the following lines on the previous page.
- `background-clip: text` is drawn as `border-box`.

## 0.3.0 — 2026-12-14

Simple `float` layout, table column widths and row / column backgrounds, no content lost at page breaks, `text-transform`, Helvetica / Arial metrics (Liberation Sans), quirks-mode tables, faster layout, and the opt-in `collapse_adjacent_breaks` option. Several of these change how existing documents render: read "Changed" before upgrading from 0.2.

Install: `COPY --from=ghcr.io/fellipesg/htmlpdf:0.3 /htmlpdf /usr/local/bin/htmlpdf`

### Changed (may alter existing PDFs)

- A document without a doctype (quirks mode) draws its tables with `font-size`, `line-height`, `font-weight`, `font-style`, `white-space` and `text-align` reset instead of inherited from the body, as Chrome and wkhtmltopdf do; a rule of the document still wins.
- Text set in `Helvetica`, `Arial` or `Helvetica Neue` is drawn with the embedded Liberation Sans (Helvetica / Arial metrics, SIL OFL) instead of DejaVu Sans, which is about 12% wider; lines wrap and pages break accordingly. `sans-serif` is unchanged. The binary grows by about 1.6 MB.
- Tables whose cells have a `width` (px or %) use a new column algorithm: a table that used to come out narrower than its `width` is now as wide as asked, and fixed cell widths include the cell's border and padding as in `content-box`.
- Tables with `border-collapse: collapse` or row / column backgrounds are laid out once instead of twice (faster, same output). A checked radio or checkbox is styled as `:checked` on the first style pass.

### Added

- Option `collapse_adjacent_breaks` (default `false`; JSON option, `options.collapse_adjacent_breaks` in `config/rustpdf.php` / `RUSTPDF_COLLAPSE_ADJACENT_BREAKS`, `Pdf::collapseAdjacentBreaks()`): wkhtmltopdf-compatible page breaks. A forced `break-after` of an empty block does not start another page when nothing was placed since the previous forced break, so an empty `page-break-before` / `page-break-after: always` div no longer leaves a blank page. With the option on, a forced break at the very end of the document does not print the empty last page either (wkhtmltopdf does not; Chrome does).

### Fixed

- Tables with `width: 100%` in a padded container (the Bootstrap `.container`) are as wide as the container's content box.
- `max-width` on a table cell is ignored, as in browsers.
- A `table-layout: fixed` table whose column widths add up to less than its width shares the surplus like Chrome.
- `page-break-inside: avoid !important` (and the other break properties with `!important`) is honoured.
- A `<br>` that ends a block or a table cell no longer adds an empty line, as in browsers. (A block holding only a `<br>` is still two lines; Chrome has one.)
- `text-transform: uppercase | lowercase | capitalize` is applied (inherited by table cells from `tr` / `table`), in the drawn text and in the text layer.
- An `inline-block` with text sits on the baseline of its last line, so the next block no longer starts under it.
- The children of a `display: table-row-group` / `table-header-group` / `table-footer-group` outside a real table stack in one anonymous cell (CSS 2.1 17.2.1) instead of being laid out side by side.
- A narrow `float` shim: a block whose children are `float: left | right` boxes plus one line of content is laid out as a row (`<td>Name <span style="float:right">$5</span></td>`; a floated check box beside a block title). Superseded by general floats in 0.4.
- `background` on `<tr>`, `<tbody>` / `<thead>` / `<tfoot>` and `<col>` / `<colgroup>` is painted behind the cells.
- Table column widths follow CSS: percentage and fixed `width`s of every row count, a column is never narrower than its content, a `width: 100%` table is 100% wide, and `table-layout: fixed` uses the first row. Text no longer overlaps in tables with percentage columns.
- An element with `position: running(name)` is taken out of the normal flow: the content after it no longer moves down by its height.
- An `inline-block` that does not fit at the page end moves to the next page with its text; it used to be dropped.
- `data:` images with no size, or with only a width and `height: auto`, are drawn at their intrinsic size or ratio; they were dropped. A JPEG without width and height gets only `width` added, so `max-width` keeps the ratio.
- A table row that straddles the page end keeps its cells together, and the last line of a cut cell is no longer lost.
- A `page-break-inside: avoid` row that does not fit the end of the page, inside a table nested in a table cell, moves to the next page instead of staying below the page end.
- `tr { page-break-inside: avoid }` (the legacy spelling) keeps the row whole; `page-break-inside` works as an alias of `break-inside` everywhere.

### Known limitations

- `float` is only laid out for the simple case above (a row of floated boxes plus one line of content). Text wrapping around a float, `clear` and wrapping rows of floats are not supported.

## 0.2.0 — 2026-12-12

Install: `COPY --from=ghcr.io/fellipesg/htmlpdf:0.2 /htmlpdf /usr/local/bin/htmlpdf`

### Changed (may alter existing PDFs)

- Tables with `border-collapse: separate` (the default) now get `border-spacing`, including the 2px user-agent default, like Chrome. Cells are no longer edge to edge, and the table is taller by the spacing. `border-collapse: collapse` is unaffected.
- A table cell's `height` is now a minimum, as in CSS: cells grow to fit their content instead of clipping it.
- `tfoot` repeats at the bottom of every page the table spans, like `thead`. It is not repeated when it is taller than about a quarter of the page (Chrome's rule); it is then printed once, after the last row.
- A `position: fixed` block that prints `counter(page)` / `counter(pages)` costs a second layout pass (about 1.7x on that document only). Documents without such a block are unchanged.

### Fixed

- `counter(page)` and `counter(pages)` in `position: fixed` blocks (the dompdf footer idiom, `Página N de M`) now print the real numbers on every page.
- Counter `content` rules now accept descendant selectors (`footer .pagenum::before`) and the single-colon `:before` / `:after`.
- `rowspan` is laid out: spanning cells cover the rows below them and the next row's cells keep their columns (also in collapsed-border tables).
- `border-spacing` is honoured (see above).
- Ligatures (`fi`, `fl`, `ff`) keep all their characters in the extracted text, so `pdftotext`, copy and search read "Oficina" instead of "Ofcina". The page looks the same.
- `htmlpdf --version` now matches the image tag, and CI checks it.

### Known limitations

- `float` is ignored by the layout engine (Blitz has no float layout). This is the biggest gap for dompdf migrations: `float: right` inside a `position: fixed` header stacks its texts on the left.
- A `rowspan` cell cut by a page break is painted on the page where its row starts, and not drawn on the following pages (Chrome splits it).
- A `tfoot` written before the `tbody` stays on top and is not repeated.
- Counter `content` rules support only descendant chains of simple selectors, not `>`, `+` or compound selectors such as `a.b`.

## Earlier releases

0.1.0 and 0.1.1 (and 0.1.2, which was not released separately): see git history.
