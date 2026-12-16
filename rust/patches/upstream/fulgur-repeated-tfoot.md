# fulgur-blitz: repeated `<tfoot>` overflows the page margin; `tfoot` before `tbody`

Target: fulgur-rs/fulgur. Status: not reported. Patch: `series/fulgur-blitz/0006-repeat-tfoot.patch`. Tests here: golden `tfoot_repeats_at_the_bottom_of_every_page_of_a_table`, `a_tfoot_before_the_tbody_is_displayed_after_it_and_repeats_like_chrome`, `invoice_tfoot_repeats_on_both_pages_with_the_collapsed_borders`.

## Issue text

**Title:** Repeated table footer: reserve the closing border and padding on every page, and display a `tfoot` written before the `tbody` after it

1. On every page that repeats a footer the paginator reserves the footer's height but not the space that closes the table under its last row (bottom border and padding). With rows of exactly 26px (Blitz 0.3), one more row and the footer then pass the page margin.
2. A `<tfoot>` written before the `<tbody>` is displayed after the body in Chrome (3 pages, 3 TOTAL rows in our fixture); fulgur-blitz left it in place and did not repeat it.

## PR text

`RepeatingTableHeader::closing_px` carries the bottom border and padding; the paginator subtracts it on pages that repeat a footer. The `tfoot` is ordered after the body rows before pagination.
