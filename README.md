# Laravel RustPDF

[![Latest version](https://img.shields.io/packagist/v/rustpdf/laravel-rustpdf.svg)](https://packagist.org/packages/rustpdf/laravel-rustpdf)
[![Tests](https://github.com/fellipesg/laravel-rustpdf/actions/workflows/tests.yml/badge.svg)](https://github.com/fellipesg/laravel-rustpdf/actions/workflows/tests.yml)
[![PHP](https://img.shields.io/badge/php-%5E8.2-777bb4.svg)](composer.json)
[![License](https://img.shields.io/github/license/fellipesg/laravel-rustpdf.svg)](LICENSE)

Convert HTML to PDF in Laravel. Rendering is done by `htmlpdf`, a single static Rust binary built on the [fulgur](https://github.com/fulgur-rs/fulgur) engine, and the API follows [laravel-dompdf](https://github.com/barryvdh/laravel-dompdf).

```php
use RustPdf\Facades\Pdf;

return Pdf::loadView('invoices.show', ['invoice' => $invoice])
    ->setPaper('a4', 'portrait')
    ->download("invoice-{$invoice->number}.pdf");
```

## Features

- Flexbox, grid, Tailwind CSS v4 output, `@page` margin boxes (headers, footers, page counters) and CSS page breaks, `thead` / `tfoot` repeated on every page.
- Embedded DejaVu and Liberation fonts, so text draws on any machine; your own fonts through `@font-face` or the `fonts` option.
- Output is written by the binary straight to a file, so large PDFs do not pass through PHP memory.
- `Pdf::batch()` for many documents in parallel from one process.
- dompdf-compatible method names and options.

## Requirements

- PHP 8.2 or newer
- Laravel 12 or 13 (Laravel 11 is still allowed by `composer.json` but no longer tested, as it is past its security support)
- The `htmlpdf` binary (Linux, amd64 or arm64; see below). It has no runtime dependencies, and there is no Node, Chrome or wkhtmltopdf to install.

## Installation

```bash
composer require rustpdf/laravel-rustpdf
php artisan vendor:publish --tag=rustpdf-config   # optional
```

The service provider and the `Pdf` alias are auto-discovered. Add the binary to your application's image:

```dockerfile
COPY --from=ghcr.io/fellipesg/htmlpdf:0.5 /htmlpdf /usr/local/bin/htmlpdf
```

The package finds `htmlpdf` on the `PATH`, or at the path in `RUSTPDF_BINARY`. More ways to get the binary (building it yourself, image tags) are in [docs/installation.md](docs/installation.md).

## Usage

```php
Pdf::loadView('invoices.show', $data);        // a Blade view
Pdf::loadHTML($html);                         // an HTML string
Pdf::loadFile(resource_path('report.html'));  // an HTML file

$pdf->download('invoice.pdf');                // or ->stream(), ->output(), ->save($path, $disk = null)
```

Options chain on the document:

```php
Pdf::loadView('report', $data)
    ->setPaper('a4', 'landscape')
    ->setOption('margin', '10mm 15mm')
    ->addInfo(['Title' => 'Report'])
    ->save(storage_path('app/report.pdf'));
```

Problems such as a missing image do not stop the render; they are returned by `$pdf->getWarnings()`, or thrown with `setWarnings(true)` / `setStrict()`. A failed render throws `RustPdf\Exceptions\RenderException`.

To render many documents at once, `Pdf::batch()` runs them from one process, in parallel:

```php
$result = Pdf::batch()
    ->setPaper('a4')
    ->jobs(4)
    ->addView('invoices.show', ['invoice' => $a], storage_path('app/invoices/a.pdf'), id: 'a')
    ->addView('invoices.show', ['invoice' => $b], storage_path('app/invoices/b.pdf'), id: 'b')
    ->run();

$result->throwIfFailed();
```

See [docs/usage.md](docs/usage.md) and [docs/batch.md](docs/batch.md).

## Configuration

```bash
php artisan vendor:publish --tag=rustpdf-config
```

`config/rustpdf.php` has `binary` (`RUSTPDF_BINARY`), `timeout` (seconds, default 120), `show_warnings`, `strict`, `public_path`, and `options`: `paper`, `orientation`, `margin`, `chroot`, `fonts`, `default_font`, `default_fonts`, `system_fonts`, `remote_enabled` and `collapse_adjacent_breaks`. Paper, orientation and margin left at `null` let the document's `@page` rule decide. Every option is described in [`rust/README.md`](rust/README.md#options-json).

Relative URLs resolve against `public_path()`, and local files may be read from it and from the `chroot` list (default `[base_path()]`).

## Migrating from laravel-dompdf

Change the import from `Barryvdh\DomPDF\Facade\Pdf` to `RustPdf\Facades\Pdf`: `loadView`, `loadHTML`, `loadFile`, `setPaper`, `setOption(s)`, `addInfo`, `output`, `save`, `download` and `stream` keep their names and arguments, and the `options` array of `config/dompdf.php` can be copied (dompdf names are translated, dompdf-only settings are ignored). `getDomPDF()`, `setEncryption()`, inline PHP and JavaScript are not available. Details in [docs/migrating-from-dompdf.md](docs/migrating-from-dompdf.md).

## Known limitations

- Remote URLs (`http:`, `https:`) are never fetched; assets must be local files or `data:` URIs.
- No JavaScript. Images are PNG, JPEG, GIF and SVG.
- Floats that cross a page end, and a `rowspan` cell cut by a page break, differ from Chrome; `background-clip: text` is drawn as `border-box`.
- The engine (fulgur 0.41 on Blitz 0.3) is a pre-release stack: check the output of your own documents.

The full list is in [docs/limitations.md](docs/limitations.md); fonts are in [docs/fonts.md](docs/fonts.md).

## Benchmarks

Rendering an invoice and 100 invoices to 100 files, through each package's own Laravel API (median of 3 rounds, seconds; lower is better):

| Package | Invoice, cold (one `artisan` process) | 100 invoices, one PHP process |
|---|---|---|
| laravel-rustpdf, `Pdf::batch()->jobs(4)` | n/a | 0.33 |
| laravel-rustpdf, loop | 0.12 | 0.92 |
| barryvdh/laravel-dompdf | 0.27 | 13.2 |
| barryvdh/laravel-snappy (wkhtmltopdf) | 0.37 | 26.8 |
| spatie/browsershot | 1.02 | 90.9 |
| spatie/laravel-pdf | 0.96 | 97.4 |

Measured on an Apple M1 Pro in Docker (4 CPUs, 4 GB), PHP 8.4, Laravel 12.77, htmlpdf 0.5.1, dompdf 3.1.2, snappy 1.0.5, Browsershot 5.5.4 and laravel-pdf 2.14.0. Cold times include booting `artisan` (about 0.1 s). Numbers depend on the hardware and the document; the full tables (eight documents, memory, fidelity checks against Chrome) and the method are in [benchmarks/laravel-packages/RESULTS.md](benchmarks/laravel-packages/RESULTS.md), and the engine-level comparison with Chrome and wkhtmltopdf is in [benchmarks/RESULTS.md](benchmarks/RESULTS.md).

## Testing

```bash
composer install
vendor/bin/phpunit
```

The package tests use a stand-in for the binary, so they need no `htmlpdf`. The suite that drives the real binary runs when one is available (see [CONTRIBUTING.md](CONTRIBUTING.md)).

## Changelog

See [CHANGELOG.md](CHANGELOG.md) for what changed in each release.

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md).

## Security

To report a vulnerability, see [SECURITY.md](SECURITY.md).

## Credits

- [fulgur](https://github.com/fulgur-rs/fulgur), the HTML-to-PDF engine this package builds on
- [Blitz](https://github.com/DioxusLabs/blitz) with [Stylo](https://github.com/servo/stylo), [Taffy](https://github.com/DioxusLabs/taffy) and [Parley](https://github.com/linebender/parley), which parse, style and lay out the HTML
- [barryvdh/laravel-dompdf](https://github.com/barryvdh/laravel-dompdf), whose API this package follows

## License

MIT, see [LICENSE](LICENSE). The `htmlpdf` binary also embeds the DejaVu and Liberation fonts and the MPL-2.0 Stylo crates; their notices are in [rust/THIRD_PARTY_NOTICES.md](rust/THIRD_PARTY_NOTICES.md).
