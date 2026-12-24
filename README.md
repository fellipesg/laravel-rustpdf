# Laravel RustPDF

[![Latest version](https://img.shields.io/packagist/v/rustpdf/laravel-rustpdf.svg)](https://packagist.org/packages/rustpdf/laravel-rustpdf)
[![Tests](https://github.com/fellipesg/laravel-rustpdf/actions/workflows/tests.yml/badge.svg)](https://github.com/fellipesg/laravel-rustpdf/actions/workflows/tests.yml)
[![Rust](https://github.com/fellipesg/laravel-rustpdf/actions/workflows/rust.yml/badge.svg)](https://github.com/fellipesg/laravel-rustpdf/actions/workflows/rust.yml)
[![PHP](https://img.shields.io/badge/php-%5E8.2-777bb4.svg)](composer.json)
[![License](https://img.shields.io/github/license/fellipesg/laravel-rustpdf.svg)](LICENSE)

Convert HTML to PDF in Laravel. Rendering is done by `htmlpdf`, a single static Rust binary built on the [fulgur](https://github.com/fulgur-rs/fulgur) engine, and the API follows [laravel-dompdf](https://github.com/barryvdh/laravel-dompdf).

```php
use RustPdf\Facades\Pdf;

return Pdf::loadView('invoices.show', ['invoice' => $invoice])
    ->setPaper('a4', 'portrait')
    ->download("invoice-{$invoice->number}.pdf");
```

## When it fits

This package suits applications that render many or large documents from Blade views and want to keep the look of their laravel-dompdf output.

- You use laravel-dompdf and want to keep your code and your layout. The API is the same, so the change is the import. By default the output follows dompdf's layout (its line heights, its box sizing, table rows kept whole), so existing templates keep their look. To prove it for your own templates, pin them with [PDF snapshots](docs/snapshots.md): render once with dompdf, switch, and compare.
- It is faster and does not run out of memory. In the benchmark, 100 invoices take 0.92 s as a loop and 0.33 s with `Pdf::batch()`, against 13.2 s for dompdf. On a 20,000-row table (`table-20k`) laravel-rustpdf finishes in 3.5 s and 364 pages, while dompdf was killed by the out-of-memory killer and the Chromium-based packages ran out of memory inside the 4 GB cap.
- You do not want Chrome, Node or wkhtmltopdf in your image. The renderer is one static binary added with a single `COPY` line, and a small document uses about 60 MB in its largest process.
- With `RUSTPDF_BOX_SIZING=css` and `RUSTPDF_LINE_HEIGHT=css` (the browser model) it also renders modern CSS that dompdf does not support, such as flexbox, grid or Tailwind CSS v4 output. In that mode, on the `tailwind` document the page-1 RMSE against Chrome is 0.034, against 0.30 for dompdf and wkhtmltopdf, and 13 of 13 checks pass, against 7 or 8 of 13 (measured with htmlpdf 0.5.1, which had only the browser model; see `benchmarks/RESULTS.md`). With the default dompdf model a Tailwind or `border-box` layout renders as dompdf would, so boxes with padding grow. If your templates are written for Tailwind, switch to `css`.

It is not the right fit if you need JavaScript, remote assets from internal hosts, or complex floats across page breaks; see [docs/limitations.md](docs/limitations.md). It is also not the right fit if you need PDF/A, PDF/UA (tagged, accessible PDF) or ZUGFeRD / Factur-X e-invoices: [Fagus](https://github.com/nforst/fagus) renders like Chrome and writes those. For output identical to Chrome, look at [spatie/laravel-pdf](https://github.com/spatie/laravel-pdf) or [Browsershot](https://github.com/spatie/browsershot).

The method and the full tables are in [Benchmarks](#benchmarks).

## Features

- dompdf-compatible layout by default: dompdf's line heights and box model, and table rows kept whole across pages.
- Flexbox, grid, `@page` margin boxes (headers, footers, page counters) and CSS page breaks, `thead` / `tfoot` repeated on every page. Tailwind CSS v4 output needs the `css` model (`RUSTPDF_BOX_SIZING=css`, `RUSTPDF_LINE_HEIGHT=css`).
- Embedded DejaVu and Liberation fonts, so text draws on any machine; your own fonts through `@font-face` or the `fonts` option.
- PDF snapshots for your own templates: `assertPdfMatchesSnapshot()` and `php artisan rustpdf:snapshot` fail with a readable diff when text, positions or page breaks change, against a dompdf baseline or a previous render. See [docs/snapshots.md](docs/snapshots.md).
- Output is written by the binary straight to a file, so large PDFs do not pass through PHP memory.
- `Pdf::batch()` for many documents in parallel from one process.
- dompdf-compatible method names and options.

## Requirements

- PHP 8.2 or newer
- Laravel 12 or 13 (Laravel 11 is still allowed by `composer.json` but no longer tested, as it is past its security support)
- The `htmlpdf` binary (Linux or macOS, x86_64 or arm64; Windows is not supported yet; see below). It has no runtime dependencies, and there is no Node, Chrome or wkhtmltopdf to install.

## Installation

```bash
composer require rustpdf/laravel-rustpdf
php artisan vendor:publish --tag=rustpdf-config   # optional
```

The service provider and the `Pdf` alias are auto-discovered. Add the binary to your application's image:

```dockerfile
COPY --from=fellipesg/htmlpdf:0.8.0 /htmlpdf /usr/local/bin/htmlpdf
```

Pin the exact version in production and CI: `0.8.0` stays the same, while `0.8` follows every 0.8.x release. Update the binary together with the package and your [PDF snapshots](docs/snapshots.md). `php artisan rustpdf:install-binary` installs the exact version the package expects.

For local development on macOS or Linux without Docker, the package can download the binary for your machine, check it against the release's `SHA256SUMS` and put it in `bin/htmlpdf`:

```bash
php artisan rustpdf:install-binary
# then set RUSTPDF_BINARY=/path/to/bin/htmlpdf in .env (the command prints the line)
```

This needs a GitHub Release with binaries for the version the package expects, which exists from htmlpdf 0.6.0 on (not for 0.5.1 and earlier). Docker `COPY` stays the recommended way for production. Nothing is downloaded unless you run the command.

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

`config/rustpdf.php` has `binary` (`RUSTPDF_BINARY`), `timeout` (seconds, default 120), `show_warnings`, `strict`, `public_path`, and `options`: `paper`, `orientation`, `margin`, `chroot`, `fonts`, `default_font`, `default_fonts`, `system_fonts`, `remote_enabled` (with `allowed_remote_hosts` and the `remote_*` limits), `local_app_urls`, `collapse_adjacent_breaks`, `line_height`, `box_sizing` and `default_margin`. `default_margin` is `1.2cm` by default (`RUSTPDF_DEFAULT_MARGIN`, or `->defaultMargin('20mm')` per document): the margin of a page whose document sets no `@page { margin }`, side by side, like dompdf's own `@page { margin: 1.2cm }`; `margin` overrides it. `box_sizing` is `dompdf` by default (`RUSTPDF_BOX_SIZING`, or `->boxSizing('css')` per document): `box-sizing` is ignored and every box is content-box, as in dompdf 3.1.4, which does not implement it; `css` honours it. `line_height` is `dompdf` by default (`RUSTPDF_LINE_HEIGHT`, or `->lineHeight('css')` per document): text lines are sized and placed like dompdf 3.1.4, so existing documents keep their row heights and line pitch; `css` is the browser model, about 25% tighter. Paper, orientation and margin left at `null` let the document's `@page` rule decide. Every option is described in [`rust/README.md`](rust/README.md#options-json).

Relative URLs resolve against `public_path()`, and local files may be read from it and from the `chroot` list (default `[base_path()]`).

## Migrating from laravel-dompdf

Change the import from `Barryvdh\DomPDF\Facade\Pdf` to `RustPdf\Facades\Pdf`: `loadView`, `loadHTML`, `loadFile`, `setPaper`, `setOption(s)`, `addInfo`, `output`, `save`, `download` and `stream` keep their names and arguments, and the `options` array of `config/dompdf.php` can be copied (dompdf names are translated, dompdf-only settings are ignored). `getDomPDF()`, `setEncryption()`, inline PHP and JavaScript are not available. Details in [docs/migrating-from-dompdf.md](docs/migrating-from-dompdf.md).

## Known limitations

- Remote URLs (`http:`, `https:`) are fetched only with `remote_enabled` (off by default), from public hosts only: internal asset servers are unreachable and environment proxies are ignored. URLs of your own app (`asset()`, `url()`) are replaced by the file in `public_path()` and need no network. Without `remote_enabled`, assets must be local files or `data:` URIs.
- No JavaScript. Images are PNG, JPEG, GIF and SVG.
- Floats that cross a page end, and a `rowspan` cell cut by a page break, differ from Chrome; `background-clip: text` is drawn as `border-box`.
- The engine (fulgur 0.41 on Blitz 0.3) is a pre-release stack: check the output of your own documents.

The full list is in [docs/limitations.md](docs/limitations.md); fonts are in [docs/fonts.md](docs/fonts.md).

What is planned, and what is not, is in [docs/roadmap.md](docs/roadmap.md).

## Benchmarks

Rendering an invoice and 100 invoices to 100 files, through each package's own Laravel API (median of 3 rounds, seconds; lower is better):

| Package | Invoice, cold (one `artisan` process) | 100 invoices, one PHP process |
|---|---|---|
| laravel-rustpdf, `Pdf::batch()->jobs(4)` (4 workers, see below) | n/a | 0.33 |
| laravel-rustpdf, loop | 0.12 | 0.92 |
| barryvdh/laravel-dompdf | 0.27 | 13.2 |
| barryvdh/laravel-snappy (wkhtmltopdf) | 0.37 | 26.8 |
| spatie/browsershot | 1.02 | 90.9 |
| spatie/laravel-pdf | 0.96 | 97.4 |

The 0.33 s uses 4 worker processes, while the other packages render one document at a time, so it is not a like-for-like figure. The loop (0.92 s) is the like-for-like comparison with them.

Measured on an Apple M1 Pro in Docker (4 CPUs, 4 GB), PHP 8.4, Laravel 12.77, htmlpdf 0.5.1, dompdf 3.1.2, snappy 1.0.5, Browsershot 5.5.4 and laravel-pdf 2.14.0. Cold times include booting `artisan` (about 0.1 s). Numbers depend on the hardware and the document; the full tables (eight documents, memory, fidelity checks against Chrome) and the method are in [benchmarks/laravel-packages/RESULTS.md](benchmarks/laravel-packages/RESULTS.md), and the engine-level comparison with Chrome and wkhtmltopdf is in [benchmarks/RESULTS.md](benchmarks/RESULTS.md).

These figures come from the benchmark's own documents on one machine. To check your own template, run `php artisan rustpdf:try invoice.html` (see [Try your own document](docs/usage.md#try-your-own-document)).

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
