# Blitz: tables with more than 10,000 rows pile up in the last row

Target: DioxusLabs/blitz (blitz-dom 0.3.0-beta.7; the cause is in Taffy's grid, so Taffy may be the better home). Status: not reported. Patch: `series/blitz-dom/0006-table-more-than-10000-rows.patch`. Test here: golden `a_table_of_more_rows_than_a_grid_has_tracks_paginates_every_row` (10,500 rows: 167 pages, as Chrome).

## Issue text

**Title:** Table rows beyond the 10,000th are all laid out on top of the 10,000th (Taffy grid track limit)

Taffy limits a grid to 10,000 tracks per axis and clamps every item placed beyond them into the last track (CSS Grid 1 "overlarge grids"). A table row is a grid track in Blitz, so for a table with 10,500 rows every row from the 10,001st on is laid out at the same y position. A paginating consumer then puts all of them below the bottom edge of the last page. Chrome has no such limit.

Reproduction: `<table>` with 10,500 `<tr><td>row N</td></tr>`; read the `final_layout().location.y` of the last rows.

## Proposed change

Cut a table with more than 10,000 rows into chunks of at most 8,000 rows (never through a `rowspan`), lay out each chunk as a grid of its own with the table's column widths, and stack the chunks (`TableTreeWrapper::y_offset`). Row indexes become `u32`. Tables of up to 10,000 rows take the unchanged path. Known limit: a `height` on the table is not distributed over its rows. Depends on the column width patch (`blitz-table-column-widths.md`) for the shared column widths.
