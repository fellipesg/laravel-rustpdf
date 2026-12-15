# Blitz: table column widths (percentages, min-content, table width, `table-layout: fixed`)

Target: DioxusLabs/blitz (blitz-dom 0.3.0-beta.7). Status: not reported. Patch: `series/blitz-dom/0005-table-column-widths.patch` (large; discuss the approach in an issue before sending a PR). Tests here: golden `table_column_widths_follow_percentages_min_content_and_the_table_width`, `a_cell_min_width_is_a_floor_of_its_column`, `a_full_width_table_fills_the_content_box_of_a_padded_container_and_cells_ignore_max_width`, `a_fixed_layout_table_shares_the_surplus_like_chrome`.

## Issue text

**Title:** Table columns are sized by Taffy's grid track sizing, so they differ from Chrome (percent widths, `width: 100%` in a padded container, `table-layout: fixed`)

Blitz lays a table out as a CSS grid. Grid track sizing cannot express the table algorithm ("each column at least its min-content width, at least its percentage, then share the rest"), so common documents come out different from Chrome:

- `<td width="30%">` / `style="width: 30%"` columns next to auto columns;
- `<table style="width: 100%">` inside a container with padding: the table is wider than the container by the padding, because the percentage basis is the parent's border box while the available width is its content box;
- `table-layout: fixed; width: 800px` with a first row of `40%` + `40%`: Chrome gives 400 + 400, the surplus has to be shared;
- `max-width` on a cell is honoured (it has no defined meaning on table cells);
- a `min-width` on a cell should be a floor of its column.

**Expected:** column widths as in Chrome for these cases (CSS 2.1 17.5.2, simplified).

## Proposed change

`compute_table_layout` records what each column asks for (`Auto`, `Fixed`, `Percent`) from the cells, measures every cell at min- and max-content, picks the widths (`distribute_columns`, `fixed_columns`) and hands the grid fixed tracks of exactly those widths. Cells that span columns widen them only when needed. This is about 400 lines in `layout/table.rs`; a smaller first PR could be only the percentage basis fix for padded containers.
