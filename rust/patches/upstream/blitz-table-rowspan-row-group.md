# Blitz: `rowspan` crosses row groups, `rowspan="0"`, and the height of a spanning cell

Target: DioxusLabs/blitz (blitz-dom 0.3.0-beta.7). Status: not reported. Patch: `series/blitz-dom/0004-table-rowspan-in-row-group.patch`. Tests here: golden `rowspan_is_clamped_to_its_row_group_and_zero_runs_to_its_end`, `rowspan_cell_spans_two_rows_and_pushes_the_next_row_right`, `rowspan_cell_cut_by_a_page_break_keeps_all_content_once`.

## Issue text

**Title:** Table `rowspan`: clamp to the row group, support `rowspan="0"`, treat a spanning cell's `height` as a minimum

Three differences from the HTML table model and from Chrome in `layout/table.rs`:

1. A cell with `rowspan="3"` in the last row of a `<thead>` reaches into the `<tbody>`. In HTML a `rowspan` never leaves its row group; it is clamped to the end of the group.
2. `rowspan="0"` means "to the end of the row group" in HTML; it is not handled.
3. `<td rowspan="2" style="height: 100px">`: the `height` is applied as a hard track size, so the cell does not stretch over the rows it spans. For table cells `height` is a minimum (CSS 2.1 17.5.3), so it becomes `min-height`.

```html
<table><thead><tr><td rowspan="3">A</td><td>B</td></tr></thead>
<tbody><tr><td>C</td><td>D</td></tr></tbody></table>
```

## PR text

`ColumnCursor` records the (1-based) last row of the row group being walked (`group_end`); `rowspan` is clamped to it and `0` runs to it. The `height` of a cell with `rowspan > 1` is used as `min-height`. Tables without `rowspan` take the same path as before.
