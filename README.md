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
COPY --from=ghcr.io/fellipesg/htmlpdf:0.5 /htmlpdf /usr/local/bin/htmlpdf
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
- **Engine limits** (fulgur 0.41 on Blitz 0.3): `float: left | right` is laid out (text wraps around floats, `clear` works), with one known difference: a float across a page end moves to the next page together with its line, whereas Chrome keeps the following lines on the previous page. A `rowspan` cell cut by a page break is not drawn on the following pages, and `background-clip: text` is drawn as `border-box`. Patches to the engine are described in [`rust/patches/README.md`](rust/patches/README.md).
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

## Many documents at once (batch)

Rendering 79 invoices as 79 `Pdf::...->save()` calls starts 79 processes. `Pdf::batch()` renders them from one `htmlpdf batch` process, in parallel, and each PDF is byte-identical to the one `save()` would write:

```php
use RustPdf\Facades\Pdf;

$result = Pdf::batch()
    ->setPaper('a4')                                   // options for every document
    ->collapseAdjacentBreaks()
    ->jobs(4)                                          // worker processes (default: CPU count)
    ->addView('invoices.show', ['invoice' => $a], storage_path('app/invoices/a.pdf'), id: 'a')
    ->addHtml($html, storage_path('app/invoices/b.pdf'), ['margin' => 10], id: 'b')   // options for this one
    ->addFile(resource_path('legacy/c.html'), storage_path('app/invoices/c.pdf'), id: 'c')
    ->run();

// or, from a list
$result = Pdf::batch(
    $invoices->map(fn ($i) => [
        'view' => 'invoices.show', 'data' => ['invoice' => $i],
        'output' => storage_path("app/invoices/{$i->id}.pdf"), 'id' => $i->id,
    ])->all()
)->run();

foreach ($result->failed() as $item) {
    Log::error("invoice {$item->id}: {$item->errorCode()} {$item->errorMessage()}");
}
$result->throwIfFailed();          // or throw a RenderException naming every failed document
```

- Documents are always written to files (`output` is required); the PDFs never enter PHP memory.
- `run()` returns a `BatchResult` (iterable, `count()`, `successful()`, `failed()`, `allSucceeded()`, `get($id)`) of `BatchItemResult`s in the order the documents were added, each with `ok`, `output`, `bytes`, `milliseconds`, `diagnostics` (that document's warnings, as `getWarnings()` gives for one document) and `errorCode()` / `errorMessage()`.
- **One failing document does not stop the others.** Only a failure of the process itself (binary missing, `timeout()` exceeded, bad arguments) throws `RenderException`.
- Without an `id` the position is used. Ids must be unique.
- Views and HTML are rendered by Blade in PHP, so the whole list is built in memory before the process starts; for tens of thousands of documents, run several batches of a few hundred.
- `timeout(seconds)` limits the whole batch (default: no limit; `rustpdf.timeout` is the per-document limit of single renders).

See [`rust/README.md`](rust/README.md#batch-mode) for the protocol.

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
