# Fonts

- **Embedded fonts.** The binary carries DejaVu Sans, DejaVu Serif and DejaVu Sans Mono. `sans-serif`, `serif` and `monospace` map onto them, so text always draws, on any machine.
- **Helvetica and Arial.** `Helvetica`, `Arial` and `Helvetica Neue` are drawn with the embedded Liberation Sans (Helvetica / Arial metrics), so lines wrap as they do in a browser on a system with those fonts.
- **Other fonts** come from `@font-face` (local files) or the `fonts` option (font files or directories: `ttf`, `otf`, `ttc`, `woff2`). WOFF 1 is not supported.
- **The family name is the one inside the font file.** With `@font-face { font-family: "Brand"; src: url(Pacifico.ttf) }` the text draws in Pacifico, as in Chrome, and `htmlpdf` reports a `font_family_mismatch` warning because the names differ.
- `default_font` sets the family used when the document sets none; it must be one of the registered fonts.
- `default_fonts => false` removes the embedded fonts (less memory; nothing draws until you register one).
- `system_fonts => true` makes the machine's fonts available. It is off by default so output does not depend on the machine.
- Text drawn with DejaVu is correct on the page, but poppler's `pdftotext` can lose the characters of `fi`, `fl` and `ff` ligatures when extracting it.

Configuration lives under `options` in `config/rustpdf.php` (`fonts`, `default_font`, `default_fonts`, `system_fonts`). The full rules, including how the binary handles generic families and system fonts in a static build, are in [`rust/README.md`](../rust/README.md#fonts).
