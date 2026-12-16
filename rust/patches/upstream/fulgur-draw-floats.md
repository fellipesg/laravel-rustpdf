# fulgur-blitz: draw `float: left | right` (Blitz 0.3 float layout)

Target: fulgur-rs/fulgur. Status: not reported; useful only after fulgur moves to Blitz 0.3 (the `floats` feature). Patch: `series/fulgur-blitz/0004-floats.patch`. Tests here: golden `text_wraps_around_a_left_float_and_resumes_below_it`, `text_wraps_around_a_right_float_and_resumes_below_it`, `clear_moves_a_block_below_the_float`, `floats_in_a_row_wrap_to_the_next_row_when_they_do_not_fit`, `a_float_taller_than_its_paragraph_pushes_the_next_block_aside`, `floats_inside_table_cells_wrap_text_and_stay_in_their_cell`, `a_float_near_the_page_end_moves_with_its_paragraph_to_the_next_page`.

## Issue text

**Title:** Floated boxes are not drawn with Blitz 0.3's float layout

Blitz 0.3 places `float: left | right` boxes during line breaking and lays them out as regular children. A converter that only knows blocks and inline-blocks drops them or draws them in the wrong place.

## PR text

A floated child of an inline root is converted like an inline-block at its own position on the line it starts at (`convert/inline_root.rs`, `collect_floated_children`); a box with no height of its own that only holds floats records geometry for them (`pagination_layout.rs`); a page break inside a float's line range moves back to the range's start. Chrome measurements (A5, 12px/15px Arial) are in `rust/patches/README.md`. Known gap: Chrome keeps the lines after a float across a page end on the previous page; here they follow the float.
