# Changelog

All notable changes to the `htmlpdf` binary and the Laravel package. The image tag (`ghcr.io/fellipesg/htmlpdf:<major>.<minor>`) matches `htmlpdf --version`.

## Unreleased

### Fixed

- `background` on `<tr>`, `<tbody>` / `<thead>` / `<tfoot>` and `<col>` / `<colgroup>` is now painted (behind the cells, not in `border-spacing`). Header bars written as `tr { background: #0be440; color: #fff }` were white on white.
- Table column widths follow CSS: percentage and fixed `width`s of every row count (not only the first), a column is never narrower than its content, a `width: 100%` table is 100% wide and the surplus is shared like Chrome, and `table-layout: fixed` uses the first row. Text no longer overlaps in tables with percentage columns.
- An element with `position: running(name)` is taken out of the normal flow: the content after it no longer moves down by its height (the margin box still shows it). It spans the whole width between the page margins when it is the only box on its edge.

- An `inline-block` (a badge such as "SERVICE DESCRIPTIONS") that does not fit at the page end is moved to the next page with its text; it used to be dropped from the PDF. A wrapper whose first child does not fit moves as a whole, without leaving a border line behind.
- `data:` images with no size, or with only a width and `height: auto` (logos, stamps), are drawn at their intrinsic size or ratio, as in Chrome; they were dropped. A JPEG without width and height gets only `width` (not `height`) added, so `max-width` keeps the ratio.
- A table row that straddles the page end keeps its cells together: single-line and empty cells stay on the first page next to the cut cell (they used to be pushed to the next page), and the last line of a cut cell is no longer lost.
- A `page-break-inside: avoid` row that does not fit the end of the page, inside a table nested in a table cell, moves to the next page instead of staying below the page end where its text was not drawn (introduced by the `page-break-inside` alias above, never released).
- `tr { page-break-inside: avoid }` (the legacy spelling, as dompdf documents it) keeps the row whole: a row crossing the page end no longer leaves its single-line cells on the next page. `page-break-inside` now works as an alias of `break-inside` everywhere.

### Changed (may alter existing PDFs)

- Tables whose cells have a `width` (px or %) are laid out with the new column algorithm: a table that used to come out narrower than its `width` is now as wide as asked, and fixed cell widths include the cell's border and padding as in `content-box`.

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
