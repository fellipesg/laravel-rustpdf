# fulgur-blitz: make "leak the parsed document" optional

Target: fulgur-rs/fulgur. Status: not reported. Patch: `series/fulgur-blitz/0009-leak-switch.patch`. Test here: `rust/tests/batch.rs` (`batch_output_is_byte_identical_to_a_single_render`, `a_long_run_in_one_process_keeps_rendering`).

## Issue text

**Title:** `layout_to_drawables` leaks the parsed Blitz document; offer a switch for long-lived processes

`engine::layout_to_drawables` `mem::forget`s the parsed document at its end, which saves about 8% of a small render when the process exits right after. A process that renders many documents (a worker, a batch run) leaks every document.

## PR text

`fulgur_blitz::engine::set_leak_documents(bool)`, default `true` (one-shot behaviour unchanged). A long-lived caller sets `false` and each document is dropped normally.
