# laravel-rustpdf

HTML to PDF for Laravel, rendered by `htmlpdf`, a static Rust binary built on the [fulgur](https://github.com/fulgur-rs/fulgur) engine. The API is laravel-dompdf's, so switching is mostly an import change. Against dompdf and wkhtmltopdf it is faster, supports flexbox, grid, Tailwind v4 and `@page` margin boxes, and follows CSS page breaks: see the scorecard at the top of [`benchmarks/RESULTS.md`](benchmarks/RESULTS.md) and the rules in [`docs/viability.md`](docs/viability.md).

```php
use RustPdf\Facades\Pdf;

return Pdf::loadView('invoices.show', ['invoice' => $invoice])
    ->setPaper('a4', 'portrait')
    ->download("invoice-{$invoice->number}.pdf");
```

## Install

```bash
composer require rustpdf/laravel-rustpdf
php artisan vendor:publish --tag=rustpdf-config   # optional
```

The service provider and the `Pdf` alias are auto-discovered. The package runs the `htmlpdf` binary, which it finds on the `PATH` (or at `RUSTPDF_BINARY`). Add it to your app's image:

```dockerfile
COPY --from=ghcr.io/fellipesg/htmlpdf:0.3 /htmlpdf /usr/local/bin/htmlpdf
```

It is a single static file (about 23 MB, DejaVu and Liberation fonts included) with no runtime dependencies, so it works on Debian, Ubuntu and Alpine based images, amd64 and arm64. The image is built from `rust/Dockerfile` and published by `.github/workflows/htmlpdf-image.yml` when a `htmlpdf-v*` tag is pushed. Without Docker, `docker build -t htmlpdf rust/` and copy `/htmlpdf` out of it, or `scripts/rust.sh build` for `bin/htmlpdf-linux-<arch>`.

## Migrating from laravel-dompdf

| laravel-dompdf | here |
|---|---|
| `Barryvdh\DomPDF\Facade\Pdf` | `RustPdf\Facades\Pdf` |
| `loadView`, `loadHTML`, `loadFile`, `setPaper`, `setOption(s)`, `addInfo`, `setWarnings`, `output`, `save($path, $disk)`, `download`, `stream` | same names and arguments |
| `config/dompdf.php` `options` | `config/rustpdf.php` `options`. dompdf names (`defaultFont`, `isRemoteEnabled`, `defaultPaperSize`, `chroot`...) are translated, and dompdf-only settings (`fontDir`, `tempDir`, `isPhpEnabled`...) are ignored, so the array can be copied |
| `public_path` / `chroot` | same meaning: relative URLs resolve against `public_path` (default `public_path()`), and files may be read from it and from the `chroot` list (default `[base_path()]`). `<img src="{{ public_path('logo.png') }}">` works |
| `getDomPDF()`, `setEncryption()`, inline PHP, JavaScript | not available |

Differences to know about:

- **Fonts.** DejaVu Sans, Serif and Mono are embedded and `sans-serif`, `serif`, `monospace` map onto them, so text always draws; `Helvetica`, `Arial` and `Helvetica Neue` draw with the embedded Liberation Sans (Helvetica / Arial metrics). Other fonts come from `@font-face` (local files) or the `fonts` option. The family name is the one inside the font file, not the `@font-face` name; a mismatch is reported as `font_family_mismatch`.
- **Remote URLs are never fetched**, whatever `remote_enabled` says. Put assets on disk.
- **Engine gaps** (fulgur 0.41): `float` has no general layout in the engine (Blitz has none; a floated box is a block). Since 2026-12-13 a patched `blitz-dom` lays out one narrow shape exactly: a block (a table cell, a div, a `position: fixed` header) whose children are `float: left | right` boxes plus one line of content becomes a row (`<td>Name <span style="float:right">$5</span></td>`, a floated checkbox next to a `display: block; overflow: hidden` title). Text that wraps around a float, `clear`, rows of floats that wrap and floats in `::before` / `::after` containers keep the old layout (the floats are blocks). (`fi`/`fl`/`ff` ligatures used to lose characters in text extraction ("Ofcina"); since 2026-12-12 a patched fulgur-blitz keeps them.) (The dompdf `position: fixed` header/footer is repeated on every page, and since 2026-12-12 `counter(page)` / `counter(pages)` in its `:before` content print `Página N de M` through a patched fulgur-blitz; dompdf itself prints `de 0`.) (`border-collapse: collapse` used to draw doubled borders; a patched fulgur-blitz now collapses them, see [`rust/README.md`](rust/README.md#patched-fulgur-blitz-border-collapse-collapse) for what is and is not covered.) (`tfoot` was printed only once, at the end of a table; since 2026-12-12 it repeats at the bottom of every page, like `thead`, as in Chrome (only while it takes at most a quarter of the page).) (`rowspan` was ignored as well, so the next row's cells slid under the spanning cell; a patched `blitz-dom` implements it since 2026-12-12, except that a `rowspan` cell cut by a page break is not drawn on the following pages.) (`border-spacing` was ignored too, so separate tables had no gap between cells; since 2026-12-12 a patched `blitz-dom` honours it.) (A background on `<tr>`, a row group or `<col>` was not painted, so `tr { background: green; color: white }` gave white on white; since 2026-12-13 a patched fulgur-blitz copies it onto the cells.) (Table column widths ignored everything but the first row's percentages and could overlap; since 2026-12-13 a patched `blitz-dom` sizes columns by min-content, percentage / fixed `width` and the table width, and honours `table-layout: fixed`; the surplus is shared like Chrome, within 1px of its numbers in the cases tested.) (A `position: running()` element still took its height in the body flow and pushed the next content down; since 2026-12-13 it is out of the flow.) (Since 2026-12-13 a trailing `<br>` no longer adds a line, `text-transform` is applied, an `inline-block` badge makes room for its margin box, a `table-row-group` outside a table stacks its children (the package cards), and Helvetica / Arial use Liberation Sans.) (Since 2026-12-13 an `inline-block` that did not fit at the page end is moved to the next page instead of being dropped, `data:` images without both dimensions are drawn, and the cells of a table row that straddles the page end stay together; a continuation of a cut cell repeats its top padding, unlike Chrome.) Details: [`benchmarks/NOTES.md`](benchmarks/NOTES.md), [`benchmarks/visual-findings.md`](benchmarks/visual-findings.md).
- **Memory** grows with page count (about 1.4 MB per page) but lives in the `htmlpdf` process, not in PHP. `save($path)` without a disk lets the binary write the file, so the PDF never enters PHP memory.

## Warnings and errors

`htmlpdf` reports problems (a missing image, a file outside the chroot, an image format it cannot draw, an unknown option) as warnings and still writes the PDF. They are on the document after rendering:

```php
$pdf = Pdf::loadView('report', $data);
$pdf->save(storage_path('app/report.pdf'));

foreach ($pdf->getWarnings() as $warning) {
    Log::warning((string) $warning, $warning->fields);   // "[asset_not_found] img/logo.png: ..."
}
```

- `setWarnings(true)` (or `show_warnings` in the config) throws `RustPdf\Exceptions\RenderException` on any warning. `engine` warnings never throw: they are whatever the engine itself logs. Since the Blitz 0.3 engine it no longer reports HTML parse errors (misnested markup renders as before, without a warning).
- `setStrict()` (or `strict`) makes `htmlpdf` fail before rendering on any missing or refused asset.
- A failed render throws `RenderException` with `diagnosticCode` (`render_failed`, `invalid_option`, `timeout`...), `exitCode` and every `diagnostics` line. A missing binary throws `BinaryNotFoundException`.

The codes are listed in [`rust/README.md`](rust/README.md#diagnostics-stderr-is-json-lines).

### wkhtmltopdf-compatible page breaks

Documents written for wkhtmltopdf often have an empty `<div style="page-break-before: always; page-break-after: always">` between sections. wkhtmltopdf collapses the two breaks into one; Chrome and htmlpdf leave a blank page. `Pdf::loadView(...)->collapseAdjacentBreaks()`, `setOption('collapse_adjacent_breaks', true)`, `options.collapse_adjacent_breaks` in the config or `RUSTPDF_COLLAPSE_ADJACENT_BREAKS=true` in `.env` turn on the wkhtmltopdf behaviour: forced breaks with no content between them are one break. Off by default.

## Configuration

`config/rustpdf.php`: `binary`, `timeout` (seconds, default 120), `show_warnings`, `strict`, `public_path`, and `options` (`paper`, `orientation`, `margin`, `chroot`, `fonts`, `default_font`, `default_fonts`, `system_fonts`, `remote_enabled`, `collapse_adjacent_breaks`). Paper, orientation and margin left at `null` let the document's `@page` rule decide. All options are described in [`rust/README.md`](rust/README.md#options-json).

## Repository layout

| Path | What |
|---|---|
| `src/`, `config/`, `tests/` | The Laravel package |
| `rust/` | `htmlpdf`, the binary the package runs, and its contract (`rust/README.md`) |
| `benchmarks/` | The harness that compares htmlpdf with dompdf, wkhtmltopdf and Chrome |
| `docs/` | Engine evaluation and the viability bar |

## Tests

```bash
composer install
vendor/bin/phpunit          # package tests; the real-binary suite is skipped on macOS
scripts/php-test.sh         # everything, in Linux, against bin/htmlpdf-linux-<arch>
scripts/rust.sh test        # htmlpdf's own tests
```

## Changelog

See [CHANGELOG.md](CHANGELOG.md) for what changed in each release.

## License

MIT, see [LICENSE](LICENSE). The htmlpdf binary also embeds the DejaVu and Liberation fonts and the MPL-2.0 Stylo crates; their notices are in [rust/THIRD_PARTY_NOTICES.md](rust/THIRD_PARTY_NOTICES.md).
