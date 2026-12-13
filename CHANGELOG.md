# Changelog

All notable changes to the `htmlpdf` binary and the Laravel package. The image tag (`ghcr.io/fellipesg/htmlpdf:<major>.<minor>`) matches `htmlpdf --version`.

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
