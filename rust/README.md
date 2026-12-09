# htmlpdf

HTML to PDF command line tool. A thin, strict wrapper around the [fulgur](https://github.com/fulgur-rs/fulgur) engine (used as a library, pinned to `=0.41.0`), shaped after laravel-dompdf's options. The PHP package talks to it only through this contract; see `docs/engine-evaluation.md` for why fulgur.

```
htmlpdf render [--input <file>|-] [--output <file>|-] [--options <json> | --options-file <file>] [--strict]
htmlpdf --version     # two lines: "htmlpdf <version>" and "fulgur <version>"
htmlpdf --help
```

- `--input`: HTML file, or `-` / absent for stdin. Must be UTF-8 (invalid bytes are replaced and reported as `invalid_utf8`).
- `--output`: PDF file, or `-` / absent for stdout. A file is written to a temporary file in the same directory (`.<name>.<pid>.<n>.tmp`), flushed, then renamed over the target, so a failed run never leaves a partial or truncated PDF and never touches an existing one. Nothing but the PDF is ever written to stdout.
- `--options` / `--options-file`: the options JSON below (mutually exclusive). An empty string means `{}`.
- `--strict`: warnings whose code starts with `asset_` make the run fail with exit 4 and write nothing (see Diagnostics).

## Exit codes

| Code | Meaning |
|---|---|
| 0 | Success. The PDF was written. There may be warnings on stderr. |
| 2 | Usage error, invalid options JSON, or an invalid option value (`usage`, `invalid_options_json`, `invalid_option`). |
| 3 | The input cannot be read (`input_unreadable`). |
| 4 | The render failed: engine error or panic (`render_failed`), or `--strict` found asset warnings (`strict_violation`). |
| 5 | The output cannot be written (`output_unwritable`). |
| 1 | Anything unexpected (a panic outside the engine). |

On every non-zero exit the last stderr line is an `error` diagnostic with the codes above, and stdout is empty.

## Options JSON

All keys optional. Key names follow laravel-dompdf (`paper`, `orientation`, `default_font`, `chroot`, `dpi`, `isRemoteEnabled` as `remote_enabled`, ...). `null` means "not set".

| Key | Type | Meaning |
|---|---|---|
| `paper` | string or `[width_pt, height_pt]` | A dompdf paper keyword (`a0`..`a10`, `b0`..`b10`, `c0`..`c10`, `ra0`..`ra4`, `sra0`..`sra4`, `4a0`, `2a0`, `letter`, `half-letter`, `legal`, `ledger`, `tabloid`, `executive`, `folio`, `8.5x11`, `8.5x14`, `11x17`, `commercial #10 envelope`, `catalog #10 1/2 envelope`), case-insensitive, with dompdf's point sizes (so `ledger` is 17x11 in, like dompdf). Unknown keyword: exit 2. |
| `orientation` | `"portrait"` or `"landscape"` | Landscape swaps the paper's width and height. |
| `margin` | number (mm) or string | A number is millimetres on all four sides. A string is 1 to 4 CSS lengths (`"10mm 15mm"`, `"1in 20pt 1cm 5px"`); units `mm cm in pt px pc`, a bare number is mm. Omitted: the document's `@page` rule decides, then fulgur's default (20 mm). |
| `base_path` | string | Directory that relative URLs resolve against **and the chroot**: a file outside it (after resolving `..` and symlinks) is refused with `asset_outside_chroot`, like dompdf's `chroot`. Must exist (else exit 2). With a file `--input` and no `base_path`, the input's own directory is used; with stdin there is no base and relative URLs warn `asset_not_found`. |
| `chroot` | list of strings | Extra directories assets may be read from. Directories that do not exist are skipped with a `chroot_not_found` warning. |
| `fonts` | list of strings | Font files (`ttf otf ttc woff2`) and/or directories (scanned recursively, sorted) to register. Explicit and trusted: not subject to the chroot. |
| `default_font` | string | Family used when the document sets none. Done by adding `:where(html) { font-family: "<name>" }` to the document (specificity 0, so any `html`, `body` or `*` rule in the document wins). The family must exist in the registered fonts: see Fonts. |
| `system_fonts` | bool, default `false` | Make the system's fonts available. Off by default so output does not depend on the machine. See Fonts. |
| `dpi` | number > 0 | Validated, then **ignored** with one `unsupported_option` warning: fulgur lays out in CSS pixels and writes vector PDF; it has no dpi setting. |
| `remote_enabled` | bool, default `false` | Remote fetching is not implemented. `true` emits one `unsupported_option` warning; remote URLs are never fetched either way (they get `remote_asset_skipped`). |
| `title`, `author`, `lang` | string (`author` also a list) | PDF metadata / document language. |

Paper, orientation and margin given here **override** the document's `@page { size; margin }`. Leave them out to let the document decide. Unknown keys produce an `unknown_option` warning and are ignored.

## Diagnostics: stderr is JSON Lines

One JSON object per line, nothing else is ever written to stderr:

```json
{"level":"warn","code":"asset_not_found","message":"img/logo.png: cannot resolve file: No such file or directory (os error 2)","url":"img/logo.png"}
```

`level` is `warn` or `error`; `code` is `snake_case`; `message` is human text; other fields depend on the code. A given (code, url) is reported once per run.

| Code | Level | Meaning |
|---|---|---|
| `asset_not_found` | warn | A local `<img>`, CSS `url()`, `@font-face` source, `<link>` stylesheet or `fonts` entry was not found, is not a file, could not be decoded (`data:`), or there is no `base_path` for a relative URL. Fields: `url`, sometimes `path`. |
| `asset_outside_chroot` | warn | The file resolves outside `base_path` and `chroot`. |
| `asset_too_large`, `asset_unsupported_format` | warn | File over 64 MiB (16 MiB for CSS); font the engine cannot use (e.g. WOFF 1). |
| `remote_asset_skipped` | warn | An `http(s):`, `//` or other non-local URL. Never fetched. |
| `unsupported_option` | warn | `dpi` or `remote_enabled: true`. Field: `option`. |
| `unknown_option` | warn | A key that is not an option. Field: `option`. |
| `font_family_mismatch` | warn | `@font-face` declares a family that differs from the name inside the font file (see Fonts). Fields: `declared`, `actual`. |
| `no_fonts` | warn | No font is registered and system fonts are off or empty, so the engine cannot draw any text. |
| `chroot_not_found`, `system_fonts_truncated`, `invalid_utf8`, `asset_rewrite_failed` | warn | As named. |
| `engine` | warn | Anything the engine itself reported: its `log` records at warn or above (fields `target`, `log_level`) and every line it printed to stdout (field `stream: "stdout"`), original text kept. Capped at 100 lines per run. Not actionable by itself: fulgur prints `ERROR: Unexpected token` for ordinary HTML parse errors and `Fallback to loading from known font dir paths.` on hosts without a fontconfig setup, and still produces a correct PDF. |
| `usage`, `invalid_options_json`, `invalid_option` | error | Exit 2. `invalid_option` carries `option`. |
| `input_unreadable`, `render_failed`, `strict_violation`, `output_unwritable`, `internal_panic` | error | Exits 3, 4, 4, 5, 1. |

**`--strict`** turns every `warn` whose code starts with `asset_` into a failure: all of them are collected, then the run stops before rendering with `strict_violation` and exit 4. Everything else (`remote_asset_skipped`, `unknown_option`, `engine`, ...) stays a warning.

## What fulgur does with `base_path`, and what this tool adds

Checked experimentally against fulgur 0.41.0 (library, `Engine::builder().base_path(..)`):

| | fulgur by itself | htmlpdf |
|---|---|---|
| `<link rel="stylesheet">` | **Resolved**, relative to `base_path`, silently refused outside it. `url()`s inside the sheet are not resolved. | Inlines the sheet as `<style>` (keeping `media`), rewrites its `url()`s relative to the stylesheet, enforces `chroot`, reports problems. |
| `@import` | Resolved inside `base_path`. | Left to fulgur. |
| `<img src>` | **Not resolved.** The image is registered by name in an asset bundle and looked up by the exact `src` string. No warning if missing. | Reads the file (chroot enforced) and registers it under the exact `src` string. |
| CSS `url()` images (`<style>`, `style=""`, linked sheets) | Not resolved (same bundle lookup). | Same as `<img>`. Also registered under the name the engine derives from the resolved URL, so `./`, `../` and absolute forms work. |
| `@font-face` | **Not implemented.** The `src` is ignored. Fonts must be registered up front and are matched by the family name stored *inside* the font file. | Loads the first usable `src` of each block and registers it. Warns `font_family_mismatch` when the declared family differs from the file's name. |
| `data:` URIs | Not supported for `<img>` or CSS images. | Decoded and registered under a generated name; `<img src>` / `url()` are rewritten to it. `data:` fonts in `@font-face` work too. |
| Discovery | n/a | html5ever (the parser fulgur uses) for the HTML; a small tokenizer for CSS `url()` (comments, strings, escapes, `@font-face` and `@import` aware). Documents with no `<img`, `url(` or `<link` are not parsed at all. |

The HTML is re-serialized only when something had to change (a `<link>` inlined, a `data:` URI swapped, a JPEG fixed). Otherwise the original text goes to the engine untouched.

Not handled: `srcset`, `<picture>`, SVG `<image href>` / `<use href>` inside inline SVG, `<input type="image">`, `<base href>`. Remote URLs (`http:`, `https:`, `//`, `ftp:` ...) are skipped and reported.

## Fonts

- **Default: nothing.** With `system_fonts: false` and no registered font the engine has no font and draws no text; `no_fonts` says so. Register fonts with `fonts`, or `@font-face` (which, as above, only matters for loading the file), and set `default_font` for documents that do not name a family.
- **Family names come from the font file**, not from `@font-face`. `@font-face { font-family: "Brand"; src: url(Pacifico-Regular.ttf) }` plus `font-family: "Brand"` does not match; `font-family: "Pacifico"` does. htmlpdf warns (`font_family_mismatch`) instead of leaving the text silently unstyled.
- **`system_fonts: true` is implemented here, not by the engine.** fulgur finds system fonts through fontconfig loaded with `dlopen`, which a static musl binary cannot do (it finds nothing, silently). So on Linux htmlpdf scans `/usr/share/fonts`, `/usr/local/share/fonts`, `~/.fonts` and `~/.local/share/fonts` (also the macOS font folders) for `ttf/otf/ttc/otc`, de-duplicates by real path and registers them, up to 128 MiB. The environment variable `HTMLPDF_SYSTEM_FONT_DIRS` (colon separated) replaces the directory list. It does not read fontconfig configuration or aliases, so "sans-serif" resolves however the engine's generic-family fallback decides, not as `fc-match` would.
- On hosts without a fontconfig setup the engine emits an `engine` warning `Fallback to loading from known font dir paths.` whenever a document has images (its SVG code loads system fonts regardless of `system_fonts`). It is harmless.

## Workarounds for engine gaps

This is the only layout workaround in the tool. Everything else that fulgur gets wrong is documented, not patched (`border-collapse: collapse` ignored, wrong border colours, margin boxes on `:right` pages misplaced, floats; see `benchmarks/NOTES.md` and `benchmarks/visual-findings.md`).

### JPEG images with no intrinsic-size layout

Observed ([benchmarks/NOTES.md](../benchmarks/NOTES.md), item 2) and confirmed by `tests/golden.rs::fulgur_still_collapses_a_jpeg_that_only_has_a_css_width`, which drives the engine directly: an `<img>` of a JPEG whose height depends on the image's own size (`style="width:300px"`, `width="300"` alone, or no size at all) is laid out with zero height and not drawn. PNG and GIF size fine. With both a width and a height known from the author, it renders.

For every JPEG `<img>` found (local file or `data:`), htmlpdf reads the dimensions from the file header (`imagesize` crate) and:

1. adds `aspect-ratio: <w>/<h>` to the element's inline `style`, unless the style already has an `aspect-ratio`;
2. adds `width="<w>" height="<h>"` attributes **only when the element has neither**.

Author values are never changed. Step 2 alone is not enough: with both attributes present, a CSS `width` still collapses the image (tested), which is the common case (`img.photo { width: 300px }`); the `aspect-ratio` is what fixes it, including `max-width`, `height`-only, percentage widths and class-based sizes. Nothing is reported. If fulgur fixes this upstream the regression test above fails, which is the signal to delete `fix_jpeg` in `src/assets.rs`.

## Building and testing

Rust is not installed on the host; everything runs in Docker through `scripts/rust.sh` (cargo registry and target dirs live in named volumes, so rebuilds are incremental):

```bash
scripts/rust.sh test      # unit + integration + golden tests (glibc image, rust:1-trixie)
scripts/rust.sh build     # static musl release build -> bin/htmlpdf-linux-<arch>, prints `file` and `ldd`
scripts/rust.sh shell     # shell in the dev image
```

`build` uses `rust:1-alpine` (`Dockerfile.build`), so it produces the host's architecture (aarch64 on Apple Silicon, x86_64 on Intel/CI). Cross-building x86_64 from arm64 is not set up; CI should build each architecture natively. macOS binaries come from CI. The binary has no runtime dependencies and was run in `debian:bookworm-slim` (glibc 2.36, where fulgur's own prebuilt binary does not start) and in `alpine`.

Tests: `src/*.rs` unit tests (options, CLI parsing, CSS `url()` scanner, chroot, `<link>` inlining, data URIs, JPEG fix), `tests/cli.rs` (the built binary: exit codes, stdin/stdout, atomic output, `--strict`, JSON Lines on stderr), `tests/golden.rs` (fixture HTML to PDF to extracted text, fonts, images, page counts: accents, embedded font, images, a table across pages, `Página N de M` margin boxes). Fixtures are in `tests/fixtures/` (Pacifico is SIL OFL 1.1, licence next to it).

## Behaviour of fulgur 0.41 this tool had to account for

- The engine prints HTML parse errors with `println!`, on **stdout**. htmlpdf redirects fd 1 into a pipe while rendering and turns each line into an `engine` diagnostic, not stderr as `benchmarks/NOTES.md` first recorded.
- `AssetBundle` rejects keys over 4 KiB and files over 64 MiB; those surface as `engine` warnings (log records) or `asset_too_large`.
