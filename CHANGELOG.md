# Changelog

All notable changes to the `htmlpdf` binary and the Laravel package. The image tag (`ghcr.io/fellipesg/htmlpdf:<major>.<minor>`) matches `htmlpdf --version`.

## 0.4.0 — 2026-12-14

Moves the engine from Blitz 0.2 to **Blitz 0.3.0-beta.7** (Stylo 0.25, Taffy 0.16, Parley 0.14; a pre-release) so that `float` is laid out by the engine instead of by a narrow shim. fulgur 0.41 has no Blitz 0.3 release, so `fulgur-blitz` and `blitz-dom` are vendored and ported (`rust/patches/README.md`, `rust/patches/BLITZ-0.3-PORT.md`). Re-check the PDFs of documents that use floats, tables or inline-blocks before upgrading.

Install: `COPY --from=ghcr.io/fellipesg/htmlpdf:0.4 /htmlpdf /usr/local/bin/htmlpdf`

### Faster startup and style resolution (same PDFs)

- mimalloc replaces musl's malloc (about 40% less CPU for a small invoice, `estimate_bulk_290` 2.0 s to about 1.1 s on the same host); fonts are shared with the engine instead of copied; the bold / italic faces of the embedded families are registered only when the document can use them; Stylo's parallel traversal and parallel text shaping are used for big documents (400 KB of HTML / 1000 inline layouts); the parsed document is not torn down before exit; the `::marker` rewrite is skipped when there is no `::marker`.
- PDFs are byte-identical to the previous build on the 152 real-world documents and the 17 fixtures (with and without `collapse_adjacent_breaks`).
- New dependency: `mimalloc` 0.1 (MIT).

### Changed (may alter existing PDFs)

- General `float: left | right`: text wraps around floats (several lines), `clear` works, floats that do not fit one row wrap to the next, floats inside table cells and floats taller than their paragraph push the following blocks aside, all checked against Chromium. Documents that used the 0.3.0 shim shapes (a price `float: right` in a cell, a floated check box beside a title) look the same; documents with other floats, which 0.3.0 stacked as blocks, now match Chrome. The real-world `invoice` fixture's totals box is now beside the notes (Chrome) instead of under them.
- A `tfoot` written before the `tbody` is displayed after it and repeats on every page, as in Chrome (it stayed in place before).
- `@font-face { font-family: "Brand"; src: url(Pacifico.ttf) }` plus `font-family: "Brand"` draws in Pacifico, as in Chrome (it fell back to DejaVu Sans); `font_family_mismatch` is still reported.
- Text lines use the real font metrics for `line-height: normal`, and the default stylesheet of Blitz 0.3 spaces headings and paragraphs slightly differently.
- html5ever parse errors are no longer printed by the engine, so the `engine` warning for misnested markup is gone.
- Binary: 27.0 MB static musl (was 23.0 MB).

### Fixed

- Inline images are placed even when no font matches the document's families (a blank last-resort font is registered for Parley's layout; text in it is never drawn and no font reaches the PDF), as in 0.3.0.
- A paragraph that holds a float is split at the page end like any other paragraph (it was one unit, and a paragraph taller than a page lost its float).
- A cell `min-width` (`min-width: 18rem` on the real-world price column) is a floor of its column; it used to be ignored by the column sizing (new engine) and the last characters of the column were pushed off the page.
- A block of at most three lines that does not fit under the page's bottom margin is moved whole to the next page (widows / orphans), as in Chrome; it used to stay in place and its last line was drawn below the page, so `Thank you.` of one real-world preview was lost.
- Inline `<svg>` text (chart labels) keeps drawing with the system fonts.
- A `<link rel="stylesheet">` that cannot be read no longer blanks the page.

### Known differences (not fixed)

- A float that sits across a page end goes to the next page with the line it is anchored to and the lines beside it; Chrome keeps the lines that follow the float on the previous page.
- `background-clip: text` is drawn as `border-box`.

### Parity and speed (v0.3.0 against this build, static musl aarch64, 4 CPUs)

- Text completeness: 0 characters lost against v0.3.0 and wkhtmltopdf on the 152 real-world documents and the 15 fixtures, with `collapse_adjacent_breaks` off and on. Page counts equal to 0.3.0 in every real-world case (1622 pages off, 1303 on; wkhtmltopdf 1348).
- Speed (`rodar_benchmark.py`, median of 3, seconds; 0.3.0 then this build): `invoice_bulk_079` 5.20 / 4.95, `invoice_paystub_040` 5.13 / 4.23, `estimate_bulk_290` 2.32 / 1.39, `preview_bulk_079` 1.57 / 0.95, `preview_bulk_158` 4.95 / 2.67; the single documents (0.04 to 0.12 s) are within noise (`invoice_single_large` 0.081 / 0.086, `invoice_paystub_single` 0.106 / 0.118, `estimate_single_small` 0.078 / 0.054). No regression; the larger documents are 5 to 45% faster.

## 0.3.0 — 2026-12-14

Simple `float` layout, table column widths and row / column backgrounds, no content lost at page breaks, `text-transform`, Helvetica / Arial metrics (Liberation Sans), quirks-mode tables, a single, faster layout pass, and the new opt-in `collapse_adjacent_breaks` option. Several of these change how existing documents render: read "Changed" before upgrading.

Install: `COPY --from=ghcr.io/fellipesg/htmlpdf:0.3 /htmlpdf /usr/local/bin/htmlpdf`

### Changed (may alter existing PDFs)

Upgrading from 0.2: re-check the PDFs of documents that use any of the following. The binary also grows by about 1.6 MB (the embedded Liberation Sans).

- A document without a doctype (quirks mode, like the real-world estimates and the Bootstrap pages written for wkhtmltopdf) draws its tables with `font-size`, `line-height`, `font-weight`, `font-style`, `white-space` and `text-align` reset instead of inherited from the body, as Chrome and wkhtmltopdf do (HTML spec, quirks-mode `table` rule); a rule of the document still wins. With `body { line-height: 1.43 }` the lines of every table cell were 18.6px instead of Chrome's 15px, so the real-world estimates were taller than in Chrome and wkhtmltopdf and their last lines spilled onto an extra page (estimate_bulk_290: 650 pages, 580 with this change; 290 with `collapse_adjacent_breaks`).
- Rendering a document with `border-collapse: collapse` tables or row / column backgrounds is about 15% faster (estimate_bulk_290: 2.10 s to 1.80 s): the document was laid out twice and is now laid out once, and the cells' `style` rewrite no longer restyles their whole subtrees. The PDFs are byte-identical (checked on the 152 real-world documents). A checked radio or checkbox is styled as `:checked` on the first style pass, so it no longer depends on the document having a table.
- Text set in `Helvetica`, `Arial` or `Helvetica Neue` is drawn with the embedded Liberation Sans (Helvetica / Arial metrics, SIL OFL; the binary grows by 1.6 MB) instead of DejaVu Sans, which is about 12% wider; lines wrap and pages break accordingly. `sans-serif` and documents that do not name these families are unchanged.
- Tables whose cells have a `width` (px or %) are laid out with the new column algorithm: a table that used to come out narrower than its `width` is now as wide as asked, and fixed cell widths include the cell's border and padding as in `content-box`.

### Added

- Option `collapse_adjacent_breaks` (default `false`; JSON option, `options.collapse_adjacent_breaks` in `config/rustpdf.php` / `RUSTPDF_COLLAPSE_ADJACENT_BREAKS`, `Pdf::collapseAdjacentBreaks()`): wkhtmltopdf-compatible page breaks. A forced `break-after` of an empty block does not start another page when nothing was placed since the previous forced break, so the real-world `page-break-pdf` div (empty, `page-break-before` and `page-break-after: always`) no longer leaves a blank page. With the option on, a forced break at the very end of the document does not print the empty last page either (wkhtmltopdf does not; Chrome does).

### Fixed

- Tables with `width: 100%` in a padded container (the Bootstrap `.container`) are as wide as the container's content box; they were wider by its padding (30px past the right edge).
- `max-width` on a table cell is ignored, as in browsers (`.notes-column { max-width: 50% }` made a 50% column half as wide).
- A `table-layout: fixed` table whose column widths add up to less than its width shares the surplus like Chrome (two `40%` cells of a 100% table fill it; the `tr` bar was 80% wide).
- `page-break-inside: avoid !important` (and the other break properties with `!important`) is honoured; it was dropped, so blocks written that way were cut at a page break.
- A `<br>` that ends a block or a table cell no longer adds an empty line (`a<br>` is one line, `a<br><br>` two), as in browsers. Every address cell of the real-world invoices ended with one, so rows were a line too tall and documents ran onto extra pages. (A block holding only a `<br>` is still two lines; Chrome has one.)
- `text-transform: uppercase | lowercase | capitalize` is applied (inherited by table cells from `tr` / `table`): the text drawn and the text layer of the PDF hold the transformed text, like Chrome.
- An `inline-block` with text (a badge such as "BILLING TYPE:") sits on the baseline of its last line, so its margin box is inside the line and the next block no longer starts under it. It used to hang over the next block.
- The children of a `display: table-row-group` / `table-header-group` / `table-footer-group` outside a real table stack in one anonymous cell (CSS 2.1 17.2.1) instead of being laid out side by side (the "Good / Better / Best" package cards).
- A narrow `float` shim: a block (table cell, div, `position: fixed` header) whose children are `float: left | right` boxes plus one line of content is laid out as a row, so `<td>Fertilizer <span style="float:right">$671.00</span></td>` puts the price at the right edge on the line of the name (the package cards' prices were under the service names) and a `float: left` checkbox has its `display: block; overflow: hidden` title on its right, as in Chrome / wkhtmltopdf. A floated checkbox is 20px wide, not 26. A `display: table-row-group` outside a table (the cards' `padding: 25px` wrapper) ignores its padding, border and margin as in Chrome. Text wrapping around a float, `clear`, wrapping rows of floats and floats beside `::before` / `::after` boxes keep the old layout. Documents without a floated child are unchanged.
- `background` on `<tr>`, `<tbody>` / `<thead>` / `<tfoot>` and `<col>` / `<colgroup>` is now painted (behind the cells, not in `border-spacing`). Header bars written as `tr { background: #0be440; color: #fff }` were white on white.
- Table column widths follow CSS: percentage and fixed `width`s of every row count (not only the first), a column is never narrower than its content, a `width: 100%` table is 100% wide and the surplus is shared like Chrome, and `table-layout: fixed` uses the first row. Text no longer overlaps in tables with percentage columns.
- An element with `position: running(name)` is taken out of the normal flow: the content after it no longer moves down by its height (the margin box still shows it). It spans the whole width between the page margins when it is the only box on its edge.
- An `inline-block` (a badge such as "SERVICE DESCRIPTIONS") that does not fit at the page end is moved to the next page with its text; it used to be dropped from the PDF. A wrapper whose first child does not fit moves as a whole, without leaving a border line behind.
- `data:` images with no size, or with only a width and `height: auto` (logos, stamps), are drawn at their intrinsic size or ratio, as in Chrome; they were dropped. A JPEG without width and height gets only `width` (not `height`) added, so `max-width` keeps the ratio.
- A table row that straddles the page end keeps its cells together: single-line and empty cells stay on the first page next to the cut cell (they used to be pushed to the next page), and the last line of a cut cell is no longer lost.
- A `page-break-inside: avoid` row that does not fit the end of the page, inside a table nested in a table cell, moves to the next page instead of staying below the page end where its text was not drawn (introduced by the `page-break-inside` alias above, never released).
- `tr { page-break-inside: avoid }` (the legacy spelling, as dompdf documents it) keeps the row whole: a row crossing the page end no longer leaves its single-line cells on the next page. `page-break-inside` now works as an alias of `break-inside` everywhere.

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
