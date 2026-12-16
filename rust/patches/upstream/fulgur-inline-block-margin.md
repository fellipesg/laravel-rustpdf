# fulgur-blitz: inline-block with a vertical margin sits at the wrong height

Target: fulgur-rs/fulgur. Status: not reported. Only relevant once fulgur runs on a Blitz whose Parley reports the margin box (`InlineBox::baseline`, Blitz 0.3). Patch: `series/fulgur-blitz/0005-inline-block-margin.patch`. Test here: golden `an_inline_block_badge_makes_room_for_its_margin_box`.

## Issue text

**Title:** `display: inline-block` with `margin-top` / `margin-bottom` is painted at the wrong y (Blitz 0.3)

Parley reports an inline box's position as its margin box on the baseline; the old code shifted the box by `height - baseline`, which assumed the border box. The border box sits `margin-top` lower than Parley's box. Chrome numbers (A5, badge text to next block, in pt): plain 23.25; `margin-top: 20px` 24.0; `margin-bottom: 20px` 38.25; `margin: 20px 0 10px; vertical-align: middle` 31.5.

## PR text

Stop shifting by `height - baseline` and shift the box by its `margin-top` instead (`convert/inline_root.rs`). The golden test above holds the four Chrome measurements.
