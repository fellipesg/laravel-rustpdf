# Patches

`fulgur-blitz/` carries five fixes, all in `src/`: margin-box default alignment, per-side border colours, `border-collapse: collapse`, `counter(page)` / `counter(pages)` in `position: fixed` blocks and ligature text extraction. `fulgur-blitz.diff` is the combined change.

`blitz-dom/` is a second vendored crate (added 2026-12-12): the crates.io `blitz-dom` 0.2.4 with `border-spacing` mapped to the table grid gap and `rowspan` implemented. Its diff is `blitz-dom.diff`; see the last two sections.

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

Remove the patch when upgrading fulgur to a release that fixes all five issues: delete the `[patch.crates-io]`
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
