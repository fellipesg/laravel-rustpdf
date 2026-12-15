# Migrating from laravel-dompdf

The API follows `barryvdh/laravel-dompdf`, so switching is mostly an import change.

| laravel-dompdf | laravel-rustpdf |
|---|---|
| `Barryvdh\DomPDF\Facade\Pdf` | `RustPdf\Facades\Pdf` |
| `loadView`, `loadHTML`, `loadFile`, `setPaper`, `setOption(s)`, `addInfo`, `setWarnings`, `output`, `save($path, $disk)`, `download`, `stream` | same names and arguments |
| `config/dompdf.php` `options` | `config/rustpdf.php` `options`. dompdf names (`defaultFont`, `isRemoteEnabled`, `defaultPaperSize`, `chroot`...) are translated, and dompdf-only settings (`fontDir`, `tempDir`, `isPhpEnabled`...) are ignored, so the array can be copied |
| `public_path` / `chroot` | same meaning: relative URLs resolve against `public_path` (default `public_path()`), and files may be read from it and from the `chroot` list (default `[base_path()]`). `<img src="{{ public_path('logo.png') }}">` works |
| `getDomPDF()`, `setEncryption()`, inline PHP, JavaScript | not available |

## Differences to know about

- **Fonts.** DejaVu Sans, Serif and Mono are embedded and `sans-serif`, `serif`, `monospace` map onto them, so text always draws; `Helvetica`, `Arial` and `Helvetica Neue` draw with the embedded Liberation Sans (Helvetica / Arial metrics). Other fonts come from `@font-face` (local files) or the `fonts` option. The family name is the one inside the font file, not the `@font-face` name; a mismatch is reported as `font_family_mismatch`. See [fonts.md](fonts.md).
- **Remote URLs are never fetched**, whatever `remote_enabled` says. Put assets on disk.
- **Layout.** The engine is a CSS engine with flexbox, grid and `@page` margin boxes rather than dompdf's own layout, so pages can break in different places. Check documents that rely on dompdf-specific behaviour. See [limitations.md](limitations.md).
- **Memory** grows with page count (about 1.4 MB per page) but lives in the `htmlpdf` process, not in PHP. `save($path)` without a disk lets the binary write the file, so the PDF never enters PHP memory.
- **The binary.** dompdf is a Composer dependency; here the `htmlpdf` binary must also be installed. See [installation.md](installation.md).

## Steps

1. `composer require rustpdf/laravel-rustpdf` and add the binary to your image.
2. Replace the `Barryvdh\DomPDF\Facade\Pdf` import with `RustPdf\Facades\Pdf`.
3. Copy the `options` array of `config/dompdf.php` into `config/rustpdf.php` (publish it with `php artisan vendor:publish --tag=rustpdf-config`).
4. Render your documents, read `$pdf->getWarnings()` and compare the output.
