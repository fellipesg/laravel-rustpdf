# htmlpdf

HTML to PDF command line tool. A thin, strict wrapper around the [fulgur](https://github.com/fulgur-rs/fulgur) engine (used as a library, pinned to `=0.41.0`), shaped after laravel-dompdf's options. The PHP package talks to it only through this contract.

```
htmlpdf render [--input <file>|-] [--output <file>|-] [--options <json> | --options-file <file>] [--strict]
htmlpdf batch [--jobs <n>]    # many documents in one invocation: see "Batch mode"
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
| 6 | `batch` only: the run finished but at least one document failed (each result line says why). Never returned by `render`. |

On every non-zero exit the last stderr line is an `error` diagnostic with the codes above, and stdout is empty.

## Batch mode

`htmlpdf batch [--jobs <n>]` renders many documents from one invocation, so the process start, the binary page-in, the user-agent stylesheet parse and the allocator warm-up are paid once instead of per document. Every document goes through the same function as `htmlpdf render`, so **its PDF is byte-identical to the single-document run of the same job** (`tests/batch.rs`).

**Input: JSON Lines on stdin**, one job per line (blank lines are skipped). A job is an object:

| Key | Type | Meaning |
|---|---|---|
| `id` | any JSON value | Echoed back in the result. Use it to match results to jobs; results arrive in completion order. Default `null`. |
| `input` | string | HTML file (relative URLs resolve against its directory, as `render --input`). |
| `html` | string | The document text, instead of `input` (as `render` reading stdin: relative URLs need `options.base_path`). Exactly one of `input` and `html`. |
| `output` | string | PDF file, written atomically as `render --output` does. Required; `-` is not allowed (a batch has no stdout PDFs). Relative paths are relative to the working directory. |
| `options` | object | The options JSON of `render`, same keys and same defaults. |
| `strict` | bool | `--strict` for this job. |

Unknown keys are ignored with an `unknown_job_field` warning in that job's result.

**Output: JSON Lines on stdout**, one line per job, written as the job finishes:

```json
{"id":"inv-1","ok":true,"output":"/tmp/inv-1.pdf","bytes":18423,"ms":24,"warnings":[{"level":"warn","code":"asset_not_found","message":"...","url":"img/x.png"}]}
{"id":"inv-2","ok":false,"error":{"code":"input_unreadable","message":"cannot read input `x.html`: ...","exit":3},"ms":0,"warnings":[]}
```

`warnings` holds the diagnostics `render` would have put on stderr for that job (same objects, including `engine` ones and the options warnings), and only that job's: the once-per-(code, url) rule and the `--strict` counter restart with each document. `error.code` is any error code of `render` (`invalid_option`, `input_unreadable`, `render_failed`, `strict_violation`, `output_unwritable`, ...) plus `invalid_job` (the line is not valid JSON, or lacks `output` / `input` / `html`, or has a wrong type), and `worker_failed` (the worker process died, for example out of memory, while rendering this document; the next job gets a fresh worker). `error.exit` is the exit code `render` would have used. A line that is not JSON has `id: null`. Nothing is written for a failed document, and an existing output file is left untouched.

**Failures do not abort the batch.** Exit code: `0` when every job succeeded, `6` when at least one failed, `2` for usage errors (`--jobs 0`, unknown arguments), `3` when stdin cannot be read. Stderr stays empty except for a diagnostic of those batch-level errors (and anything the workers cannot report as a result).

**Parallelism: `--jobs N`** (default: the number of available CPUs, never more than the number of jobs). Stylo has a process-global traversal lock and the engine output capture redirects fd 1, so threads in one process could not render at once; the parent therefore re-executes itself as `N` `batch --worker` processes (an internal flag: jobs one per line in, result lines out), hands each worker the next job when it answers (dynamic scheduling, so one big document does not hold the queue) and forwards the result lines. `--jobs 1`, or a single job, renders in the parent itself with the same loop. The parent reads all of stdin before starting, so the job list is not streamed.

**Memory.** A single render leaks the parsed document on purpose (see Performance notes); a batch worker drops each document after layout (`fulgur_blitz::engine::set_leak_documents(false)`), so memory stays bounded. 

**Warm state** inside a worker: the allocator, rayon's pool (used by big documents), Stylo's global state and the user-agent stylesheet (already parsed once per process by a `LazyLock`). Per-document state, notably the fonts a document registers, is rebuilt for each job, because it depends on the document and its options.

## Options JSON

All keys optional. Key names follow laravel-dompdf (`paper`, `orientation`, `default_font`, `chroot`, `dpi`, `isRemoteEnabled` as `remote_enabled`, ...). `null` means "not set".

| Key | Type | Meaning |
|---|---|---|
| `paper` | string or `[width_pt, height_pt]` | A dompdf paper keyword (`a0`..`a10`, `b0`..`b10`, `c0`..`c10`, `ra0`..`ra4`, `sra0`..`sra4`, `4a0`, `2a0`, `letter`, `half-letter`, `legal`, `ledger`, `tabloid`, `executive`, `folio`, `8.5x11`, `8.5x14`, `11x17`, `commercial #10 envelope`, `catalog #10 1/2 envelope`), case-insensitive, with dompdf's point sizes (so `ledger` is 17x11 in, like dompdf). Unknown keyword: exit 2. |
| `orientation` | `"portrait"` or `"landscape"` | Landscape swaps the paper's width and height. |
| `margin` | number (mm) or string | A number is millimetres on all four sides. A string is 1 to 4 CSS lengths (`"10mm 15mm"`, `"1in 20pt 1cm 5px"`); units `mm cm in pt px pc`, a bare number is mm. Overrides the document's `@page` and `default_margin`. Omitted: the document's `@page` rule decides, then `default_margin`, then fulgur's default (20 mm). |
| `default_margin` | number (mm) or string | Same syntax as `margin`. The margin of a document that does not set one, resolved side by side like a user-agent `@page` rule: it is the base the document's `@page { margin }` (or `margin-top` ...) is laid over, so `@page { margin-top: 2cm }` with `default_margin: "1.2cm"` gives 2cm on top and 1.2cm on the other three sides. `margin` overrides it. Omitted: 20 mm (fulgur's default). dompdf 3.1.4's own stylesheet has `@page { margin: 1.2cm }`; the Laravel package sends `"1.2cm"` by default. |
| `base_path` | string | Directory that relative URLs resolve against **and the chroot**: a file outside it (after resolving `..` and symlinks) is refused with `asset_outside_chroot`, like dompdf's `chroot`. Must exist (else exit 2). With a file `--input` and no `base_path`, the input's own directory is used; with stdin there is no base and relative URLs warn `asset_not_found`. |
| `chroot` | list of strings | Extra directories assets may be read from. Directories that do not exist are skipped with a `chroot_not_found` warning. |
| `fonts` | list of strings | Font files (`ttf otf ttc woff2`) and/or directories (scanned recursively, sorted) to register. Explicit and trusted: not subject to the chroot. |
| `default_font` | string | Family used when the document sets none. Done by adding `:where(html) { font-family: "<name>" }` to the document (specificity 0, so any `html`, `body` or `*` rule in the document wins). The family must exist in the registered fonts: see Fonts. |
| `default_fonts` | bool, default `true` | Register the embedded DejaVu Sans / Serif / Sans Mono as the fallback and map the generic families onto them, and Helvetica / Arial onto Liberation Sans (see Fonts). `false` removes them (smaller memory, nothing draws until you register a font). |
| `system_fonts` | bool, default `false` | Make the system's fonts available. Off by default so output does not depend on the machine. See Fonts. |
| `collapse_adjacent_breaks` | bool, default `false` | wkhtmltopdf-compatible page breaks: a forced `break-after` / `page-break-after: always` of an empty block does not start another page when nothing was placed on the current page since the previous forced break, so adjacent forced breaks with nothing between them are one. The `<div class="page-break-pdf">` (empty, `page-break-before: always` and `page-break-after: always`) then costs one page break instead of leaving a blank page. A forced break at the end of the document does not print its empty last page either. Off by default (Chrome and the CSS spec keep the blank pages). Implemented by a marker rule `html{-htmlpdf-collapse-adjacent-breaks:1}` that the CLI injects in a `<style>`; the engine reads it from the cascade side table. |
| `box_sizing` | `"css"` (default) or `"dompdf"` | `"dompdf"` ignores `box-sizing` like dompdf 3.1.4, which does not implement it: every element is content-box, even under `* { box-sizing: border-box }` (a `width: 200px; padding: 10px` box is 220px wide). `"css"` honours the property. `"dompdf"` also gives `body` no margin (dompdf's stylesheet has none; the browser default is 8px), so text starts at the page margin; an author `body { margin }` still wins. Done with an `!important` rule (and a plain `body { margin: 0 }`) in the engine's user-agent stylesheet. The Laravel package sends `"dompdf"` by default. |
| `line_height` | `"css"` (default) or `"dompdf"` | `"dompdf"` sizes and places text lines like dompdf 3.1.4 so the same HTML gets the same row heights and line pitch: a line box is `line-height / font-size * fontHeight`, where `fontHeight` is the font's ascent + descent times dompdf's `fontHeightRatio` (1.1), `line-height: normal` is 1.2 times the font size, and the text sits on a baseline 0.8 of the line box below its top. For DejaVu Sans 9pt, `normal` is 13.83pt (18.44px) a line; `"css"` (the browser model, whole-pixel lines) gives 14px = 10.5pt. Residual differences: fonts whose line gap is not zero (Parley counts the gap, dompdf does not), dompdf's built-in Helvetica / Times / Courier metrics (htmlpdf draws Liberation Sans for Helvetica / Arial), and the strut: in `"dompdf"` mode there is none, like in dompdf (a line is as tall as the tallest of its items: text runs at their own line box, images and inline-blocks at their margin box, white space between items counts for nothing; so a padded div holding only an `<img>` is the image plus the padding). A very small image (under about 0.35 em of the block's font) still gets a sliver of the block's font above it. Form controls and list markers keep the browser sizing. The Laravel package sends `"dompdf"` by default. |
| `dpi` | number > 0 | Validated, then **ignored** with one `unsupported_option` warning: fulgur lays out in CSS pixels and writes vector PDF; it has no dpi setting. |
| `remote_enabled` | bool, default `false` | Fetch `http(s)` images, stylesheets (`<link>` and `@import`, nested at most 3 deep), CSS `url()` images and `@font-face` fonts while rendering. Off: remote URLs are not fetched and get `remote_asset_skipped`. See "Remote assets" below. |
| `allowed_remote_hosts` | list of strings (a comma separated string is accepted), default `[]` | Hosts `remote_enabled` may contact: `example.com` matches exactly that host, `*.example.com` its subdomains (not the apex); case-insensitive, unicode names are converted to punycode; no scheme, port or path. Empty means any public host. Applies to every redirect target too. Never overrides the address rules: an entry for `127.0.0.1` or `localhost` does not unblock private addresses. |
| `remote_timeout` | seconds, default `10` | Per remote asset, redirects included. |
| `remote_total_timeout` | seconds, default `30` | For all remote fetching of one document. |
| `remote_max_bytes` | integer, default `10485760` (10 MiB) | Per remote asset (at most 256 MiB). |
| `remote_max_assets` | integer, default `50` | Distinct remote URLs fetched or attempted per document. |
| `remote_max_redirects` | integer 0 to 10, default `3` | Redirects followed per asset. |
| `remote_concurrency` | integer 1 to 16, default `4` | Parallel downloads. |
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
| `asset_too_large`, `asset_unsupported_format` | warn | File over 64 MiB (16 MiB for CSS); font the engine cannot use (e.g. WOFF 1); image that is not PNG, JPEG, GIF or SVG (WebP, BMP...) or whose header does not parse. fulgur drops such an image from the page without a message, so it is checked before rendering and not registered. |
| `remote_asset_skipped` | warn | An `http(s):`, `//` or other non-local URL while `remote_enabled` is off. Not fetched. |
| `asset_remote_blocked` | warn | A remote URL that was refused before any connection: field `reason` is `scheme` (not http/https), `credentials` (`user:pass@`), `host_not_allowed`, `blocked_address` (the host resolves to a private, loopback, link-local or reserved address; field `address`) or `redirect_blocked` / `downgrade` (a redirect led to a refused target, or from https to http; fields `cause`, `target`). |
| `asset_remote_failed` | warn | DNS, connection or TLS failure, a status other than 2xx (field `status`), or an unreadable body (field `error`). |
| `asset_remote_timeout`, `asset_remote_too_large` | warn | `remote_timeout` (field `timeout_s`) or `remote_max_bytes` (field `limit`) exceeded. |
| `asset_remote_limit` | warn | A per-document limit stopped the fetch; field `limit` is `remote_max_assets`, `remote_total_timeout`, `remote_max_redirects`, `import_depth` or `total_bytes` (64 MiB per document). |
| `unsupported_option` | warn | `dpi`. Field: `option`. |
| `unknown_option` | warn | A key that is not an option. Field: `option`. |
| `font_family_mismatch` | warn | `@font-face` declares a family that differs from the name inside the font file (see Fonts). Fields: `declared`, `actual`. |
| `no_fonts` | warn | No font is registered at all: `default_fonts` is `false`, system fonts are off or empty, and no `fonts` / `@font-face` font was loaded, so the engine cannot draw any text. Never fires with the default options. |
| `chroot_not_found`, `system_fonts_truncated`, `invalid_utf8`, `asset_rewrite_failed` | warn | As named. |
| `engine` | warn | Anything the engine itself reported: its `log` records at warn or above (fields `target`, `log_level`) and every line it printed to stdout (field `stream: "stdout"`), original text kept. Capped at 100 lines per run. Not actionable by itself, and the PDF is still correct. The Blitz 0.3 engine no longer prints HTML parse errors, so misnested markup raises no warning (known limitation: the parser sink only reports them through an optional `tracing` feature). |
| `usage`, `invalid_options_json`, `invalid_option` | error | Exit 2. `invalid_option` carries `option`. |
| `input_unreadable`, `render_failed`, `strict_violation`, `output_unwritable`, `internal_panic` | error | Exits 3, 4, 4, 5, 1. |

Warning `url` fields of remote assets never carry credentials, a query string or a fragment (`https://host/path?…`): signed URLs would otherwise end up in logs.

**`--strict`** turns every `warn` whose code starts with `asset_` (including every `asset_remote_*` code: a blocked, failed, slow, oversized or limited fetch) into a failure: all of them are collected, then the run stops before rendering with `strict_violation` and exit 4. Everything else (`remote_asset_skipped`, `unknown_option`, `engine`, ...) stays a warning.

## What fulgur does with `base_path`, and what this tool adds

Checked experimentally against fulgur 0.41.0 (library, `Engine::builder().base_path(..)`):

| | fulgur by itself | htmlpdf |
|---|---|---|
| `<link rel="stylesheet">` | **Resolved**, relative to `base_path`, silently refused outside it. `url()`s inside the sheet are not resolved. | Inlines the sheet as `<style>` (keeping `media`), rewrites its `url()`s relative to the stylesheet, enforces `chroot`, reports problems. |
| `@import` | Resolved inside `base_path`. | Local ones are left to fulgur. Remote ones (with `remote_enabled`) are inlined, wrapped in `@media` when the statement has a media query. |
| `<img src>` | **Not resolved.** The image is registered by name in an asset bundle and looked up by the exact `src` string. No warning if missing. | Reads the file (chroot enforced) and registers it under the exact `src` string. |
| CSS `url()` images (`<style>`, `style=""`, linked sheets) | Not resolved (same bundle lookup). | Same as `<img>`. Also registered under the name the engine derives from the resolved URL, so `./`, `../` and absolute forms work. |
| `@font-face` | **Not implemented.** The `src` is ignored. Fonts must be registered up front and are matched by the family name stored *inside* the font file. | Loads the first usable `src` of each block and registers it. Warns `font_family_mismatch` when the declared family differs from the file's name. |
| `data:` URIs | Not supported for `<img>` or CSS images. | Decoded and registered under a generated name; `<img src>` / `url()` are rewritten to it. `data:` fonts in `@font-face` work too. Since 2026-12-13 a `data:` `<img>` with no size, or only a width / `height: auto`, gets its intrinsic size (see below). |
| Discovery | n/a | html5ever (the parser fulgur uses) for the HTML; a small tokenizer for CSS `url()` (comments, strings, escapes, `@font-face` and `@import` aware). Documents with no `<img`, `url(` or `<link` are not parsed at all. |

The HTML is re-serialized only when something had to change (a `<link>` inlined, a `data:` URI swapped, a JPEG fixed). Otherwise the original text goes to the engine untouched.

Not handled: `srcset`, `<picture>`, SVG `<image href>` / `<use href>` inside inline SVG, `<input type="image">`, `<base href>`. Remote URLs (`http:`, `https:`, `//`, `ftp:` ...) are skipped and reported unless `remote_enabled` is on (see "Remote assets"; only http and https are ever fetched).

## Remote assets

With `remote_enabled: true`, the pre-pass that handles local assets also downloads `http(s)` ones; the engine itself never touches the network. Fetched bytes go through the same checks as local files (image sniffing, font check, UTF-8 and size caps for CSS), so a remote file is only ever a PNG/JPEG/GIF/SVG image, a font or a stylesheet, whatever the `Content-Type` says. Not covered, as for local files: `srcset`, `<picture>`, SVG `<image href>` / `<use href>`, `<input type="image">`, `<base href>`. A relative URL in the document is always a local path; relative URLs inside a *remote* stylesheet resolve against that stylesheet's URL, and a `file:` URL there is refused.

For every request and every redirect hop, in this order, failing closed with a warning and no connection:

1. The URL is parsed the way browsers do (`0x7f.1`, `2130706433` and `127.1` all become `127.0.0.1`; names become punycode). Only `http` and `https`; no `user:pass@`; protocol-relative `//host/x` is `https`.
2. The host must match `allowed_remote_hosts` when it is not empty.
3. The host is resolved once and **every** returned address must be public. Refused: IPv4 `0/8`, `10/8`, `100.64/10`, `127/8`, `169.254/16` (cloud metadata), `172.16/12`, `192.0.0/24`, `192.0.2/24`, `192.168/16`, `198.18/15`, `198.51.100/24`, `203.0.113/24`, `224/4`, `240/4`; IPv6 everything outside global unicast `2000::/3`, plus `2001::/23`, `2001:db8::/32`, `3fff::/20`, and IPv4-mapped (`::ffff:a.b.c.d`) and 6to4 (`2002::/16`) addresses judged by the IPv4 they embed. One refused address refuses the host.
4. The connection goes to that vetted address (the HTTP client gets no resolver of its own), so a DNS answer that changes later cannot redirect the request.
5. Redirects (301, 302, 303, 307, 308) are followed here, counted against `remote_max_redirects`, never from https to http, and each target goes through steps 1 to 4.

There is no option to allow private networks: an internal asset server is not reachable. Requests send `Accept-Encoding: identity` and `User-Agent: htmlpdf/<version>`, no cookies; TLS certificates are always verified against the CA bundle embedded in the binary (Mozilla's, via `webpki-roots`; it ages with each release, and a bare image has no `/etc/ssl`). **Proxy environment variables (`HTTP_PROXY`, `HTTPS_PROXY`, `NO_PROXY`) are ignored**: a proxy would bypass the address checks. Each document has its own cache: a URL is requested once per document (failures included, with one warning), and a `batch` job never reuses another job's downloads.

Tests reach a local server through a hook that exists only in debug builds (`HTMLPDF_TEST_ALLOW_ADDR`, exempting exact `ip:port` pairs, and `HTMLPDF_TEST_CA_PEM`); `scripts/rust.sh build` fails if the release binary contains it.

## Fonts

- **Default: the embedded DejaVu set.** The binary carries DejaVu Sans, DejaVu Serif and DejaVu Sans Mono (regular, bold, italic or oblique, bold italic; 12 files, 5.1 MB, Bitstream Vera licence, `assets/fonts/dejavu/LICENSE-DejaVu.txt`) via `include_bytes!`, so plain HTML with no font configuration draws text, like dompdf. It adds about 5.4 MB to the binary (15.9 MB to 21.2 MB on aarch64 musl). The regular face of Sans is registered on every render; the bold, italic and bold italic faces of a family only when the HTML or CSS can ask for them (`font-weight`, `bold`, the `font` shorthand, `b`, `strong`, `th`, `h1`..`h6`; `font-style`, `italic`, `oblique`, `i`, `em`, `cite`, `var`, `dfn`, `address`), and Serif and Mono only when the document names them (or has `pre`/`code`/`kbd`/`samp`/`tt`), to keep the per-render setup small (each face is 0.6-0.7 MB that is neither copied nor parsed). PDFs only embed the glyphs used. Turn it off with `default_fonts: false`.
- **Helvetica, Arial, Helvetica Neue (since 2026-12-13).** These named families are drawn with the embedded Liberation Sans (Regular, Bold, Italic, Bold Italic; SIL OFL 1.1, 1.6 MB in the binary), which has Helvetica / Arial metrics: text wraps and wraps like in wkhtmltopdf (Nimbus Sans) and in Chrome on Linux (Liberation Sans). `"Helvetica Neue", Helvetica, Arial, sans-serif` and `font: 13px Arial` are rewritten to `"Liberation Sans"` in place; the generic `sans-serif` still means DejaVu Sans, so documents that never name Helvetica or Arial are unchanged. Liberation is registered only when the document names it (four faces, no cost otherwise). "office.greenway@example.com" at 13px: 136pt in Liberation Sans, 153pt in DejaVu Sans. Licence notice: `THIRD_PARTY_NOTICES.md`.
- **Generic families.** fulgur 0.41 has no API to say what `sans-serif` means, and its generic-family table is empty unless system fonts load (they cannot in a static binary), so a bare `sans-serif`, `serif` or `monospace` resolved to nothing and the text vanished (checked: with Pacifico registered and `font-family: sans-serif`, no text was drawn). So the binary rewrites the CSS before rendering: in `<style>` blocks, `style=""` attributes and linked stylesheets (which it inlines anyway), every `font-family` value and the `font` shorthand has `sans-serif`, `system-ui`, `ui-sans-serif`, `ui-rounded`, `cursive`, `fantasy` replaced by `"DejaVu Sans"`, `serif`, `ui-serif` by `"DejaVu Serif"`, `monospace`, `ui-monospace` by `"DejaVu Sans Mono"`; custom properties whose name contains `font` or `family` (Tailwind's `--font-sans`) get the same replacement; a `font-family` list that ends up without a DejaVu family gets one appended (Courier, Consolas, Menlo and similar choose Mono, Times, Georgia, Cambria choose Serif, everything else Sans), so `font-family: Arial` or an unregistered brand font still draws. `@font-face` blocks are left alone. The document default is `:where(html){font-family:"DejaVu Sans"}` (or `default_font` followed by DejaVu Sans), and `pre`, `code`, `kbd`, `samp`, `tt` get DejaVu Sans Mono the same zero-specificity way. Author fonts, the `fonts` option and `default_font` still win, because they are named first.
- **Not covered.** `@import`ed stylesheets (fulgur loads them itself, after this step), `font-family` set by an attribute or by SVG text (the SVG path loads its own fonts), and anything built by script. Replacing the `monospace` keyword by a family name also loses the browser quirk that makes `monospace` default to 13px, so a bare `<code>` renders at the inherited size, not 13px: set `font-size` if it matters. Note that dompdf's own `serif`/`sans-serif`/`monospace` map to the PDF core fonts (Times, Helvetica, Courier), not to DejaVu; here all three map to DejaVu so the output is embedded and has full Latin coverage.
- **Ligatures in text extraction.** Text drawn with DejaVu is correct on the page, but poppler's `pdftotext` loses the characters of `fi`, `fl`, `ff` ligatures ("Oficina" extracts as "Ofcina"). The same happens with the raw fulgur CLI and system DejaVu, so it is in the engine (ToUnicode of ligature glyphs), not in this layer; `font-variant-ligatures: none` does not change it. It affects copy and search of that text.
- **`@font-face` aliases follow the rule (Blitz 0.3).** `@font-face { font-family: "Brand"; src: url(Pacifico-Regular.ttf) }` plus `font-family: "Brand"` draws in Pacifico, as in Chrome (Blitz 0.2 matched family names from the font file only, so `"Brand"` fell back to DejaVu Sans; this is why the golden test `font_face_family_that_differs_from_the_font_file_name_is_reported` changed). htmlpdf still reports `font_family_mismatch` when the declared name differs from the file's own family name, because the font is registered under the file's name.
- **`system_fonts: true` is implemented here, not by the engine.** fulgur finds system fonts through fontconfig loaded with `dlopen`, which a static musl binary cannot do (it finds nothing, silently). So on Linux htmlpdf scans `/usr/share/fonts`, `/usr/local/share/fonts`, `~/.fonts` and `~/.local/share/fonts` for `ttf/otf/ttc/otc`, de-duplicates by real path and registers them, up to 128 MiB. The environment variable `HTMLPDF_SYSTEM_FONT_DIRS` (colon separated) replaces the directory list (Linux only; on macOS the engine uses the system's own font discovery). It does not read fontconfig configuration or aliases, so "sans-serif" resolves however the engine's generic-family fallback decides, not as `fc-match` would.
- On hosts without a fontconfig setup the engine emits an `engine` warning `Fallback to loading from known font dir paths.` whenever a document has images (its SVG code loads system fonts regardless of `system_fonts`). It is harmless.

## Workarounds for engine gaps

The JPEG fix below is done in htmlpdf's own code; the rest are fixes in patched copies of fulgur-blitz and blitz-dom, which since this release are built on **Blitz 0.3.0-beta.7** (a pre-release; Stylo 0.25, Taffy 0.16, Parley 0.14): border colours, margin-box alignment, `border-collapse: collapse`, page counters in `position: fixed` blocks, `rowspan` limits, repeated `tfoot`, row / group / column backgrounds, table column widths, running elements out of the flow, the trailing `<br>`, the footer reservation. `border-spacing`, `text-transform`, inline-block baselines and real `float` layout (text wrapping around left and right floats, `clear`, rows of floats that wrap, floats in table cells) now come from Blitz itself; `rust/patches/README.md` has the status of every patch and what is not covered. Known float gap: a paragraph that holds a float is not split at a page end (it moves to the next page with its float; Chrome splits it). Containers that hold only floats are drawn (checked against Chrome). Everything else that fulgur gets wrong is documented, not patched.

### Patched fulgur-blitz: per-side border colours

fulgur-blitz 0.41.0 paints every side of a box's border with the top border colour ([fulgur-rs/fulgur#906](https://github.com/fulgur-rs/fulgur/issues/906)), so a box with only a `border-bottom` or `border-left` came out in the wrong colour. htmlpdf builds against a vendored copy of the crate (`rust/patches/fulgur-blitz`, wired through `[patch.crates-io]` at the end of `Cargo.toml`) in which `BlockStyle` carries one colour per side and the border painter uses them. The change is in `rust/patches/series/fulgur-blitz/` (against the crates.io 0.41.0 `src/`); `rust/patches/README.md` says how the series is kept. The test `border_sides_are_stroked_in_their_own_colours` in `tests/golden.rs` checks the stroke colours in the PDF. To remove the patch, upgrade fulgur to a release that fixes the issue, delete the `[patch.crates-io]` section and `rust/patches/`; the test then guards the behaviour on the upstream engine.

### Patched fulgur-blitz: margin-box default alignment

fulgur-blitz 0.41.0 draws every `@page` margin box's text at the top-left of the box rectangle (the rectangles are right). CSS Paged Media 3 gives each box a default `text-align` (left, center or right for top/bottom boxes; center for the side boxes; right/left for the corners) and `vertical-align` (middle, except `left-top`/`right-top` top and `left-bottom`/`right-bottom` bottom). Without them `@top-center` showed at the left edge, `@bottom-right` at the left, and top boxes at the very top of the paper. This was first mis-reported as a `:right`-page bug; it affects every page. No upstream issue is known. In `MarginBoxRenderer::render_page` the final render wraps the box content in a column flex container of the box's height with those defaults; measurement is unchanged. An author `text-align` in the rule still wins (it sits on an inner div) and an author `vertical-align: top|middle|bottom` replaces the default. Guarded by `margin_boxes_use_their_default_alignment` in `tests/golden.rs`. Chrome draws margin boxes at the root font size while fulgur inherits the body's; that difference is not fixed.

### Patched fulgur-blitz: `border-collapse: collapse`

fulgur-blitz 0.41.0 ignores `border-collapse`: Blitz lays a table out as a grid of cells that each keep their own border box, so `td { border: 1px solid }` drew every shared edge twice (two lines 1px apart) and every row came out 1px taller than in Chrome. Stylo computes the property, nothing reads it. No upstream issue exists for the Blitz backend (fulgur-rs/fulgur#985 and #986 are about the separate Raikiri backend, which has its own collapse code).

The patch adds `src/table_collapse.rs`. After the first layout `blitz_adapter::resolve` calls it; it finds each `border-collapse: collapse` `<table>`, reads the borders of the cells, rows, row groups and the table from the computed styles, settles each grid line as CSS 2.1 section 17.6.2 does (hidden wins; then the wider border; then the style, double > solid > dashed > dotted > ridge > outset > groove > inset; then cell over row over row group over table; then the top or left cell), and writes the result into the `style` attribute of the table and of each row group, row and cell. Each side of a cell gets half of the line (Stylo snaps border widths to whole px, so a 1px line goes entirely to the cell below or right of it; a 3px line is split 1 + 2) in the winner's colour and style; the table keeps the other half of its outer borders; rows and row groups lose their borders; table padding goes. The document is then laid out a second time and nothing else changes: the existing border painter draws the halves, which meet as one line, and pagination (the repeated `thead`, the border closing a fragment) works on the new box sizes. The table is marked `data-fulgur-collapsed` so a later `resolve` does not redo it; tables that are not collapsed cost nothing.

Measured against Chrome (`rust/tests/fixtures/table-collapse.html`, an invoice with `thead`, 1px cell borders, a 3px table border, one red cell, a `tfoot` with `colspan`): the table is 162.0 CSS px tall, Chrome 161.3, unpatched 168.7; the row lines fall within 1 device px of Chrome's at 144 dpi (unpatched: 9 px off by the last row). For a bare 3 x 2 table the border lines land exactly where Chrome's do. Guarded by `collapsed_borders_are_one_line_per_shared_edge` (the Chrome geometry), `collapsed_borders_resolve_conflicts` and `collapsed_borders_hold_across_a_page_break` in `tests/golden.rs`, and by unit tests in `table_collapse.rs`.

Not handled:

- **`rowspan`** is handled since 2026-12-12 (see "Patched blitz-dom: `rowspan`" below); the collapse follows the same grid. A `colspan` / `rowspan` cell next to several cells takes the widest of their borders for the whole edge, not one border per segment.
- **Column borders** (`<col>`, `<colgroup>`) do not take part. `border-radius` on collapsed cells is ignored.
- **Author `!important` on a border property** (cell, row or table) beats the rewritten value, because the values are written as inline style; that side is then not collapsed.
- **Odd widths and alpha.** A 1px line sits wholly in one cell, Chrome splits it 0.5 + 0.5; the difference is half a pixel of line position. Where the two halves of a line meet, a viewer may show a faint seam at some zoom levels. A translucent border colour is painted once per half, so there is no overlap, but the join is the same colour only if both halves are.
- **Row rounding.** Blitz rounds cell sizes to whole px, so at some rows a 1px step or gap appears in the line; unpatched has the same step. Explicit cell `width` values ignore the border (a Blitz limitation, also in `border-collapse: separate`), so such tables are a few px narrower than Chrome's.
- **Separate tables**: `border-spacing` is implemented since 2026-12-12 (see "Patched blitz-dom: `border-spacing`" below); `collapse` ignores it, as in CSS.
- **Cost.** A collapsed table is laid out twice. Release build, aarch64, same machine: `invoice` 47 -> 53 ms, `report-50-fixed` 167 -> 190 ms, `table-20k` (385 pages) 5.3 -> 9.3 s.
- `tfoot` is repeated on every page since 2026-12-12 (see "Patched fulgur-blitz: repeated `tfoot`" below); the repeated footer keeps its collapsed borders.

Remove it with the same steps as the other patches when upstream fulgur-blitz honours `border-collapse`.

### Patched fulgur-blitz: page counters in `position: fixed` blocks

Added 2026-12-12. The dompdf header/footer idiom (`position: fixed` blocks in the page margin, `footer .pagenum:before { content: "Página " counter(page) " de " counter(pages) }`) printed only "Página": the rule was not recognised (single-colon `:before`, descendant selector) and `counter(page)` / `counter(pages)` only resolved inside `@page` margin boxes. The patch accepts those selectors and, when a fixed block prints the page counters, lays the document out a second time with one copy of that block per page, each with its own `page` and `pages`. Result on `report-50-fixed`: `Página 1 de 50` ... `Página 50 de 50` (dompdf prints `Página N de 0`). Cost: such a document is laid out twice (`report-50-fixed`: about 180 ms -> 300 ms). Details and limits: [`patches/README.md`](patches/README.md).

### `data:` images with no intrinsic-size layout (since 2026-12-13)

The engine reads the size of a local image from the file, but a `data:` image lives only in the asset bundle, so an `<img>` whose height depends on its own size (`width: 150px; height: auto`, `width="240"` alone, no size) had zero height and was not drawn (logos, stamps). The same workaround as for JPEG below now covers every `data:` raster (PNG, GIF, WebP, BMP): `aspect-ratio` plus, when the author gave neither attribute, `width="<w>"` only (the height follows the ratio, so `max-width` still scales proportionally). Test: `tests/golden.rs::data_uri_images_without_both_dimensions_use_their_intrinsic_size_and_ratio`, with Chrome's numbers. Details: [`patches/README.md`](patches/README.md).

### JPEG images with no intrinsic-size layout

Confirmed by `tests/golden.rs::fulgur_still_collapses_a_jpeg_that_only_has_a_css_width`, which drives the engine directly: an `<img>` of a JPEG whose height depends on the image's own size (`style="width:300px"`, `width="300"` alone, or no size at all) is laid out with zero height and not drawn. PNG and GIF size fine. With both a width and a height known from the author, it renders.

For every JPEG `<img>` found (local file or `data:`), htmlpdf reads the dimensions from the file header (`imagesize` crate) and:

1. adds `aspect-ratio: <w>/<h>` to the element's inline `style`, unless the style already has an `aspect-ratio`;
2. adds a `width="<w>"` attribute **only when the element has neither a `width` nor a `height`** (before 2026-12-13 it added `height` too, which distorted a `max-width: 100%` image).

Author values are never changed. Step 2 alone is not enough: with both attributes present, a CSS `width` still collapses the image (tested), which is the common case (`img.photo { width: 300px }`); the `aspect-ratio` is what fixes it, including `max-width`, `height`-only, percentage widths and class-based sizes. Nothing is reported. If fulgur fixes this upstream the regression test above fails, which is the signal to delete the JPEG part of `fix_intrinsic_size` in `src/assets.rs`.

### Patched blitz-dom: `border-spacing`

Added 2026-12-12. Blitz lays a table out as a grid and never read `border-spacing`, so `border-collapse: separate` tables (the default, with Blitz's own UA `table { border-spacing: 2px }`) had no space between cells. A vendored `blitz-dom` (`patches/blitz-dom`, patch series `patches/series/blitz-dom/`) maps the horizontal / vertical spacing to the grid gap and adds the same amounts to the table padding for the outer edge, matching Chrome's cell positions; `border-collapse: collapse` ignores it. Details and tests: [`patches/README.md`](patches/README.md). Not covered: percentage / calc padding on the table. Remove it when upstream Blitz honours `border-spacing`.

### Patched blitz-dom: `rowspan`

Added 2026-12-12. Blitz read `colspan` but gave every cell one row, so `rowspan` cells did not cover the rows below and the next row's cells slid under them. The vendored `blitz-dom` now keeps the HTML occupied-slot matrix (`rowspan="0"` and values past the row group are clamped to the group; a cell's `height` acts as a minimum), and `table_collapse.rs` builds the same grid, so collapsed borders are right. Matches Chrome's cell rectangles in both `separate` and `collapse` modes. A `rowspan` cell cut by a page break keeps its text once on the first page and the other cells in their columns; its continuation is not drawn on the later pages (Chrome splits it). Details and tests: [`patches/README.md`](patches/README.md).

### Patched fulgur-blitz: repeated `tfoot`

Added 2026-12-12. fulgur repeated a `thead` on every page a table spans but printed the `tfoot` once, after the last row; Chrome repeats it at the bottom of every page. `pagination_layout.rs` now reserves the footer's height on each page and paints the footer under that page's last body row (on the last page that is its natural place, so one-page tables are unchanged). Like Chrome it repeats only while the footer is at most a quarter of the page's content height and sits after every body row in the layout; otherwise the `tfoot` stays an ordinary group, printed once at the end. Rows per page and the footer's distance under the last row match Chrome (invoice fixture: R001-R033 / R034-R055, 19.5pt). Details and tests: [`patches/README.md`](patches/README.md).

### Patched fulgur-blitz: row, row group and column backgrounds

Added 2026-12-13. A `background` on `<tr>`, `<tbody>` / `<thead>` / `<tfoot>`, `<col>` or `<colgroup>` painted nothing, because Blitz gives those boxes no size. `src/table_background.rs` flattens their colours under each cell's own colour (CSS 2.1 17.5.1 order; translucent colours are composited) and writes it into the cell, so repeated headers, page breaks and collapsed borders keep working. Only colours are propagated, not images or gradients. Details and tests: [`patches/README.md`](patches/README.md).

### Patched blitz-dom: table column widths

Added 2026-12-13. Column widths came from the first row's percentages only, so tables with percentage columns were not as wide as their `width`, and columns narrower than their content overlapped the next. The vendored `blitz-dom` now computes them (`compute_table_layout`): min-content of every cell, percentage / fixed `width` of every row, the table's width (or shrink-to-fit for `width: auto`), the surplus shared like Chrome, and `table-layout: fixed` from the first row. Within 1px of Chrome's `getBoundingClientRect` in the cases tested. Not covered: `<col width>`, percentage padding. Details and numbers: [`patches/README.md`](patches/README.md).

### Patched fulgur-blitz: running elements leave the flow

Added 2026-12-13. An element with `position: running(name)` stayed in the Blitz layout, so everything after it was laid out below it and the first body line moved down by its height (a tall element used in `@page { @bottom-center { content: element(stub) } }` pushed the whole body down by its height). It is now hidden from the body after its HTML is stored for the margin box. With only `@bottom-center` generated its box spans the whole width between the page margins (css-page-3 5.3.2.2), which the margin-box code already did. Details: [`patches/README.md`](patches/README.md).

## Performance notes

One process renders one document, so the fixed cost of a process matters as much as the per-document work.

- **Allocator: mimalloc** (`#[global_allocator]` in `main.rs`; MIT, the binary stays static) replaces musl's malloc, which was a large share of a render.
- **Fonts** are shared with the engine instead of copied, and only the faces a document can use are registered (see Fonts).
- **Threads**: Stylo's parallel traversal is used for HTML of 400 KB or more, and inline layout construction runs on rayon's threads when 1000 or more layouts are pending; smaller documents stay on one thread.
- **No teardown**: the parsed document is leaked at the end of the layout (the process exits right after). `htmlpdf batch` drops each document instead, because a worker renders many.
- **The executable's location matters.** On Docker Desktop a binary run from a bind mount is paged in through virtiofs and starts much slower than one inside the image; put the binary in the image (`COPY --from=fellipesg/htmlpdf`), not on a mount.
- **Batch mode** (`htmlpdf batch`, see above) pays the process start, the binary page-in and the allocator warm-up once for many documents, and `--jobs` runs workers in parallel. The per-document work (parse, style, layout, PDF writing) and the font registration are not shared.

## Building and testing

Rust is not installed on the host; everything runs in Docker through `scripts/rust.sh` (cargo registry and target dirs live in named volumes, so rebuilds are incremental):

```bash
scripts/rust.sh test      # unit + integration + golden tests (glibc image, rust:1-trixie)
scripts/rust.sh build     # static musl release build -> bin/htmlpdf-linux-<arch>, prints `file` and `ldd`
scripts/rust.sh shell     # shell in the dev image
```

For distribution, `rust/Dockerfile` builds the same static binary into a `FROM scratch` image holding only `/htmlpdf` (published as `fellipesg/htmlpdf` on Docker Hub, mirrored to `ghcr.io/fellipesg/htmlpdf`, by `.github/workflows/htmlpdf-image.yml`); apps `COPY --from` it. The image also carries the licence and third-party notices (including the DejaVu fonts' licence) in `/licenses/`. `build` uses `rust:1-alpine` (`Dockerfile.build`), so it produces the host's architecture (aarch64 on Apple Silicon, x86_64 on Intel/CI). Cross-building x86_64 from arm64 is not set up; CI should build each architecture natively. macOS binaries come from CI. The binary has no runtime dependencies and was run in `debian:bookworm-slim` (glibc 2.36, where fulgur's own prebuilt binary does not start) and in `alpine`.

Tests: `tests/batch.rs` (batch: byte identity with `render`, failure isolation, per-job warnings, exit codes), `src/*.rs` unit tests (options, generic-family rewriting, embedded font registration, CLI parsing, CSS `url()` scanner, chroot, `<link>` inlining, data URIs, JPEG fix), `tests/cli.rs` (the built binary: exit codes, stdin/stdout, atomic output, `--strict`, JSON Lines on stderr), `tests/golden.rs` (fixture HTML to PDF to extracted text, fonts, images, page counts: accents, embedded font, images, a table across pages, `Página N de M` margin boxes, and the embedded fonts: DejaVu Sans with no configuration, every generic family and the `font` shorthand mapped, linked stylesheets and CSS variables, author fonts winning, `default_fonts: false`). The other tests pass `default_fonts: false` (via `base_options()`) so they stay deterministic on Pacifico. Fixtures are in `tests/fixtures/` (Pacifico is SIL OFL 1.1, licence next to it).

## Behaviour of fulgur 0.41 this tool had to account for

- (Before the Blitz 0.3 engine) the engine printed HTML parse errors with `println!`, on **stdout**; it no longer does. htmlpdf redirects fd 1 into a pipe while rendering and turns each line into an `engine` diagnostic.
- `AssetBundle` rejects keys over 4 KiB and files over 64 MiB; those surface as `engine` warnings (log records) or `asset_too_large`.
