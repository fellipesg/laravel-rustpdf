# Patches

`fulgur-blitz/` carries two fixes, both in `src/`, both in ## fulgur-blitz: margin-box default alignment

`fulgur-blitz` 0.41.0 draws the text of every `@page` margin box at the top-left of the box rectangle. The
rectangles are computed correctly (`gcpm/margin_box.rs`); what is missing is the default alignment of CSS
Paged Media 3: `text-align` left / center / right for `top-left` / `top-center` / `top-right` (same for
bottom), center for the side boxes, right for the left corners and left for the right corners; `vertical-align`
middle everywhere except `left-top` / `right-top` (top) and `left-bottom` / `right-bottom` (bottom). Visible
effect: `@top-center` at the left, `@bottom-right` at the left, top boxes at the very top of the paper. It was
first reported as a `:right`-page bug; it is on every page. No upstream issue is known (searched
fulgur-rs/fulgur for "margin box", "top-center", "text-align margin").

The fix is in `MarginBoxRenderer::render_page` (`src/render.rs`), stage 3 only: the box content is wrapped in
`<div style="height:<rect height>px;display:flex;flex-direction:column;justify-content:...;text-align:...">`.
Measurement (stages 1a/1b) still uses the unwrapped HTML, and the render cache key is the wrapped HTML. An
author `text-align` stays on the inner div and wins; an author `vertical-align: top|middle|bottom` in the rule
replaces the default `justify-content`. Unit tests are next to `escape_attr` in `render.rs`; the golden test
`margin_boxes_use_their_default_alignment` in `tests/golden.rs` checks positions in the PDF. Remove the fix
with the same steps as above when upstream applies the defaults.

`fulgur-blitz.diff`: per-side border colours and margin-box default alignment.

## fulgur-blitz: per-side border colours

`fulgur-blitz` 0.41.0 paints every side of a box's border with the top border colour
([fulgur-rs/fulgur#906](https://github.com/fulgur-rs/fulgur/issues/906)). `fulgur-blitz/` is the crates.io
0.41.0 source with that fixed: `BlockStyle` gets `border_colors` (top, right, bottom, left), the border
painter uses them, and it only takes the shared-stroke shortcuts when all four colours are equal.
`Cargo.toml` selects it with `[patch.crates-io]`.

`fulgur-blitz.diff` is the change (both fixes) against the pristine release (`src/` only). Apply it to a fresh
`fulgur-blitz-0.41.0` checkout with `patch -p1 < fulgur-blitz.diff`.

To regenerate it after editing `fulgur-blitz/src`, with the pristine source in `/tmp/orig/src`:

```bash
mkdir -p /tmp/d && cd /tmp/d && rm -rf a b && mkdir a b
cp -R /tmp/orig/src a/src && cp -R <repo>/rust/patches/fulgur-blitz/src b/src
diff -ruN a/src b/src | perl -pe 's/^((---|\+\+\+) [^\t]+)\t.*/$1/' > <repo>/rust/patches/fulgur-blitz.diff
```

Remove the patch when upgrading fulgur to a release that fixes both issues: delete the `[patch.crates-io]`
section from `Cargo.toml`, delete `rust/patches/`, and refresh `Cargo.lock`. The regression test
`border_sides_are_stroked_in_their_own_colours` in `tests/golden.rs` then guards the behaviour on the
upstream engine.
