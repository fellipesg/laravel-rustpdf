# Usage

```php
use RustPdf\Facades\Pdf;
```

## Loading a document

```php
Pdf::loadView('invoices.show', ['invoice' => $invoice]);   // a Blade view
Pdf::loadHTML($html);                                      // an HTML string
Pdf::loadFile(resource_path('legacy/report.html'));        // an HTML file
```

Relative URLs in `loadView()` and `loadHTML()` resolve against `public_path()` (config `public_path`). `loadFile()` uses the file's own directory, unless `setBasePath()` was called.

## Output

```php
$pdf = Pdf::loadView('invoices.show', $data);

$pdf->download('invoice.pdf');                       // Content-Disposition: attachment
$pdf->stream('invoice.pdf');                         // inline
$pdf->output();                                      // the PDF as a string
$pdf->save(storage_path('app/invoice.pdf'));         // the binary writes the file; the PDF never enters PHP memory
$pdf->save('invoices/2026/1.pdf', 's3');             // through a Storage disk
```

`save($path)` without a disk lets `htmlpdf` write the file atomically. Memory use of a render grows with the page count (about 1.4 MB per page) but lives in the `htmlpdf` process, not in PHP.

## Options

```php
Pdf::loadView('report', $data)
    ->setPaper('a4', 'landscape')          // a paper keyword or [width_pt, height_pt]
    ->setOption('margin', '10mm 15mm')     // millimetres, or 1 to 4 CSS lengths
    ->setOptions(['default_font' => 'DejaVu Serif'])
    ->addInfo(['Title' => 'Report', 'Author' => 'Acme'])
    ->output();
```

Paper, orientation and margin left unset let the document's `@page` rule decide; set here, they override it. Options are the keys of `config/rustpdf.php` `options` and are all described in [`rust/README.md`](../rust/README.md#options-json). dompdf names (`defaultFont`, `isRemoteEnabled`, `defaultPaperSize`...) are accepted too.

### wkhtmltopdf-compatible page breaks

Documents written for wkhtmltopdf often have an empty `<div style="page-break-before: always; page-break-after: always">` between sections. wkhtmltopdf collapses the two breaks into one; Chrome and htmlpdf leave a blank page. `->collapseAdjacentBreaks()`, `setOption('collapse_adjacent_breaks', true)`, `options.collapse_adjacent_breaks` in the config or `RUSTPDF_COLLAPSE_ADJACENT_BREAKS=true` in `.env` turn on the wkhtmltopdf behaviour: forced breaks with no content between them count as one break. Off by default.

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
- `timeout` in the config (seconds, default 120, `RUSTPDF_TIMEOUT`) kills a render that takes longer.

The diagnostic codes are listed in [`rust/README.md`](../rust/README.md#diagnostics-stderr-is-json-lines).

## Assets

Local images, stylesheets and fonts are read from `public_path` and from the `chroot` directories (default `[base_path()]`), so `<img src="{{ public_path('logo.png') }}">` works. URLs of your own app (`asset('logo.png')`, `url('/img/x.png')`, anything under `config('app.url')`) in `<img src>`, `<link href>` and `url()` are replaced by the matching file in `public_path()` before rendering, with no network (`local_app_urls`, default on; a missing file or one outside `public_path()` keeps its URL). Other remote URLs (`http:`, `https:`, `//`) are fetched only with `remote_enabled` (`RUSTPDF_REMOTE_ENABLED`), from public hosts, within the `remote_*` limits; list the hosts you trust in `allowed_remote_hosts` (`example.com`, `*.example.com`). Blocked, failed or too slow fetches are warnings (`asset_remote_*`), errors with `strict`. Private networks and proxies are not supported; see [limitations.md](limitations.md). Fonts are covered in [fonts.md](fonts.md).

## Try your own document

```bash
php artisan rustpdf:try storage/app/invoice.html          # an HTML file
php artisan rustpdf:try invoices.show --data='{"number":"42"}'   # a Blade view
```

It renders the document with laravel-rustpdf and prints the wall time, the page count, the PDF size, the warnings and the peak PHP memory. For a file it writes `<file>.rustpdf.pdf` next to it; for a view, `storage/app/rustpdf-try/<view>.pdf`. If `barryvdh/laravel-dompdf` is installed, the same document is rendered with it too and both are shown side by side (`<file>.dompdf.pdf`); this needs no change to your `composer.json`.

| Option | Meaning |
|---|---|
| `--paper=a4` | Paper keyword. |
| `--orientation=portrait` | `portrait` or `landscape`. |
| `--data='{...}'` | JSON passed to a Blade view as its data. |
| `--output=path.pdf` | Where to write the laravel-rustpdf PDF. |
| `--no-dompdf` | Skip dompdf even when it is installed. |

Memory is the PHP process only: `htmlpdf` runs as its own process and does not report its memory. The page count is read from the PDF file (`htmlpdf` does not report it) and shows `unknown` if the file stores its page tree in a compressed stream. It is one run on one machine, so look at both PDFs before you decide.

## Many documents

See [batch.md](batch.md).
