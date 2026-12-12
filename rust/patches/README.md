# Patches

`fulgur-blitz/` carries four fixes, all in `src/`: margin-box default alignment, per-side border colours, `border-collapse: collapse` and `counter(page)` / `counter(pages)` in `position: fixed` blocks. `fulgur-blitz.diff` is the combined change.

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
is not yet marked `data-fulgur-collapsed`, builds the cell grid from the DOM (`colspan` yes, `rowspan` no, like Blitz),
and for every cell side picks the winning border among the cell, the neighbouring cell(s), the rows, the row groups and
the table (hidden, then wider, then style, then cell > row > row group > table, then the top / left one). The winner's
colour and style are written, with half its width (whole px, because Stylo snaps computed widths: the cell below or right
of a line gets the ceil half, the other the floor half, the table the matching half on its outer edges), into the `style`
attribute of the cell; rows and row groups get no border, the table `padding: 0`. A second `doc.resolve()` then gives the
box sizes of Chrome's collapsing model, and the existing border painter draws each half, so the halves meet as one line.
Because the geometry itself changed, page breaks, the repeated `thead` and the border that closes a table fragment need no
special case. Unit tests are in `table_collapse.rs`; the golden tests `collapsed_borders_are_one_line_per_shared_edge`
(positions equal to Chrome's, measured with getBoundingClientRect), `collapsed_borders_resolve_conflicts` and
`collapsed_borders_hold_across_a_page_break` are in `tests/golden.rs`. Not covered: `rowspan`, `<col>` borders, one border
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

## fulgur-blitz: per-side border colours

`fulgur-blitz` 0.41.0 paints every side of a box's border with the top border colour
([fulgur-rs/fulgur#906](https://github.com/fulgur-rs/fulgur/issues/906)). `fulgur-blitz/` is the crates.io
0.41.0 source with that fixed: `BlockStyle` gets `border_colors` (top, right, bottom, left), the border
painter uses them, and it only takes the shared-stroke shortcuts when all four colours are equal.
`Cargo.toml` selects it with `[patch.crates-io]`.

`fulgur-blitz.diff` is the change (all four fixes) against the pristine release (`src/` only). Apply it to a fresh
`fulgur-blitz-0.41.0` checkout with `patch -p1 < fulgur-blitz.diff`.

To regenerate it after editing `fulgur-blitz/src`, with the pristine source in `/tmp/orig/src`:

```bash
mkdir -p /tmp/d && cd /tmp/d && rm -rf a b && mkdir a b
cp -R /tmp/orig/src a/src && cp -R <repo>/rust/patches/fulgur-blitz/src b/src
diff -ruN a/src b/src | perl -pe 's/^((---|\+\+\+) [^\t]+)\t.*/$1/' > <repo>/rust/patches/fulgur-blitz.diff
```

Remove the patch when upgrading fulgur to a release that fixes all four issues: delete the `[patch.crates-io]`
section from `Cargo.toml`, delete `rust/patches/`, and refresh `Cargo.lock`. The regression test
`border_sides_are_stroked_in_their_own_colours` in `tests/golden.rs` then guards the behaviour on the
upstream engine.
