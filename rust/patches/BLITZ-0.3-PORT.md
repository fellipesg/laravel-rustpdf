# Port to Blitz 0.3 (blitz-dom 0.3.0-beta.7): plan and status

Branch `blitz-0.3`. Written on 2026-12-14 (Phase 0), updated as the port progressed.

## Phase 0: version check (crates.io, 2026-12-14)

| crate | newest | newest stable | what blitz-dom 0.3.0-beta.7 needs |
|---|---|---|---|
| blitz-dom | 0.3.0-beta.7 (2026-12-09) | 0.2.4 | - |
| blitz-traits / blitz-html / blitz-paint | 0.3.0-beta.7 | 0.2.x | `=0.3.0-beta.7` |
| stylo_taffy | 0.3.0-beta.7 | - | `=0.3.0-beta.7` |
| stylo | 0.26.0 (published today) | 0.26.0 | `^0.25.0` |
| taffy | 0.16.1 | 0.16.1 | `^0.16.1` |
| parley | 0.14.0 | 0.14.0 | `^0.14` |
| cssparser | 0.38 | - | `^0.38` |
| fulgur / fulgur-core / fulgur-blitz | 0.41.0 (2026-11-01) | 0.41.0 | fulgur-blitz 0.41.0 depends on blitz 0.2, stylo 0.8, taffy 0.9, parley 0.6 |

**Target: blitz-dom / blitz-html / blitz-traits / stylo_taffy `0.3.0-beta.7`, stylo 0.25, taffy 0.16.1, parley 0.14.**
It is a **beta** (there is no stable 0.3 and no newer fulgur). It is the only Blitz line with the `floats`
feature (`taffy/float_layout`, `stylo_taffy/floats`). License: `MIT OR Apache-2.0` (compatible with MIT
distribution; the same as 0.2.4). MSRV 1.96, edition 2024; `rust:1-trixie` / `rust:1-alpine` are 1.100.

Only `fulgur-blitz` talks to Blitz. `fulgur` 0.41.0 and `fulgur-core` 0.41.0 do not depend on any Blitz crate, so
they stay unpatched on crates.io; `fulgur-blitz` (already vendored in `patches/fulgur-blitz`) is ported in place
and `blitz-dom` (vendored) is replaced by the 0.3.0-beta.7 source. `blitz-html`, `blitz-traits`, `stylo_taffy`
come from crates.io unpatched. Nothing huge needs vendoring (blitz-dom beta.7 is 1.5 MB, fulgur-blitz 3.3 MB).

## What breaks in fulgur-blitz (API changes)

- `NodeId` is a versioned `u64` newtype (`blitz_traits::NodeId`), not `usize`; `doc.nodes` is a `NodeTree`, `get_node(NodeId)`.
  `fulgur-blitz` used `usize` for node ids everywhere (about 290 declarations): `drawables::NodeId` is now `blitz_dom::NodeId`.
  `taffy::NodeId` is converted with `blitz_dom::taffy_node_id` / `dom_node_id`.
- `Node.final_layout`, `unrounded_layout`, `cache`, `before`, `after` are methods (`final_layout()`, `final_layout_mut()`, ...).
- `BaseDocument` no longer implements the Taffy traits. `blitz_dom::LayoutPassState` (public, "so that embedders can drive
  Taffy over a Blitz document") does; `FulgurLayoutTree` (multicol) and `PaginationLayoutTree` now hold a `LayoutPassState`.
  Taffy 0.16 also needs `LayoutContainingBlock` / `RoundTree::is_out_of_flow` etc., which `LayoutPassState` provides.
- cssparser 0.38: `Parser<'i>` (one lifetime), `ParseError<E>` (no lifetime), `ParserInput` removed, `new_error` ->
  `ParseError::from_basic_kind`, `AtRuleInvalid` is a unit variant.
- Style getters (`clone_*`) are on `blitz_dom::CopyStyleGetters`; `VerticalAlign`, `ComputedUrl` moved in stylo 0.25.
- Network: `NetProvider` is not generic, `NetHandler::bytes(self: Box<Self>, url, bytes)`, no `SharedCallback` / `BoxedHandler`;
  `Resource::Css(DocumentStyleSheet)` has no node id; stylesheets are applied by the document itself (no
  `drain_pending_resources` / `load_resource` loop). `<link media>` is handled by blitz-dom natively.
- `doc.resolve(0.0)` and parley 0.14 (`cluster_range`, text layout API), skrifa 0.50.

## Our patches: final status against beta.7

Evidence: `scripts/rust.sh test` (unit 73, cli 28, golden 77: all pass), the guard (0 characters lost against v0.3.0 and
wkhtmltopdf on the 152 real-world documents and the 15 fixtures, `collapse_adjacent_breaks` off and on), page counts equal to
v0.3.0 for every real-world case. `patches/README.md` has the details of each item.

| patch | status |
|---|---|
| blitz-dom `border-spacing` | dropped: upstream |
| blitz-dom `rowspan` | upstream, plus two small re-applied bits (clamp to the row group / `rowspan="0"`; `height` of a `rowspan` cell is a minimum) |
| blitz-dom table column widths, table width in a padded container, `max-width` on cells, fixed-layout surplus | **re-applied** (ported into `layout/table.rs`, plus the cell `min-width` floor found by the guard) |
| blitz-dom collapsed borders | **new small patch**: Blitz 0.3 lays `border-collapse: collapse` out with gutters; fulgur-blitz's own resolution needs the plain box model |
| blitz-dom trailing `<br>` | **re-applied** |
| blitz-dom `text-transform` | dropped: upstream |
| blitz-dom inline-block baseline | dropped: upstream (Parley baselines); fulgur-blitz shifts the box by its `margin-top` only |
| blitz-dom row group outside a table | **moved to fulgur-blitz** (`blockify_orphan_row_groups`) |
| blitz-dom float shim | **dropped**: real floats (`floats` feature); fulgur-blitz draws them; shim tests rewritten from Chrome numbers, 7 new float tests |
| blitz-dom `:checked` fallback | dropped: upstream (verified: `input:checked + span` matches) |
| blitz-dom text node `layout_data()` panic | **new small patch** (text nodes read as the default layout) |
| fulgur-blitz: all 0.2-line fixes | **kept**, ported |
| fulgur-blitz: footer closing reservation, float drawing, orphan row groups, svg re-parse + fonts, net layer by URL, refused stylesheet fetches answered, short paragraph moved whole at a page end | **new / changed in the port** |
| htmlpdf-side (quirks tables, Liberation Sans, `data:` image sizes) | unchanged; plus `box-sizing: border-box` for check boxes / radios |

fulgur-blitz APIs that broke (all handled): `NodeId` newtype (about 290 declarations), `Node` layout fields -> methods, Taffy
traits on `LayoutPassState` (+ `LayoutContainingBlock`, hoisted children, `CacheTree` with `LayoutInput`), cssparser 0.38,
stylo getters (`slow_clone_*`, `vertical-align` longhands, `ListStyleType`, `content: attr()`), Parley 0.14 (`set_alignment`,
`Run::index`, line metrics names), `NetProvider` / `NetHandler`, `Resource` without node ids, `resolve_at_time_origin`, usvg 0.51 inside
Blitz vs 0.45 in krilla-svg, fontconfig (no `system-fonts` / `parley/system` for the static musl build).

## Known regressions against v0.3.0

- A float that sits across a page end goes to the next page with the line it is anchored to and the lines beside it
  (Chrome keeps the lines that follow the float on the previous page; here they follow it). Nothing is lost.
- html5ever parse errors are no longer printed by the engine (the `engine` warning for misnested markup is gone).
- The `invoice` fixture: the float-right totals box sits about 28px lower than Chrome's (v0.3.0 stacked it under the notes).
- Binary: 27.0 MB static musl aarch64 against 23.0 MB (Blitz 0.3 brings `icu_casemap`, `usvg` 0.51, `woff` support).

## Phases

1. Compiles (CLI, tests, fulgur-blitz lib): done.
2. `scripts/rust.sh test` passes: done (golden expectations changed only where the new output matches Chrome better: the
   `tfoot` before the `tbody`, the `@font-face` alias, the quirks-table line-height probe, the `engine` parse-error probe).
3. Parity: done (see the CHANGELOG entry for the numbers).
4. General floats: done.
5. Docs: done.
