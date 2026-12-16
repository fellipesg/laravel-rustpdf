# fulgur-blitz: a table row group outside a table

Target: fulgur-rs/fulgur (`fulgur-blitz`). Status: not reported. Patch: `series/fulgur-blitz/0003-table-backgrounds.patch` (`table_background::blockify_orphan_row_groups`). Tests here: golden `children_of_a_table_row_group_outside_a_table_stack_in_one_cell`, `a_row_group_outside_a_table_ignores_its_padding_border_and_margin`.

## Issue text

**Title:** `display: table-row-group` (or header / footer group) whose parent is not a table is laid out as a grid

```html
<div><div style="display: table-row-group; padding: 10px"><p>A</p><p>B</p></div></div>
```

Per CSS 2.1 17.2.1 / 17.5.1 the row group gets an anonymous table around it, and its padding, border and margin do not apply (row groups have none). Chrome stacks the children in one cell. fulgur-blitz hands the node to the table layout, which spreads the children over cells and applies the box model of the group.

## PR text

Before layout, a row group whose parent is not a table becomes `display: block` with `margin`, `padding` and `border` set to 0. Rule-based on the computed style, no change for row groups inside a table.
