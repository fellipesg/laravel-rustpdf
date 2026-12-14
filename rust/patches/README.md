# Patches

htmlpdf renders with fulgur 0.41, whose `fulgur-blitz` backend sits on **Blitz 0.3.0-beta.7** (`blitz-dom`, `blitz-html`, `blitz-traits`, `stylo_taffy`; Stylo 0.25, Taffy 0.16.1, Parley 0.14). fulgur 0.41 itself targets Blitz 0.2, so `fulgur-blitz` is vendored and ported here; there is no newer fulgur. `blitz-dom` is vendored too (small changes). `fulgur` and `fulgur-core` (no Blitz dependency) come unpatched from crates.io. `Cargo.toml` selects both vendored crates in `[patch.crates-io]`.

| crate | source | change |
| --- | --- | --- |
| `patches/blitz-dom/` | crates.io `blitz-dom 0.3.0-beta.7` (MIT OR Apache-2.0) | `blitz-dom.diff`: five small changes to `src/` (below) |
| `patches/fulgur-blitz/` | crates.io `fulgur-blitz 0.41.0` (MIT OR Apache-2.0) | `fulgur-blitz.diff`: `Cargo.toml` + `src/`; a port to Blitz 0.3 plus fixes |

Both diffs apply to the pristine crates with `patch -p1` (checked with `diff -r` against the vendored trees). To regenerate after editing, copy the pristine crates next to the edited ones and run `diff -ruN` over `src` (and `Cargo.toml` for fulgur-blitz).

Beta caveat: Blitz 0.3 is a pre-release (`0.3.0-beta.7`, 2026-12-09); there is no stable 0.3. The version is pinned exactly in the vendored `Cargo.toml` files.

## Re-porting to another Blitz release

- Only `fulgur-blitz` talks to Blitz. `fulgur` and `fulgur-core` 0.41.0 have no Blitz dependency and come unpatched from crates.io; `blitz-html`, `blitz-traits`, `stylo_taffy` and `blitz-paint` come unpatched too. `blitz-dom` and `fulgur-blitz` are vendored here.
- The versions must match what `blitz-dom` asks for: `blitz-traits`, `blitz-html`, `stylo_taffy` pinned to `=0.3.0-beta.7`, `stylo ^0.25`, `taffy ^0.16.1`, `parley ^0.14`, `cssparser ^0.38`. MSRV 1.96, edition 2024. Licence of everything vendored: `MIT OR Apache-2.0`.
- Blitz 0.3 is the only line with the `floats` feature (`taffy/float_layout`, `stylo_taffy/floats`); it is enabled in the vendored `Cargo.toml`.
- Order of work: vendor the new pristine `blitz-dom`, re-apply `blitz-dom.diff` (five small changes, below), port `fulgur-blitz` until it compiles (the API list under "fulgur-blitz 0.41.0 ported to Blitz 0.3" is what broke last time), run `scripts/rust.sh test` (golden expectations should change only where the new output matches Chrome better), then regenerate both diffs as described at the top.
- Cost of the 0.3 port: the static musl binary grew from 23.0 MB to 27.0 MB (`icu_casemap`, `usvg` 0.51, `woff`).

## Status of every patch of the 0.2 line against Blitz 0.3

| 0.2 patch | status on Blitz 0.3 |
| --- | --- |
| blitz-dom: `border-spacing` | **upstream** (`border-collapse: separate` adds the spacing between and around cells) |
| blitz-dom: `rowspan` | **mostly upstream** (occupied-slot placement). Re-applied: a `rowspan` stops at the end of its row group and `rowspan="0"` runs to it; the `height` of a `rowspan` cell is a minimum (so it stretches over the rows it spans) |
| blitz-dom: table column widths (percentages, min-content, table width, `table-layout: fixed`) | **re-applied** (`layout/table.rs`: `compute_table_layout`, called from `layout/mod.rs`); upstream sizes only `auto` / fixed tracks |
| blitz-dom: table width in a padded container, `max-width` on cells, fixed-layout surplus | **re-applied** (same function) |
| blitz-dom: trailing `<br>` does not start a line | **re-applied** (`layout/inline/build.rs`) |
| blitz-dom: `text-transform` | **upstream** (Parley case transform, `text-transform-icu` feature) |
| blitz-dom: inline-block on its own baseline | **upstream** (Parley gets `InlineBox::baseline`). fulgur-blitz stops shifting the box by `height - baseline` and shifts it by its `margin-top` instead |
| blitz-dom: children of a row group outside a table stack in one cell; no margin / border / padding | **moved to fulgur-blitz** (`table_background::blockify_orphan_row_groups`: the box becomes a plain block) |
| blitz-dom: narrow `float` shim | **dropped**: real float layout (`floats` feature of blitz-dom / taffy). fulgur-blitz draws the floats (below) |
| blitz-dom: `:checked` fallback | **upstream** (`:checked` follows the `checked` attribute; checked with `input:checked + span`) |
| blitz-dom: narrowed restyle of a `style` attribute edit; fulgur-blitz: one layout for collapsed tables and backgrounds | the one-layout `resolve` (`resolve_stylist`, cell rewrite, one layout) is **kept** in fulgur-blitz; the blitz-dom mutator change was **not re-applied** and no slowdown shows |
| fulgur-blitz: everything of the 0.2 line (margin-box alignment, per-side border colours, `border-collapse`, `counter(page)` in fixed blocks, ligature text extraction, repeated `tfoot`, row / group / column backgrounds, running elements, `page-break-inside: avoid` rows, inline-block at the page end, straddling rows, `!important` breaks, `collapse_adjacent_breaks`) | **all kept**, ported to the new APIs |
| htmlpdf-side (quirks-mode tables, Helvetica / Arial -> Liberation Sans, `data:` image sizes) | unchanged, in `rust/src` (plus a `box-sizing: border-box` rule for check boxes and radios, as in Chrome's UA sheet) |

## blitz-dom 0.3.0-beta.7: what is changed (`blitz-dom.diff`)

1. **`node/node.rs`**: `Node::layout_data()` returned a panic for text and comment nodes; it returns the shared default instead (fulgur-blitz reads `final_layout()` of text nodes).
2. **`layout/table.rs`, collapsed borders**: Blitz 0.3 lays `border-collapse: collapse` out as gutters between cells with zero cell borders. fulgur-blitz's `table_collapse` resolves collapsed borders itself (half of the winning width in each cell's own border, no gap), so the table keeps Taffy's plain box model: no gutters, cells keep their borders.
3. **`layout/table.rs`, `rowspan`**: `ColumnCursor::group_end` clamps `rowspan` to the row group and makes `rowspan="0"` run to its end; the `height` of a `rowspan > 1` cell becomes `min-height`.
4. **`layout/table.rs` + `layout/mod.rs`, column widths**: `TableContext` records what each column asks for (`ColumnSpec`: `Auto`, `Fixed` = width + padding + border for `content-box`, `Percent`), taken from every row (the first one only with `table-layout: fixed`); `compute_table_layout` measures every cell at min- and max-content, picks the widths (`distribute_columns`: every column gets its min-content width, percentage and fixed columns get what they ask for first, auto columns grow towards max-content, the surplus goes to auto, else percentage, else fixed columns), and gives the grid fixed tracks. The percentage basis is the definite available width when it is smaller than the border box (a `width: 100%` table in a padded `.container`), table cells ignore `max-width`, and a fixed-layout table that asks for less than its width shares the surplus like Chrome. Tests: golden `table_column_widths_follow_percentages_min_content_and_the_table_width`, `a_full_width_table_fills_the_content_box_of_a_padded_container_and_cells_ignore_max_width`, `a_fixed_layout_table_shares_the_surplus_like_chrome`.
5. **`layout/inline/build.rs`, trailing `<br>`**: `trailing_br_id` finds the `<br>` that is the last content of the inline context (white space after it ignored, something must come before it) and that one is not pushed to Parley. Test: golden `a_trailing_br_does_not_add_an_empty_line` (Chrome: 20px between baselines for `aaa<br>bbb<br>` then `ccc`).

## fulgur-blitz 0.41.0 ported to Blitz 0.3 (`fulgur-blitz.diff`)

API changes absorbed (about 800 compile errors, nearly all mechanical): `NodeId` is a versioned newtype (`drawables::NodeId = blitz_dom::NodeId`, `taffy::NodeId` through `taffy_node_id` / `dom_node_id`); `Node` layout fields are methods; the Taffy tree traits live on `blitz_dom::LayoutPassState` (public for exactly this use; the multicol and pagination wrappers hold one and implement `LayoutContainingBlock` / the hoisted-child methods by delegation); cssparser 0.38 (`Parser<'i>`, `ParseError<E>`, no `ParserInput`); `slow_clone_*` getters (stylo 0.25 has `clone_*` only for a subset); `vertical-align` is the `alignment-baseline` / `baseline-shift` longhands; `ListStyleType` is a `CounterStyle`; `content: attr()` is resolved by Stylo; Parley 0.14 (`set_alignment` before line breaking, `Run::index()`, `block_min_coord` / `block_max_coord`); the network layer (`NetProvider` is not generic, `NetHandler::bytes(url, bytes)`, no resource queue: the provider keys its per-`<link>` data by request URL and `parse_html_with_local_resources` maps it onto the `<link>` elements; `<link media>` is native, so the media rewrite is no longer applied); inline `<svg>`: Blitz 0.3 parses with usvg 0.51 while krilla-svg 0.7 draws usvg 0.45 trees, so Blitz still decides which `<svg>` renders and the drawn tree is parsed again from the same source with fulgur's sandboxed options. Attributes written by fulgur (`data-fulgur-cid`, the fixed-block page pins) live in no namespace (Stylo 0.25 matches `[attr]` selectors only there). `Cargo.toml`: `blitz-dom` with `floats`, `svg`, `woff`, `file-input`, `text-transform-icu` and without `system-fonts` / `parley/system` (the static musl binary has no fontconfig; htmlpdf scans font directories itself).

Changes beyond the port:

- **Floats are drawn.** Blitz places `float: left | right` boxes during line breaking and lays them out as regular children; fulgur-blitz converts a floated child of an inline root like an inline-block at its own position on the line it starts at (`convert/inline_root.rs`, `collect_floated_children`), and records geometry for the floats of a box with no height of its own (`pagination_layout.rs`: a container holding only floats). Chrome measurements (A5, 12px/15px Arial, `<br>` lines, x of the line starts in pt): text beside a left float 52.5 for the 3 lines next to a 60x40px image with margins, then 0; right float with right-aligned text: lines end at 172.5 then 225; `clear: both` text at the float's bottom (18.75pt under the text beside it); four 90px floats in 300px: 0 / 67.5 / 135, the fourth 15pt lower; a 100px float taller than its paragraph keeps the next block at 52.5 for 6 lines; floats in table cells (text at 49.5, price right edge 225); a price float on the line of the name (right edge 225.3 against Chrome's 225.0). Tests: golden `text_wraps_around_a_left_float...`, `text_wraps_around_a_right_float...`, `clear_moves_a_block_below_the_float`, `floats_in_a_row_wrap_to_the_next_row_when_they_do_not_fit`, `a_float_taller_than_its_paragraph_pushes_the_next_block_aside`, `floats_inside_table_cells_wrap_text_and_stay_in_their_cell`, `a_float_near_the_page_end_moves_with_its_paragraph_to_the_next_page`, and the four older price / header / checkbox tests. **Not covered:** a paragraph that holds a float is not split at a page end: it moves to the next page with its float (Chrome splits the paragraph and moves the float); floats across a page break in blocks other than that case were not measured. A container holding only floats (a `<div>` with a float `<span>` and no text, or only block floats) is drawn and matches Chrome.
- **Orphan row groups** (`display: table-row-group` / header / footer group whose parent is not a table) become `display: block; margin / padding / border: 0` before layout (`table_background.rs`), as in Chrome (CSS 2.1 17.2.1 / 17.5.1). Tests: golden `children_of_a_table_row_group_outside_a_table_stack_in_one_cell`, `a_row_group_outside_a_table_ignores_its_padding_border_and_margin`.
- **Inline-block boxes**: Parley reports the margin box on its baseline; the painter adds the box's `margin-top`. Test: golden `an_inline_block_badge_makes_room_for_its_margin_box` (badge text to next block: plain 23.25 / `margin-top: 20px` 24.0 / `margin-bottom: 20px` 38.25 / `margin: 20px 0 10px; vertical-align: middle` 31.5 in Chrome).
- **Repeated `tfoot`**: the paginator reserves, on every page that repeats a footer, the space that closes the table under its last row (`RepeatingTableHeader::closing_px`: bottom border and padding). Blitz 0.3 rows are exactly 26px (as in Chrome; 0.2 gave 26.2px), which let one more row and the footer pass the page margin in `table-collapse-pages.html`. The `tfoot` written before the `tbody` is now displayed after it and repeats (Blitz 0.2 left it in place); Chromium does the same (3 pages, 3 TOTAL).

## Differences from Blitz 0.2 that are not fixed

- Blitz 0.3 does not print html5ever parse errors, so the `engine` warning for misnested markup is gone (htmlpdf still captures whatever the engine prints on stdout).
- `@font-face { font-family: "Brand"; src: url(Pacifico.ttf) }` draws "Brand" in Pacifico, as Chrome does (0.2 fell back to DejaVu); the `font_family_mismatch` diagnostic is still reported.
- A float across a page end goes to the next page with its line (Chrome keeps the following lines on the previous page).
- `background-clip: text` and `border-area` are drawn as `border-box`.
- A paragraph with a float is not split at a page end (see above).

## Unchanged notes from the 0.2 line

The `fulgur-blitz` fixes below keep their behaviour and tests; their text lives in the git history of this file (`git log -p rust/patches/README.md` before the Blitz 0.3 port) and in the golden tests: margin-box default alignment, per-side border colours (fulgur-rs/fulgur#906), `border-collapse: collapse` (`table_collapse.rs`), `counter(page)` / `counter(pages)` in `position: fixed` blocks, ligature text extraction, the repeated `tfoot`, row / row group / column backgrounds (`table_background.rs`), running elements out of the flow, `page-break-inside: avoid` on table rows, an inline-block that does not fit at the page end, a row that straddles the page end, `!important` after a break value, `collapse_adjacent_breaks`, and the one-layout-pass `resolve`. htmlpdf-side: `data:` images without both dimensions, Helvetica / Arial -> Liberation Sans, quirks-mode tables.

## Performance changes (perf work after the Blitz 0.3 port)

- **blitz-dom `resolve.rs`**: `resolve_deferred_tasks` shapes inline layouts on rayon's threads (`parallel-construct` feature, enabled from fulgur-blitz's `Cargo.toml`) when 1000 or more are pending, else on the calling thread (`construct_sequentially`).
- **fulgur-blitz `blitz_adapter.rs`**: `parse_inner` shares each font's bytes with the bundle (`Blob::new(Arc)`, no copy) and selects `StyleThreading::Parallel` for HTML of 400 KB or more; `rewrite_marker_content_url` (and `_in_html`) return at once when there is no `::marker`.
- **fulgur-blitz `engine.rs`**: the parsed document is `mem::forget`-ed at the end of `layout_to_drawables` (the process exits right after; dropping it was ~8% of a small render). Anyone using this crate as a long-lived library would leak one document per render.
