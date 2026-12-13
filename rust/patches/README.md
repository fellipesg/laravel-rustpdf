# Patches

`fulgur-blitz/` carries eleven fixes, all in `src/`: margin-box default alignment, per-side border colours, `border-collapse: collapse`, `counter(page)` / `counter(pages)` in `position: fixed` blocks, ligature text extraction, the repeated `tfoot`, row / row group / column backgrounds and running elements out of the flow, `page-break-inside: avoid` on table rows, and (2026-12-13, batch 2) an inline-block that does not fit at the page end, the cells of a row that straddles the page end, and the last line of a split paragraph. `fulgur-blitz.diff` is the combined change.

`blitz-dom/` is a second vendored crate (added 2026-12-12): the crates.io `blitz-dom` 0.2.4 with `border-spacing` mapped to the table grid gap, `rowspan` implemented, the table column widths computed (percentages, min-content, table width, `table-layout: fixed`) and, since 2026-12-13, a trailing `<br>` that does not start a line, `text-transform`, inline-block baselines and row groups outside tables, and a narrow `float` shim (a block whose children are floats and one line of content is laid out as a row). Its diff is `blitz-dom.diff`; see the sections about `blitz-dom` below.

## fulgur-blitz: margin-box default alignment

`fulgur-blitz` 0.41.0 draws the text of every `@page` margin box at the top-left of the box rectangle. The
rectangles are computed correctly (`gcpm/margin_box.rs`); what is missing is the default alignment of CSS
Paged Media 3: `text-align` left / center / right for `top-left` / `top-center` / `top-right` (same for
bottom), center for the side boxes, right for the left corners and left for the right corners; `vertical-align`
middle everywhere except `left-top` / `right-top` (top) and `left-bottom` / `right-bottom` (bottom). Visible
effect: `@top-center` at the left, `@bottom-right` at the left, top boxes at the very top of the paper. It was
first reported as a `:right`-page bug; it is on every page. No upstream issue is known (searched
fulgur-rs/fulgur for "margin box", "top-center", "text-align margin").

The fix is in `MarginBoxRenderer::render_page` (`src/render.rs`), stage 3 only: the box content is wrapped in
`<div style="height:<rect height>px;display:flex;flex-direction:column;justify-content:...;text-align:...">`.
Measurement (stages 1a/1b) still uses the unwrapped HTML, and the render cache key is the wrapped HTML. An
author `text-align` stays on the inner div and wins; an author `vertical-align: top|middle|bottom` in the rule
replaces the default `justify-content`. Unit tests are next to `escape_attr` in `render.rs`; the golden test
`margin_boxes_use_their_default_alignment` in `tests/golden.rs` checks positions in the PDF. Remove the fix
with the same steps as above when upstream applies the defaults.

## fulgur-blitz: `border-collapse: collapse`

`fulgur-blitz` 0.41.0 ignores `border-collapse`. Blitz lays a table out as a CSS grid in which every cell keeps its
own border box, so `td { border: 1px solid }` is two lines 1px apart on every shared edge and each row is 1px taller
than in Chrome. Stylo computes `border-collapse` (and `border-spacing`) but nothing reads them; the painter only
ever sees one `BlockStyle` per cell. No upstream issue exists for this backend (searched fulgur-rs/fulgur for
"border-collapse", "collapse border table"; #985 and #986 are about the separate Raikiri backend).

The fix is a new module, `src/table_collapse.rs`, called at the end of `blitz_adapter::resolve`. It does not touch the
painter or Taffy. After the first layout it finds each `<table>` whose computed `border-collapse` is `collapse` and that
is not yet marked `data-fulgur-collapsed`, builds the cell grid from the DOM (`colspan` and, since 2026-12-12, `rowspan`, placed like `blitz-dom` does),
and for every cell side picks the winning border among the cell, the neighbouring cell(s), the rows, the row groups and
the table (hidden, then wider, then style, then cell > row > row group > table, then the top / left one). The winner's
colour and style are written, with half its width (whole px, because Stylo snaps computed widths: the cell below or right
of a line gets the ceil half, the other the floor half, the table the matching half on its outer edges), into the `style`
attribute of the cell; rows and row groups get no border, the table `padding: 0`. A second `doc.resolve()` then gives the
box sizes of Chrome's collapsing model, and the existing border painter draws each half, so the halves meet as one line.
Because the geometry itself changed, page breaks, the repeated `thead` and the border that closes a table fragment need no
special case. Unit tests are in `table_collapse.rs`; the golden tests `collapsed_borders_are_one_line_per_shared_edge`
(positions equal to Chrome's, measured with getBoundingClientRect), `collapsed_borders_resolve_conflicts` and
`collapsed_borders_hold_across_a_page_break` are in `tests/golden.rs`. Not covered: `<col>` borders, one border
per segment next to a `colspan` cell (the widest wins), `border-radius`; see `rust/README.md`. Remove the fix with the same
steps as above when upstream honours `border-collapse`.

## fulgur-blitz: `counter(page)` / `counter(pages)` in `position: fixed` blocks

The dompdf idiom is a `position: fixed` footer whose `:before` prints the page numbers:
`footer .pagenum:before { content: "Página " counter(page) " de " counter(pages) }`. With fulgur-blitz 0.41.0 it printed
just "Página". Three separate causes (2026-12-12; no upstream issue is known, searched fulgur-rs/fulgur for "counter(page)",
"position: fixed counter"):

1. **The rule was never recognised.** `gcpm/parser.rs` only accepted a lone simple selector and the double-colon
   `::before`. `.pagenum:before` (the spelling dompdf documents) and `footer .pagenum::before` (a descendant selector)
   were skipped, so Blitz rendered only `items[0]` of the multi-item `content`: the string "Página ". The prelude parser now
   accepts `:before` / `:after` and a chain of simple selectors joined by whitespace. `ContentCounterMapping` gets
   `ancestors` (outermost first); `CounterPass` checks them against the DOM parents (`ancestors_match`). A descendant rule is
   only ever read for its `content` (other GCPM properties and a flattened static string are left alone, so nothing that was
   ignored before changes meaning).
2. **`page` / `pages` have no value outside a margin box.** `CounterPass` resolves `content` before layout from the
   `counter-*` rules, and the page is not known then, so both read 0 ("Página 0 de 0"). A fixed block is laid out once and
   painted on every page, so it has no single value anyway.
3. **So a fixed block that prints them is copied per page.** Pass 1 (a normal layout) finds the outermost
   `position: fixed` elements whose subtree holds an element a `page` / `pages` mapping targets
   (`blitz_adapter::page_counter_fixed_roots`) and counts the pages. If there are any, the engine runs a second layout
   (as it already does for `target-counter()`): before `CounterPass`, `clone_fixed_blocks_per_page` deep-clones each such
   block once per page, next to the original, and tags the copies `data-fulgur-page` / `data-fulgur-pages`.
   `CounterPass` turns those tags into the `page` / `pages` counters for that subtree only (they are popped afterwards,
   so content after the footer still reads 0), and `append_position_fixed_fragments` (`pagination_layout.rs`) emits a
   copy's fragments on its own page instead of on all pages. Fixed blocks without these counters are untouched and
   still repeat on every page.

Node ids found in pass 1 are used in pass 2 (parsing is deterministic) and are re-checked against the markup before
copying. They are not resolved against styles in pass 2 on purpose: resolving styles before `CounterPass` leaves the
`data-fulgur-cid` attributes it writes without a restyle hint and the generated rules would not apply. The copying is
bounded by `MAX_SUBTREE_PAGE_FRAGMENTS` (nodes x pages).

Cost: a document whose fixed block prints the page counters is laid out twice (the body is not shared between passes): `report-50-fixed`, release build, glibc, aarch64, same machine, 170-200 ms -> 280-320 ms (about 1.7x).
Everything else is unchanged and single pass. Not covered: the counters inside a fixed block that is nested in another
fixed block, a `counter-style` other than what `format_counter` already supports, descendant selectors for anything but
pseudo-element `content` (not `>` / `+` / compound selectors such as `a.b`).

Tests: unit tests in `gcpm/parser.rs` (`test_parse_single_colon_pseudo_is_accepted`,
`test_parse_descendant_selector_*`); golden tests `fixed_footer_prints_the_page_number_and_total_on_every_page` and
`descendant_selectors_and_single_colon_pseudo_elements_resolve_counters` in `tests/golden.rs`, which fail on the
unpatched crate. Remove the fix with the same steps as above when upstream resolves page counters outside margin boxes.

## fulgur-blitz: ligature text extraction (`fi` / `fl` / `ff`)

Added 2026-12-12. Text drawn with a font that has ligatures (DejaVu has `fi`, `fl`, `ff`) looked right but
`pdftotext` read "Ofcina" for "Oficina" and "fuxo" for "fluxo". Parley 0.6 shapes a ligature as one
`LigatureStart` cluster that owns the glyph, followed by glyph-less `LigatureComponent` clusters for the other
characters (`parley-0.6.0/src/layout/data.rs`, around line 750). `Cluster::text_range()` of the start cluster covers only
the first character. fulgur-blitz pairs each glyph with its cluster's range (`ShapedGlyph.text_range`) and hands it to
`krilla::text::KrillaGlyph`; Krilla 0.7 then writes `text[range]` to the ToUnicode CMap, so the ligature glyph mapped to
"f" and the "i" was lost. Krilla itself is correct (it supports multi-character mappings) and is not patched.

The fix is `annotated_glyphs` in `src/convert/mod.rs`, used by the three places that built the pairs
(`convert/mod.rs`, `convert/inline_root.rs`, `convert/list_marker.rs`): for a ligature-start cluster it extends the range
over the following component clusters. Only the text range changes; glyph ids, advances and layout are identical, so
the page looks the same. Golden test `ligatures_keep_all_their_characters_in_the_extracted_text` in `tests/golden.rs`
fails on the unpatched crate ("Ofcina fuxo afair"). Remove the fix when Fulgur/fulgur-blitz widens the range upstream.

## fulgur-blitz: per-side border colours

`fulgur-blitz` 0.41.0 paints every side of a box's border with the top border colour
([fulgur-rs/fulgur#906](https://github.com/fulgur-rs/fulgur/issues/906)). `fulgur-blitz/` is the crates.io
0.41.0 source with that fixed: `BlockStyle` gets `border_colors` (top, right, bottom, left), the border
painter uses them, and it only takes the shared-stroke shortcuts when all four colours are equal.
`Cargo.toml` selects it with `[patch.crates-io]`.

`fulgur-blitz.diff` is the change (all five fixes) against the pristine release (`src/` only). Apply it to a fresh
`fulgur-blitz-0.41.0` checkout with `patch -p1 < fulgur-blitz.diff`.

To regenerate it after editing `fulgur-blitz/src`, with the pristine source in `/tmp/orig/src`:

```bash
mkdir -p /tmp/d && cd /tmp/d && rm -rf a b && mkdir a b
cp -R /tmp/orig/src a/src && cp -R <repo>/rust/patches/fulgur-blitz/src b/src
diff -ruN a/src b/src | perl -pe 's/^((---|\+\+\+) [^\t]+)\t.*/$1/' > <repo>/rust/patches/fulgur-blitz.diff
```

Remove the patch when upgrading fulgur to a release that fixes all these issues: delete the `[patch.crates-io]`
section from `Cargo.toml`, delete `rust/patches/`, and refresh `Cargo.lock`. The regression test
`border_sides_are_stroked_in_their_own_colours` in `tests/golden.rs` then guards the behaviour on the
upstream engine.

## blitz-dom: `border-spacing`

Added 2026-12-12. `blitz-dom` 0.2.4 (`src/layout/table.rs`, `build_table_context`) lays a `<table>` out as a Taffy
grid and builds the grid style from `stylo_taffy::to_taffy_style`, which has no notion of `border-spacing`: `gap` stays 0.
Stylo computes `border-spacing` and Blitz's own UA sheet (`assets/default.css`) even sets `table { border-spacing: 2px;
border-collapse: separate }` like Chrome, but nothing read it, so every `border-collapse: separate` table (the default!)
had cells edge to edge. No upstream issue is known (searched DioxusLabs/blitz for "border-spacing", "table gap").

The fix is in `build_table_context`, a few lines, only when the computed `border-collapse` is `separate`: the horizontal /
vertical `border-spacing` becomes the grid `gap` (column gap / row gap), and, because CSS also puts the spacing between the
outer cells and the table's border edge (Taffy has no such thing), the same amounts are added to the table's padding on the
four sides (percentage / calc padding on a table is left alone). With `border-collapse: collapse` nothing is added, so the
spacing is ignored as CSS requires; `fulgur-blitz/src/table_collapse.rs` needs no change (it forces the table padding to 0
and rewrites the borders, and the 2111 `fulgur-blitz` unit tests still pass against the patched `blitz-dom`).

`blitz-dom/` is the pristine crates.io source (only `.cargo-ok` dropped) plus that change; its `Cargo.toml` is untouched
(there are no path dependencies), and `rust/Cargo.toml` selects it with `blitz-dom = { path = "patches/blitz-dom" }` in
`[patch.crates-io]`. `Cargo.lock` changes by dropping the registry `source` / `checksum` of `blitz-dom`. `blitz-dom.diff` is the
change against the pristine release, `src/` only; apply it to a fresh `blitz-dom-0.2.4` with `patch -p1 < blitz-dom.diff`.
Regenerate it as for `fulgur-blitz` (pristine source in `/tmp/orig/src`, the patched one in `rust/patches/blitz-dom/src`).

Effect: a default table now has 2px between cells and 2px at its edges, like Chrome. Of the benchmark fixtures only
`fonts-images` has such a table (`invoice`, `report-*` and `table-20k` use `border-collapse: collapse`; `breaks` has
`border-spacing: 0`); there the table is 4px taller and the second image / the following paragraph move accordingly, matching
Chrome. Tests: golden `border_spacing_separates_cells_and_insets_the_outer_edges` and
`default_border_spacing_is_two_px_and_collapse_ignores_it`, which fail without the patch. Remove it with the same steps as
above (delete the `blitz-dom` line from `[patch.crates-io]` and `rust/patches/blitz-dom*`, refresh `Cargo.lock`) when upstream
Blitz maps `border-spacing`.

## blitz-dom: `rowspan`

Added 2026-12-12. `build_table_context` / `collect_table_cells` (`blitz-dom/src/layout/table.rs`) read `colspan` but
gave every cell `grid-row: span 1` and placed the next cell at `col + colspan`, so a cell with `rowspan` neither covered the
rows below it nor made the following rows leave its columns free: the cells of the next row slid left under it.

The fix implements the occupied-slot matrix of the HTML table model. `collect_table_cells` keeps `occupied[row][col]`; before
placing a cell it skips the occupied columns, then writes `grid-row: <row> / span <rowspan>` (and the explicit `grid-column`
it already wrote) and marks every slot the cell covers. `rowspan` follows the HTML rules: missing or invalid is 1, `0` means to
the end of the row group, anything else is capped at 65534 and at the rows left in the group (a real row group, `thead`,
`tbody` or `tfoot`, is its own boundary, found by counting its rows first; rows directly under `<table>` end at the table's
last row). `colspan` is now clamped to 1..1000 (it was unbounded). One related change: a cell's fixed `height` is now its
`min-height` (CSS treats `height` on a cell as a minimum); as a hard height it stopped a `rowspan` cell from stretching over
the rows it spans, and clipped content that needed more room. `rowspan` cells share the height of the rows they span through
Taffy's grid track sizing (the spanning item's extra height is spread over the rows), as in Chrome's table layout.

`fulgur-blitz/src/table_collapse.rs` builds the same matrix (same rules, same clamping), so collapsed borders are right: a
cell's top border is resolved against the cells above its first row, its bottom against the cells below its last row, and its
left / right against every distinct cell along its side (a spanning cell's side that touches several neighbours takes the
widest border, as for `colspan`). A cell that spans two rows has its own left border as one line and the line between it and
two neighbours is drawn by those neighbours.

Tests: golden `rowspan_cell_spans_two_rows_and_pushes_the_next_row_right`, `rowspan_in_a_collapsed_table_shares_its_lines`,
`rowspan_is_clamped_to_its_row_group_and_zero_runs_to_its_end` (all fail on the previous patch and match Chrome's
`getBoundingClientRect` numbers), and `rowspan_cell_cut_by_a_page_break_keeps_all_content_once` (fixture
`tests/fixtures/table-rowspan-pages.html`). Page breaks: the cell is not repeated; it is painted on the page where its row
starts and its text is printed once, so no content is lost or duplicated, the header repeats and the later rows keep their
columns. Known difference from Chrome, which splits the cell: the continuation of the spanning cell is not drawn on the
following pages (no left border and no closing bottom border for its remaining part). Remove the change with the same steps as
above when upstream Blitz implements `rowspan`; `blitz-dom.diff` and `fulgur-blitz.diff` are regenerated as described above.

## fulgur-blitz: repeated `tfoot`

Added 2026-12-12. `pagination_layout.rs` already repeated the first `table-header-group` on every page a table spans
(`repeating_table_header` finds the header cells, `fragment_repeating_table` fragments the body in a page that is shorter by the
header band, shifts the body down by the band and clones the header cells onto each continuation page). A `tfoot` was an
ordinary body group, so it was printed once, after the last row. Chrome repeats it under the last row of every page
(2026-12-12, no upstream issue known).

The fix mirrors the header. `collect_repeating_table_cells` also claims the first `table-footer-group` (`footer_cell_ids`,
kept out of `body_cell_ids`). `RepeatingTableHeader` gets `footer_top_px`, `footer_gap_px` (the row gap above it, `border-spacing`) and
`footer_band_px` (footer height plus gap). The table is then taken through `fragment_repeating_table` when it has a header **or** a
footer (a table with only a footer has a "band" of just its top padding / spacing). The body is fragmented in
`page - header band - footer band`; each table fragment grows by both bands; and `append_footer_fragments` records the footer cells
(and their descendants) on every page the table occupies at `lowest body cell of that page + footer_gap_px`, so on every page
including the last the footer sits directly under the last row, as in Chrome, and a table that fits on one page is unchanged. The
lowest body *cell* is used, not the table fragment's bottom, because on a page that ends mid-table the fragment also includes the
row gap. Pages after the first count against the existing repeat budget; the end cursor grows by the footer band too.
Collapsed borders need nothing extra: `table_collapse.rs` rewrote the cell borders before pagination and the footer cells are
copies of those boxes.

When the footer is not repeated (all as in Chrome, found by sweeping page heights 110-400px with 1-4 footer rows in headless
Chromium): `demote_oversized_footer` moves the footer cells back into the body, in layout order, when the footer is more than a
quarter of the page's content height (`MAX_REPEATED_FOOTER_FRACTION`; Chrome repeats at 24% and not at 26%) or when header,
footer and the first body row do not fit together; a `tfoot` written before the `tbody` (the engine lays it out in place, it does
not reorder) stays a body group; a footer with a forced break or page-name change inside is not repeated either (the check shared
with the header). So a footer taller than the page, or a two-row footer on a small page, is printed once, the `thead` keeps
repeating, and nothing loops. A `tfoot` with a `rowspan` cell goes through the same rules (Chrome's quarter rule decides).
All 28 combinations of page height x footer rows agree with Chrome on page count and whether the footer repeats.

The existing unit test `repeating_table_metadata_uses_only_the_first_header_group` now expects the `tfoot` in
`footer_cell_ids`, not in `body_cell_ids`. Golden tests (`tests/golden.rs`): `tfoot_repeats_at_the_bottom_of_every_page_of_a_table`,
`tfoot_repeats_without_a_thead`, `invoice_tfoot_repeats_on_both_pages_with_the_collapsed_borders` fail on the previous code;
`tfoot_is_printed_once_on_a_one_page_table`, `a_tall_tfoot_is_not_repeated_and_the_table_still_paginates` and
`a_tfoot_before_the_tbody_stays_in_place` pin what must not change. Not covered: the table's own bottom padding / border and the
`border-spacing` below the footer are not part of a table fragment (as for the header, only cells are measured); a footer that
itself would have to split across pages. Remove it with the same steps as above when upstream repeats `tfoot`.

## fulgur-blitz: row, row group and column backgrounds

Added 2026-12-13. `<tr style="background-color: #0be440; color: #fff">` painted nothing, so white text sat on a white page (the real-world
invoices colour every header bar this way, `.first_tr { background-color: #0be440 !important }`). A background on a `<td>` worked.
Cause: Blitz lays a table out as one grid of cells; the `<tr>` is a leaf grid item that gets a 0 x 0 box at the origin
(`blitz-dom/src/layout/table.rs`, `TableItemKind::Row`, measured with `compute_leaf_layout(..., ZERO)`), row groups (`tbody` / `thead` /
`tfoot`) and `<col>` get no layout at all, and `fulgur-blitz/src/convert/table.rs::collect_table_cells` skips a child whose width and
height are 0 and just walks into its children, so no `BlockStyle` is ever built for a row, a group or a column (2026-12-13, no upstream issue
known). Painting them from their own boxes is not an option: there is none, and the repeated `thead` / `tfoot` and the page breaks work
on cells.

The fix is a new module, `src/table_background.rs`, called from `blitz_adapter::resolve` next to `table_collapse::apply` (they share the
second `doc.resolve()`). CSS 2.1 section 17.5.1 paints column groups, columns, row groups, rows and cells in that order, and a row's
background shows only under its cells (not in `border-spacing`). So for every cell it reads the computed `background-color` of its column
group and column (by `span` and the cell's first column, from the HTML occupied-slot matrix, `rowspan` clamped to the row group),
row group and row, flattens them with source-over alpha compositing under the cell's own colour and, when the cell's own colour is not
opaque, writes the result into the cell's `style` attribute as `background-color: rgba(...) !important` (the cell then overrides author
`!important` rules of its own, which are already part of the flattening). Pagination (repeated `thead`, `tfoot`), `border-collapse` and
rowspan need nothing extra because the cell is what is drawn. The table is marked `data-fulgur-rowbg` so it is done once; a table
whose rows, groups and columns have no background is untouched and costs only the scan.

Not covered: only the colour is propagated, a `background-image` / gradient on a row or a group is not (its positioning area would be
the row, not the cell); a `colspan` cell takes the layers of its first column; `bgcolor` on `<tr>` depends on Stylo's presentational hints.
Tests: golden `row_group_and_column_backgrounds_are_painted_behind_their_cells` (fails without the pass: only the cell with its own
colour is painted; Chrome's `getBoundingClientRect`: cells at x = 30 / 80, y = 26 / 52, 40 x 20 with `border-spacing: 10px 6px`, nothing in the
gap), `translucent_row_colours_are_composited_over_their_group`, and unit tests in `table_background.rs`. Remove it when upstream Blitz /
fulgur-blitz paints row, row group and column backgrounds.

## blitz-dom: table column widths

Added 2026-12-13. `build_table_context` built the grid's column tracks from the first row only, `Length` for a cell with a fixed `width`
(plus its padding), `Percent` for a percentage and `auto` otherwise, and a later row could only raise a `Length` column. A Taffy track
sized `30%` is exactly 30%, so: a table with `width="100%"` whose columns were `10% / 5% / 20%` in the `thead` was 35% filled (the rest
of the 100% stayed empty); a column narrower than its content (a long unbreakable text, `12/01/2026` in 5%) overlapped the next one; the
cells of other rows never counted; a `colspan` cell in the first row made too many columns (`columns.push` once per cell) (2026-12-13, no
upstream issue known; Blitz has the TODO "account for padding/border/margin" in that code). The real case is the property table of
`invoice_single_small.html` (real-world): `<table width="100%">`, `thead` cells 10% / 5% / 20%, `tbody` cells 30% / 10% / 10%; "12/01/2026"
printed over "$ 0.00".

Taffy cannot express "at least min-content, at least N%, then share what is left", so the widths are now computed in
`compute_table_layout` (`blitz-dom/src/layout/table.rs`, called instead of `compute_grid_layout` from `layout/mod.rs`) and handed to the
grid as fixed tracks (a clone of the container style for that pass, `TableTreeWrapper::container`). `collect_table_cells` now records a
`ColumnSpec` per column (`Auto`, `Fixed` = width + padding + border for `content-box`, `Percent`) from every row of the table (only the
first row with `table-layout: fixed`), `colspan > 1` cells do not size a single column, percent beats fixed, the widest fixed value wins. At
layout time:

- every cell is measured with `compute_child_layout` at `MinContent` and `MaxContent` (border-box, `SizingMode::ContentSize`); a column's min /
  max is the widest of its single-column cells; a spanning cell widens the columns it covers equally when they are too narrow together;
- the table width is the definite `known_dimensions` / `width` (clamped by `min-width` / `max-width`), or, for `width: auto`, the available
  width clamped between the sum of the min-content widths and what the columns ask for (a percentage column asks for `max / percent` of the whole,
  like Chrome); a table never gets narrower than the sum of the min-content widths (it grows);
- `distribute_columns`: every column gets its min-content width; percentage and fixed columns get what they ask for first (percentages in column order,
  capped at 100% in total: 60% + 70% is 60% + 40%); auto columns then grow toward max-content; the surplus goes to the auto columns in proportion
  to their width, else to the percentage columns in proportion to their percentage, else to the fixed ones;
- `table-layout: fixed` with a definite width: no measuring, the first row decides (fixed / percentage widths, the rest in equal parts); with `width: auto` the auto algorithm is
  used, as CSS 2.1 says.

`table_collapse.rs` needs no change (collapsing only changes the borders, and the second layout recomputes the columns). Column widths now
include the cell's border for `content-box` cells (they used to ignore it, which made such tables a few px narrower than Chrome's). Not covered:
`<col width>` / `<colgroup>`, percentage padding, `colspan` cells with their own `width`. Measured against Chrome (`getBoundingClientRect`, `@page` and body margin 0, `border-spacing: 0`, `td` padding 0;
blocks of fixed width stand in for text): `width=800` with 30% / 10% (150px content) / 20%: Chrome 365 / 191.7 / 243.3, htmlpdf 365 / 192 / 243
(unpatched 240 / 80 / 160, the middle one overlapping); auto width with 100px / 60px / 40px: 100 / 60 / 40; `width: 200px` with a 190px and a 20px column: the table grows to 210 in both; `table-layout: fixed`
400px: 100 / 150 / 150; 60% + 70%: 480 / 320; auto columns 64 / 400 / 15 in 800: 106.9 / 668 / 25.1 (htmlpdf within 1px, Blitz rounds boxes to whole px); `colspan=2` over 100 + 100: 333.3 / 333.3 / 133.3. With real text the
percent-column surplus follows the same rule; the text of the real-world property table no longer overlaps. Cost: the two measurements per cell are cached by Taffy and the grid no longer has to size
auto columns, so there is no measurable change (`table-20k` 10.3 s before, 10.6 s after, 385 pages; `invoice` 60 -> 75 ms, `report-50-fixed` 365 -> 383 ms, release, aarch64, in Docker). Tests: golden
`table_column_widths_follow_percentages_min_content_and_the_table_width` (fails on the previous patch). Remove it with the same steps as above when upstream Blitz sizes table columns by the CSS
table algorithm; `blitz-dom.diff` is regenerated as described above.

## fulgur-blitz: running elements leave the flow

Added 2026-12-13. `position: running(name)` content is meant for a margin box (`content: element(name)`) and is not part of the page
body. `RunningElementPass` already serialized the element for the margin box and the pagination pass already ignored its height when it
advanced its cursor (`pagination_layout.rs`, around line 552: a zero-height fragment is recorded so the page of its source position is
known), but the element itself stayed in the Blitz layout, so every sibling after it had been laid out below it and the fragmenter
picked the shift up as "inter-child gap" (`gap = this_top_in_body - prev_bottom_y_in_body`, same file, around line 679). The first body line moved down by the running
element's height (72.9pt against 48.1pt in the minimal case; the real-world 98mm tear-off stub pushed a whole invoice down by about 290pt, to a second page).

The fix (`blitz_adapter.rs`, `RunningElementPass::apply`) sets `display: none` on every registered running element once its HTML is in the
store. The margin boxes are rendered from the stored HTML, so they are unchanged, the node still enters the pagination geometry (zero
height fragment) and the siblings are laid out as if it were not there; nested and mixed inline content behave the same. Chrome has no
`position: running`, so the reference for the first line is the same document without the element: both put it at 48.1pt (letter, 12mm margins). Golden test
`running_element_takes_no_room_in_the_flow_and_its_margin_box_spans_the_width` fails on the previous code (first line at 82.0px against 57.3px).

Margin box width, checked against css-page-3 5.3.2.2: with only `@bottom-center` generated (left and right boxes empty) the box is B with A and C of width 0, the
rules give B its max-content plus all the flex space, i.e. the whole available width (page width minus the left and right page margins, 725.3 CSS px / 544pt for letter with 12mm). That is what
`gcpm/margin_box.rs::distribute_sizes` already does ("one position defined: gets the full available space"), so a 100%-wide table in it fills the area between the page margins (verified: table at x = 45.35px, width 725.0px); nothing to fix. It is the margin area of the page, not the paper edge to edge. With
left / right boxes that also have content, the centre box gets its flex share as the spec says. A centered `text-align` from the margin box default is inherited by the cells of a table in it, as in Chrome.
Remove the change when upstream hides running elements from the flow.

## fulgur-blitz: `page-break-inside: avoid` on table rows

Added 2026-12-13. Found by review of the real dompdf app (`benchmarks/fixtures/real/vehicle-maintenance.html`, page 5): the last row of "Itens da manutenção" showed only its first cell, the Quantidade / Preço / Total cells were on the next page, under the repeated header. Two causes, one old and one new:

1. `column_css.rs` parsed `break-inside` but not the legacy `page-break-inside` (dompdf's spelling), and it dropped every rule with a descendant selector, such as the fixture's `.items-table tr { page-break-inside: avoid }`, so rows were never kept whole. Fixed: `page-break-inside` is an alias of `break-inside`, and a rule whose selector is a comma-separated list of descendant chains of compound selectors (`.a tr`, `.a .b td`) is now kept (`StyleRule::descendants`, matched against the ancestors in `walk`; `>` and `~` and pseudo-classes are still dropped). Both apply to every element, not only rows.
2. The table fragmenter places the cells of a row one after the other. When a row ends a little below the page bottom (all its cells are stretched to the row height) the first cell, a multi-line text block, was split at line edges and its lines fit on the page, while the single-line cells of the same row went through the "child does not fit" gate and were pushed to the next page: cells of one row on two pages. v0.2.0 had this too (it needs a row straddling the page end; the new column widths of 2026-12-13 only moved the break in this fixture). In `fragment_block_subtree_inner` a table cell whose row has `break-inside: avoid` now counts as `avoid_inside` (`row_avoids`; also for tables without a repeated header, such as the fixture's photo grid, whose first photo used to be drawn on one page and its caption and second photo on the next), so the whole row moves to the next page, as in Chrome. Rows without the property still split cell by cell as before (known gap: a straddling row without `avoid` can still separate its cells).

Test: golden `a_table_row_with_page_break_inside_avoid_keeps_all_its_cells_on_one_page` (fails without the alias: row 4 has its first cell on page 1 and the rest on page 2). 

## fulgur-blitz: an inline-block that does not fit at the page end vanished

Added 2026-12-13. Found with the real-world previews (wkhtmltopdf HTML): the "SERVICE DESCRIPTIONS" badge is a `display: inline-block` `div`, and in 132 of the 158 documents of `preview_bulk_158` it was missing from the PDF (green box and text). A single-line `inline-block` between block siblings sits in an anonymous block that is itself a one-line inline root (the inline box is painted by that block's paragraph). The body-level recursion gate (`fragment_pagination_root`) found that the inline-block did not fit the room left on the page and recursed into the one-line block: it was cut at the page end (a 20px fragment in the margin) and the atomic child moved to the next page, so the paragraph that paints the text had no fragment on either page. No upstream issue known.

Two changes. (1) That gate no longer recurses into a body-level single-line inline root that holds an `inline-block` (`is_unsplittable_inline_line`); the existing "does not fit" path moves the whole box to the next page. (Making `would_split_block_subtree` answer `false` for every single-line inline root fixed the same case but dropped the "Sign here ..." block of three previews, so it is not done.) (2) The body-level recursion into a wrapper passed `initial_page_occupied = false`, so the wrapper's first in-flow child could never move to the next page: `<div><div class="badge">..</div>..</div>` at the page end put the badge in the bottom margin, and that is the shape of the real-world previews (`.service-descriptions-header-first-item`, a wrapper whose first child is the badge). It now passes `cursor_y > 0.0` (something already stands on the strip) unless the child is a flex / grid container (its cells co-split), the flag the nested walker always had for later siblings; the nested "does not fit" cut no longer emits a zero-content fragment of the parent (that painted the wrapper's top border as a line under the previous content) when none of its children is on that page.

Against Chrome (letter, 12mm, a 950px filler then the badge): Chrome has page 1 = "filler", page 2 = badge + "after badge"; htmlpdf before: page 2 had only "after badge"; now the same as Chrome, also for the badge as first child of a bordered wrapper and of a `page-break-inside: avoid` wrapper (no border sliver at the end of page 1). Test: golden `an_inline_block_that_does_not_fit_moves_to_the_next_page_instead_of_vanishing` (fails on the previous code: pages "filler" / "after badge"). Remove it when upstream moves unsplittable inline roots whole.

## htmlpdf: `data:` images without both dimensions

Added 2026-12-13 (`rust/src/assets.rs`, not a vendored crate). The engine learns the size of a local image from the file (Blitz fetches it), but a `data:` URI is registered under a generated name in fulgur's `AssetBundle`, which Blitz never reads: its intrinsic size is unknown, so an `<img>` whose height depends on it collapsed to zero height and was not drawn. The real-world invoices have `.logo { width: 150px; height: auto !important; max-height: 100px !important }` and a PAID stamp with no size: both were missing (`pdfimages -list` showed none). With `width` and `height` both given (attribute or CSS) it worked, which hid the bug. The JPEG workaround (`fix_jpeg`) already did this for JPEGs; it is now `fix_intrinsic_size` and covers every `data:` raster (PNG, GIF, WebP, BMP): it adds `aspect-ratio: w/h` to the inline style and, when neither a `width` nor a `height` attribute is present, only `width="<w>"` (a presentational hint: author CSS still wins, `max-width` still shrinks the image in proportion; the earlier JPEG code added `height` too, which would distort a `max-width: 100%` image). Files are left alone (the unit tests `png_is_left_alone` and `img_and_css_urls_are_registered_verbatim` pin it).

Chrome (getBoundingClientRect, 480x160 PNG, in pt): no size 360 x 120; `.logo` rule above 112.5 x 37.5; `width: 240px` 180 x 60; `width="240"` 180 x 60; `height="60"` 135 x 45; `max-width: 100px` 75 x 25; 100x100 attributes 75 x 75. htmlpdf draws all of them within 1pt (before: none was drawn). Test: golden `data_uri_images_without_both_dimensions_use_their_intrinsic_size_and_ratio`.

## fulgur-blitz: a row that straddles the page end keeps its cells together

Added 2026-12-13. In a table without a repeated `thead` / `tfoot` the cells of a row were walked one after the other (the same-row bookkeeping, `row_state`, only ran for flex / grid containers and for the repeating-table path). A tall cell was cut at a line edge and the cursor moved to the next page; the single-line (or empty) cells of the same row, whose boxes are stretched to the row height and so cross the page end, went through the "child does not fit" cut and were pushed whole to the next page, below the tall cell's remainder (y = 38 on page 2 while the remainder starts at y = 0). Their text moved away from the row, and the last line of the cut cell was lost as well. No upstream issue known.

Four changes in `pagination_layout.rs` / `render.rs`. (1) `fragment_block_subtree_inner` also uses the co-split row bookkeeping when the parent is a table, row group or row (`is_table_container_node`), so every cell of a row starts from the row's top. (2) A table cell that holds at most one plain-text line (or nothing), whose first content fits on the page but whose box does not, and whose row has a sibling that does split, is cut at the page end like Chrome does (`fragment_cell_box`: the part up to the end here, the rest from y = 0 on the next page), through the same branch as the line split; `avoid`, transforms and cells with element children keep the old paths. (3) `paragraph_lines_for_page` gives the last fragment of a paragraph every line that is left: the fragment height comes from the rounded layout metrics while the shaped lines have a fractional pitch, so the final line (`A line6`) fell over the budget and was dropped. (4) A recursion into a child whose earlier sibling already has a fragment on the current page passes `initial_page_occupied = true` (not under flex / grid / table parents, which co-split, and not for flex / grid children), so the first row of a table nested in a cell of an outer table can move to the next page. This one is about **lost text**: the real-world invoices have a global `tr { page-break-inside: avoid }`, and since the avoid alias of batch 1 the totals block (an outer row holding a nested table whose last row has the "Dolor at saepe ..." text and the inline-block "Pay Online" button) that did not fit the end of page 1 stayed there, its lower rows below the page end where nothing is drawn: the text was missing from `invoice_bulk_010` part_003 and part_007 (v0.2.0 had it, wkhtmltopdf has it). Also the vehicle-maintenance photo grid (`.photo-grid tr { page-break-inside: avoid }` in a layout-table cell): both photos stay together and the captions are no longer drawn in the page margin (Chrome moves the whole row). Cost: three real-world invoices (`invoice_bulk_079` parts 22, 40, 44) whose totals overshoot the page end by a few px and used to fit only thanks to the first-child exemption are one page longer. Golden `an_avoid_row_that_does_not_fit_in_a_nested_table_is_never_lost` (fails without (4): text at y = 760.8pt, below the bottom margin).

Against Chrome (letter, 12mm, 880px filler, 3-cell row with a 6-line cell, then a normal row): Chrome page 1 = A line1-4 + "B single" + "C single", page 2 = A line5-6 and the next row; htmlpdf before: B and C and A line5 on page 2 below the remainder, A line6 missing; now the same as Chrome, with the tall cell first, last or an empty sibling. Known difference: the continuation fragment repeats the cell's top padding (Chrome does not). A row inside a table with a repeated header that does not fit page 1 as a whole still moves to page 2 (not changed). Test: golden `a_row_that_straddles_the_page_end_keeps_its_cells_together` (fails on the previous code: "A line6 on page 2"). Remove (2) and (3) when upstream fragments table rows; `blitz-dom.diff` is unchanged by these three changes, `fulgur-blitz.diff` is regenerated as described above.

## blitz-dom: a trailing `<br>` does not start a line

Added 2026-12-13 (`layout/construct.rs`, `build_inline_layout_into`). Blitz turns every `<br>` into a "\n" in the Parley text, and Parley gives text that ends in a newline an empty last line, so `a<br>` was two lines (a browser: one; `a<br><br>`: two). Every address cell of the real-world invoices ends in `<br>`, so each row was a line too tall (12px) and documents ran onto extra pages. `trailing_br_id` finds the `<br>` that is the last content of the inline context (white space after it ignored, elements and pseudo-elements followed, something must come before it) and that one `<br>` is not pushed (a thread-local holds its node id while the context is built). A block that holds only a `<br>` still builds "\n" (two lines; Chrome one: not changed, an empty text would give no line at all). Chrome (line-height 20px, `aaa<br>bbb<br>` then `ccc`): 20px between baselines, as now; before 40px. Test: golden `a_trailing_br_does_not_add_an_empty_line` (fails without the change: b to c 40px). Remove it when upstream Blitz drops a trailing break.

## blitz-dom: `text-transform`

Added 2026-12-13 (`layout/construct.rs`). Stylo computes `text-transform` but Blitz pushed the raw text to Parley, so `text-transform: uppercase` (the real-world `tr style="text-transform:uppercase"`, section headers) drew and extracted the source case. The text node arm of `build_inline_layout_recursive` now reads the inherited `text_transform` of the containing element and pushes `to_uppercase()`, `to_lowercase()` or `capitalize_words()` (first letter of each word, a word starts after anything that is not a letter, digit or apostrophe): the shaped glyphs and the PDF text layer hold the transformed text, like Chrome ("straße" becomes "STRASSE", "pre-emergent" "Pre-Emergent"). `full-width` / `full-size-kana` are not applied. Test: golden `text_transform_changes_the_text_that_is_drawn_and_extracted` (fails without the change: source case), checked against Chrome's `pdftotext`. Changes `benchmarks/fixtures/dashboard.html` (uppercase labels) to match Chrome. Remove it when upstream Blitz applies `text-transform`.

## blitz-dom: an inline-block sits on its own baseline

Added 2026-12-13 (`layout/inline.rs`). `compute_inline_layout` gave Parley every inline box with its whole margin-box height, which Parley puts above the baseline. fulgur-blitz then paints the box shifted down to its own baseline (CSS 2.1 10.8.1: the baseline of an inline-block is that of its last line box, `inline_box_baseline_offset_from_drawables`), so the line was too tall above and too short below: a badge `display: inline-block; padding: 10px 12px; margin-bottom: 10px` hung 12px over the next block (the BILLING TYPE / SIGNATURE & TERMS / SERVICE DESCRIPTIONS badges of the previews). Now, for a box with line boxes of its own and visible overflow, Parley gets only the part above the baseline (`border-top + padding-top + margin-top + baseline`), the real size is kept for the node's layout, and the part below the baseline that the last line has no room for (box bottom minus line bottom) is added to the block height (`extra_below`). Lines other than the last are not pushed down by it (a box with a tall bottom margin in the middle of a paragraph still overlaps the next line; not changed). Chrome (16px DejaVu Sans, `padding: 10px 12px; line-height: 1.4`), badge text to the next block's text: plain 23.25pt, `margin-top: 20px` 24.0, `margin-bottom: 20px` 38.25, `margin: 20px 0 10px; vertical-align: middle` 31.5; htmlpdf now 23.25 / 23.25 / 39.0 / 30.75 (before 11.25 / 11.25 / 11.25 / 11.25); the whole badge stack is offset 2-3pt lower than Chrome's. Test: golden `an_inline_block_badge_makes_room_for_its_margin_box`. Remove it when upstream gives Parley inline boxes a baseline.

## blitz-dom: children of a row group outside a table stack in one cell

Added 2026-12-13 (`layout/damage.rs`, `flush_styles_to_layout`). Stylo / Taffy have no layout for `display: table-row-group` (and header / footer group) outside a real table builder: `stylo_taffy` falls back to `Display::DEFAULT`, which laid the children out as a row of columns. The real-world package cards (`.final-package-inner-3 { display: table-row-group }` in a `table-cell`, holding a header block and a content block) had the "Good" header beside the list and the list squeezed. CSS 2.1 17.2.1 wraps the consecutive children of a row group that are not rows in ONE anonymous row and cell, i.e. they stack like blocks. The taffy style of those three displays is now `Display::Block`; `build_table_context` reads real rows and groups from the stylo style (`collect_table_cells`), so real tables are unchanged (all table golden tests and the 2114 lib tests pass). Not done: a `display: table-row` outside a table (its cells still stack, CSS would put them side by side). Chrome: header above the content, both at the cell's left edge; htmlpdf now identical (`table-rowgroup-anon.html`). Test: golden `children_of_a_table_row_group_outside_a_table_stack_in_one_cell` (fails without it: header and content 76px apart in x). Remove it when upstream Blitz builds anonymous table boxes.

## htmlpdf: Helvetica / Arial use Liberation Sans

Added 2026-12-13 (`rust/src/css.rs`, `rust/src/fonts.rs`, not a vendored crate). Documents written for wkhtmltopdf set `font-family: Helvetica, Verdana, Arial, sans-serif`; with no system fonts these fell to the embedded DejaVu Sans, 12% wider than Helvetica / Arial ("office.greenway@example.com" at 13px: 153pt against 136pt), so every line wrapped differently and the real-world documents were longer. `rewrite_font_families` now replaces the named families `Helvetica`, `Arial`, `Helvetica Neue`, `Arimo` and `Liberation Sans` by `"Liberation Sans"` (also the last token of a `font` shorthand) and `fonts::register` adds the four Liberation Sans faces when the final HTML names it. The generic `sans-serif` keeps meaning DejaVu Sans, so a document that never names Helvetica or Arial is unchanged. **Licence:** Liberation Fonts 2.1.5 (upstream release, not the Debian 1.07 package, which is GPLv2 with a font exception) are under the SIL OFL 1.1, which allows embedding unmodified in software under another licence (MIT here) as long as the fonts are not sold alone and the licence and notice travel with them: `assets/fonts/liberation/LICENSE-Liberation.txt`, `THIRD_PARTY_NOTICES.md`, the Docker image's `/licenses/`. The PDFs embed subsets, which the OFL explicitly frees. **Size:** four faces, 1,650,000 bytes of TTF; the static binary 21.44 MB -> 23.1 MB (see the CHANGELOG). Tests: unit `css::tests::helvetica_and_arial_become_liberation_sans_but_sans_serif_stays_dejavu`, golden `helvetica_and_arial_use_liberation_sans_with_helvetica_metrics`.

## blitz-dom: table width in a padded container, `max-width` on cells, fixed-layout surplus

Added 2026-12-13 (`layout/table.rs`). Three things made the real-world tables differ from wkhtmltopdf and Chrome; Chrome numbers from `getBoundingClientRect`.

1. **`width: 100%` of a table was relative to the container's border box.** Taffy's block layout hands `compute_table_layout` `parent_size` = the container's border box, while the definite `available_space` is its content box. The Bootstrap `.container` has `padding: 0 15px` and `box-sizing: border-box`: every `width="100%"` table was 725px wide in a 695px content box, 30px past the right edge (header bars, item tables, the estimate bars). The percentage basis is now the definite available width when it is smaller than `parent_size`. Chrome (container 725px, padding 15px): table x = 15, width 695; htmlpdf the same (was 725).
2. **`max-width` on a table cell.** `.notes-column { max-width: 50% }` on a `width: 50%` cell: as a grid item the cell was capped at 50% of its own column (173px instead of 347px). Table cells ignore `max-width` in browsers (undefined in CSS 2.1), so `collect_table_cells` now clears it. Chrome: cells 243.3 / 104.2 / 347.5 (35% / 15% / 50% of 695); htmlpdf 243 / 105 / 347.
3. **`table-layout: fixed` surplus.** `fixed_columns` left the surplus of columns that ask for less than the table unassigned: the preview's `ESTIMATE #` bar is `td:first-child { width: 40% }` and `td:last-child { width: 40% }` of a 100% table, so the green `tr` bar covered 80% of the width. The surplus now goes to the fixed (px) columns in proportion to their width, percentages keep their share, and with only percentages it is shared in proportion (Chrome, 800px table: 40% + 40% is 400 + 400; 30% + 100px is 240 + 560; 200px + 100px + auto is 200 / 100 / 500; 20% + 50px + 50px is 160 / 320 / 320; htmlpdf identical).

Tests: golden `a_full_width_table_fills_the_content_box_of_a_padded_container_and_cells_ignore_max_width` (fails without 1 and 2: 254 / 109 / 181) and `a_fixed_layout_table_shares_the_surplus_like_chrome` (fails without 3: 320 / 320). Remove them when upstream Blitz sizes tables by the CSS algorithm.

## fulgur-blitz: `!important` after a break value

Added 2026-12-13 (`column_css.rs`). cssparser hands `parse_value` the tokens up to the `;` with `!important` still in them, and the break parsers used `parse_entirely`, so `page-break-inside: avoid !important` (and `page-break-before` / `-after`, `break-*`, `page`) failed the exhaustion check and was silently dropped. The real-world previews write every rule that way (`.service-description-item { page-break-inside: avoid !important }`): the service descriptions were never kept whole, an item on the page break was cut at its title (the "Winterizer" item sat on the separator line of the item above, 15px of padding, border and margin lost where the cut item ended). `parse_entirely_with_important` accepts a trailing `!important`. Chrome: item boxes 49px tall, 57px apart, an item that does not fit moves whole to the next page; htmlpdf now identical. Tests: unit `important_after_a_break_value_does_not_drop_the_declaration`, golden `items_after_a_page_break_keep_their_padding_border_and_margin` (fails without it: the first item on page 2 starts at y = 34). Remove it when upstream parses declarations with `parse_important`.

## blitz-dom: a narrow `float` shim

Added 2026-12-13 (`layout/construct.rs` `float_row_of` / `apply_float_row`, `layout/damage.rs` `flush_styles_to_layout`, `layout/mod.rs` `compute_float_row_layout`, flags in `node/node.rs`). Blitz 0.2.4 (Taffy 0.9.2, `stylo_taffy` 0.2.0) has no float layout: Stylo computes `float` and blockifies the box, so a floated `<span>` was a plain block. In the real-world previews that put every price under its service name (`<td>Fertilizer <span style="float:right">$671.00</span></td>`, 4 per package card, 99 spans in `preview_single_large` / `preview_bulk_*`) and every Good / Better / Best title under its checkbox (`input.package-checkbox { float: left }` next to `span { display: block; overflow: hidden }`). No upstream issue is known (searched DioxusLabs/blitz for "float").

**What it does.** A block container (`display: block | flow-root | table-cell`, not a list item, an element) whose children are `float: left | right` boxes plus in-flow content on one line is laid out as a flex row (`align-items: flex-start`, `flex-wrap: nowrap`): the left floats in source order, then the in-flow content, then the right floats in reverse source order (the first one in the source is outermost, as in CSS). The in-flow content is either all the inline children (text, `<span>`, inline-block, `<br>` after the floats), wrapped in one anonymous block as in the normal construction, or exactly one block that establishes its own formatting context (`overflow` other than `visible`, `display: flow-root`: the title next to the checkbox). That item has `flex: 1 1 auto`, so it takes the width the floats leave; floats have `flex: 0 0 auto` (shrink-wrapped, or their `width`). With right floats and no content an empty anonymous block fills the gap so they still end at the right edge. The row takes the height of its tallest item (right for a cell and for a header whose floated box is not taller than its text; see below). A floated checkbox / radio is a border box (`width: 20px` is 20px, as in Chrome / WebKit; Blitz's `input { border: 1px; padding: 2px }` made it 26px and pushed the title 6px right). `compute_float_row_layout` also gives the row the available width when it is laid out as a root: fulgur lays `position: fixed` boxes out with `taffy::compute_root_layout`, where a block fills the width and a flex container shrinks to its content (the `report-50-fixed` header: the border was 40% wide and the right text sat beside the title). The flags (`IS_FLOAT_ROW`, `FLOAT_ROW_FLOAT`, `FLOAT_ROW_FILL`) are set in the construction pass and read in `flush_styles_to_layout`; a node without them is untouched, and a document without a floated child goes through none of the new code except one scan of each block's children for a computed `float` other than `none`.

**What it does not do (these keep the old layout, floats as blocks one under the other).** `clear` on any child; `::before` / `::after` boxes on the container (Bootstrap `.clearfix`, `.row`); `float: inline-start | inline-end`; in-flow content that is several blocks, a mix of blocks and text, or a block that does not establish its own context (its box would run under the float); an absolutely positioned sibling; a `<br>` before a float (the float would sit on the second line); `display: contents` children. And a row that does not fit its width (the floats CSS would wrap onto a second line): `compute_float_row_layout` runs the flex row first and, when the content is wider than the box, lays the container out as blocks (right floats back in source order). Not covered either: text that wraps around a float over several lines (the in-flow item is as wide as the room beside the floats on every line, where CSS gives the lines below the float the full width), a float taller than the line it sits on pushing the next block (CSS lets it overhang a non-BFC container; the row grows to contain it, as a table cell does), a float that is placed on a later line because the text before it wrapped (Chrome puts `Long name <span float:right>$5</span>` on the line the span follows, the last one; WebKit / wkhtmltopdf and this shim on the first), rows of floats that wrap, floats in an inline formatting context nested deeper than a direct child.

**Chrome** (getBoundingClientRect, 12px Arial, 300px table): price span right edge 300, top 4 (cell padding-top), cell 22.5px tall; header (`padding 12`, checkbox `margin: 2px 8px 0 4px`, 20x20): checkbox x 16 y 60, title x 44 y 58 height 22.39, header 46.39 tall; `mid text <float:left 30px> more <float:right>R1</float:right><float:right>R2` : L x 0, text starts at 30, R1 right edge 300, R2 right edge 284.02 (touches R1). htmlpdf: price right edge 224.5pt (299.3px), same line as the name; title x 37.5pt (50px) with Blitz's 26px checkbox before the border-box rule, 33pt (44px) after; R1 / R2 right edges 224.5 / 212.5pt, text starts at 30pt (40px float).

Tests: golden `a_float_right_price_sits_on_the_line_of_the_name_at_the_right_edge`, `a_float_left_box_has_its_block_neighbour_on_its_right`, `left_and_right_floats_and_the_text_between_them_share_a_line`, `a_position_fixed_header_with_a_float_right_text_spans_the_page` (all fail on the unshimmed crate: price baseline 21.75pt vs the name's 11.25, title x 9 vs 33pt, the floats on four different lines, the fixed header's right text at x 0 instead of 366pt) and `floats_that_do_not_fit_one_row_or_that_clear_stay_stacked` (passes before and after: the old layout is kept). Checked against the shim switched off with the same binary: of the 17 fixtures of `benchmarks/fixtures` and `rust/tests/fixtures` only `report-50-fixed` changes (its header), and of the 152 real-world documents only the 5 `preview_*` ones with package cards; the other 147 PDFs are byte-identical. `float_row_of` is the one place to read the conditions. Remove the shim when upstream Blitz (Taffy 0.15 has floats) lays floats out.

## blitz-dom: a row group outside a table has no margin, border or padding

Added 2026-12-13 (`layout/damage.rs`, `flush_styles_to_layout`, next to the row-group-as-block rule). Making a `display: table-row-group` outside a table a block (see above) also applied its box model, but CSS 2.1 17.5.1 gives a row group none and Chrome, which wraps it in an anonymous table, ignores all three. The real-world cards write `.final-package-inner-3 { display: table-row-group; padding: 25px 25px 35px 25px }` inside a `display: table-cell`: the content was 25px too far in on every side, so names wrapped earlier than in wkhtmltopdf and `Broadleaf Weed Control` touched its `$549.00`. Chrome (getBoundingClientRect, row group with `padding: 25px; border: 3px solid red; margin: 7px` in a 300px table with 4px spacing): the group is as wide as the cell and starts at its top-left corner (x 9 y 1 w 52.77 in a repro with a 1px cell border), the first child 12px from it, nothing offset by 25 / 3 / 7. The block-ified group now gets zero padding, border and margin in its Taffy style; real tables are untouched (the table builder reads the stylo styles, not this one). Effect on the real-world previews: card content as wide as in wkhtmltopdf, page counts of the preview documents 2-4 pages under wkhtmltopdf's (preview_single_large 2 against 3: wkhtmltopdf puts one last service description alone on page 3). Test: golden `a_row_group_outside_a_table_ignores_its_padding_border_and_margin` (fails before: text at x 38.25pt instead of 12). No fixture changes (17 fixtures identical to the run before), 147 of 152 real-world PDFs unchanged. Not checked: how a border on a row group is painted (the cards have none).

## fulgur-blitz: `collapse_adjacent_breaks`

Added 2026-12-13 (`column_css.rs`, `pagination_layout.rs`; opt-in, default behaviour unchanged). The real-world estimate HTMLs have an empty `<div class="page-break-pdf">` with `page-break-before: always` and `page-break-after: always`; Chrome and the fragmenter give it a blank page (break before opens page N+1, break after opens page N+2), wkhtmltopdf collapses both into one (estimate_bulk_290: 650 pages against 320). With the option on, the zero-height branches of `fragment_pagination_root` and of `fragment_block_subtree_inner` skip a `break-after: page` when the cursor is at the top of the page (`cursor_y <= page_start_y`, `page_index > 0`): nothing was placed since the previous forced break (or page start), so the break would only add a blank page. A run of empty breaking blocks collapses to one; a break with content in between is kept. Non-empty blocks are not affected (their break-before already collapses on a fresh page). **Plumbing:** `column_css.rs` parses a marker declaration `-htmlpdf-collapse-adjacent-breaks: 1` into `ColumnStyleProps::collapse_adjacent_breaks`; the CLI injects `<style>html{-htmlpdf-collapse-adjacent-breaks:1}</style>` (before `</head>`) when the option is on, and the paginator reads it from the root element's entry of the side table, so no Config field is threaded through fulgur. Tests: golden `collapse_adjacent_breaks_*` (body level and nested; off keeps the blank page, on collapses, content in between is kept), unit `render::tests::collapse_marker_never_precedes_the_doctype`, `options::tests::collapse_adjacent_breaks`. Remove it if upstream grows the same switch.

### Trailing page

With the option on, `fragment_pagination_root` ends with `drop_trailing_empty_page`: when the last page holds only zero-height fragments (the `page-break-pdf` div at the end of the document, whose break-before opened it), they move to the previous page, so the page count (`implied_page_count`) drops by one. Chrome prints that page (checked: `<p>x</p><div style="page-break-before:always;page-break-after:always">` at the end gives 2 pages), wkhtmltopdf does not, so it is part of the option and not a default. Test: golden `collapse_adjacent_breaks_drops_the_empty_page_a_trailing_break_opens`.

## htmlpdf: quirks-mode tables

Added 2026-12-13 (`rust/src/render.rs`, `main.rs`; not a vendored crate). Blitz always runs Stylo in no-quirks mode. A document without a doctype (every real-world estimate; Bootstrap pages written for wkhtmltopdf) is in quirks mode in browsers, where `table` does not inherit its text properties (HTML spec, "quirks mode" rendering rules: `table { font-weight: initial; font-style: initial; font-variant: initial; font-size: initial; line-height: initial; white-space: initial; text-align: initial }`). With `body { line-height: 1.428571429 }` the rows of a table are 18.6px tall for 13px text in no-quirks mode and 15px in Chrome / wkhtmltopdf. `render::is_quirks_mode` (no `<!doctype` before the first tag) adds `:where(table){...}` (zero specificity: any rule of the document wins) to the asset bundle. Chrome (real-world estimate, letter, 12mm): text lines 11.25pt apart in the Bill-to and terms tables; htmlpdf without the rule 13.7pt and 15pt; in estimate_bulk_029 the last "E-mail:" line of several estimates spilled onto an extra page (65 pages, 58 with the rule). Known gap: only the `table` rules of the quirks sheet are applied (not `color` inheritance or the `body` height quirks). Tests: unit `render::tests::quirks_mode_is_a_missing_doctype`, golden `tables_of_a_document_without_a_doctype_do_not_inherit_the_line_height` (fails without it: the rows keep the inherited line height).

## fulgur-blitz / blitz-dom: one layout for collapsed tables and backgrounds

Added 2026-12-13 (`blitz_adapter::resolve`, blitz-dom `mutator.rs`, `stylo.rs`). `resolve` laid the document out, rewrote the cells of `border-collapse: collapse` tables and the row / column backgrounds (`table_collapse::apply`, `table_background::apply`, which read computed styles and the DOM only), and laid it out again: the second pass repeated style, construct, deferred construction, flush and layout (about 40% of the 2 s of estimate_bulk_290). Now only the styles are resolved before the rewrite and the document is laid out once. Two things made this safe: `DocumentMutator::set_attribute` on `style` asks Stylo for `RESTYLE_STYLE_ATTRIBUTE` on the element only (it asked for the whole subtree of the element and of its parent, which for table cells meant the whole document), and `:checked` reads the `checked` attribute of a checkbox / radio until layout construction stores the state (the old second pass was what made a checked radio look checked in documents with tables). Checked on the 152 real-world documents: byte-identical PDFs against the previous binary. Minimum wall time of estimate_bulk_290: 2.10 s before, 1.80 s after. Remove when upstream Blitz lays tables out in one pass.
