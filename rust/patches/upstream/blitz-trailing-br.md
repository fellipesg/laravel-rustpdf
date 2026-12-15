# Blitz: a trailing `<br>` adds an empty line

Target: DioxusLabs/blitz (blitz-dom 0.3.0-beta.7). Status: not reported. Patch: `series/blitz-dom/0002-trailing-br.patch`. Test in this repository: golden `a_trailing_br_does_not_add_an_empty_line`.

## Issue text

**Title:** `<br>` at the end of a block starts an extra empty line (Chrome does not)

```html
<p>aaa<br>bbb<br></p><p>ccc</p>
```

In Chrome and Firefox a `<br>` that is the last content of its block ends the line it is on and does not open a new one, so `ccc` follows `bbb` one line below. Blitz pushes the `<br>` to Parley as a forced break, which leaves an empty last line, so `ccc` is one line too low. A measurement with 20px line boxes: Chrome puts the baselines of `bbb` and `ccc` 20px apart plus the paragraph margin; Blitz adds another 20px.

**Expected:** a `<br>` that is the last content of the inline formatting context (white space after it ignored, something before it) does not create a line.

## PR text

In `layout/inline/build.rs`, find the `<br>` that is the last content of the inline context being built (`trailing_br_id`) and do not push it to the Parley builder. Only that one `<br>` is skipped; `<br><br>` still gives an empty line.
