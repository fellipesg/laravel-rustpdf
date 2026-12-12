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

