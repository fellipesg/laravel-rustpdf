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
- **Remote assets.** `isRemoteEnabled` is honoured now (off by default, as in dompdf 2+). Differences: only `http` and `https` are fetched (`allowedProtocols` is ignored, and `file://` is never read); `allowedRemoteHosts` is translated, but matching is exact (`example.com`) or by subdomain (`*.example.com`), not dompdf's looser matching, and it also applies to redirects; hosts that resolve to private, loopback or link-local addresses are always refused; environment proxies are ignored. Images, stylesheets, `@import` and fonts are fetched; failures are warnings. Your own `asset()` / `url()` URLs are mapped to files in `public_path()` before rendering (`local_app_urls`, on by default), so they work with `isRemoteEnabled` off.
- **Layout.** The engine is a CSS engine with flexbox, grid and `@page` margin boxes rather than dompdf's own layout, but the defaults follow dompdf's layout (see the next point). The remaining differences are listed in [limitations.md](limitations.md); check your documents.
- **Line height, `box-sizing` and margins.** To match dompdf's output, the package sends `line_height: dompdf` (dompdf's line boxes, and no CSS strut: a line is as tall as its tallest item), `box_sizing: dompdf` (dompdf has no `box-sizing`, every box is content-box, and its `body` has no default margin: an author `body { margin }` still applies) and `default_margin: 1.2cm` (dompdf's own stylesheet gives every page `@page { margin: 1.2cm }`; htmlpdf's is 20 mm) by default. The default margin only applies to the sides a document's `@page` rule leaves unset, as in dompdf. Set `RUSTPDF_LINE_HEIGHT=css` / `RUSTPDF_BOX_SIZING=css` / `RUSTPDF_DEFAULT_MARGIN=20mm`, or call `->lineHeight('css')` / `->boxSizing('css')` / `->defaultMargin('20mm')`, for the browser-like behaviour.
- **Memory** grows with page count (about 1.4 MB per page) but lives in the `htmlpdf` process, not in PHP. `save($path)` without a disk lets the binary write the file, so the PDF never enters PHP memory.
- **The binary.** dompdf is a Composer dependency; here the `htmlpdf` binary must also be installed. See [installation.md](installation.md).

## Steps

1. `composer require rustpdf/laravel-rustpdf` and add the binary to your image.
2. Replace the `Barryvdh\DomPDF\Facade\Pdf` import with `RustPdf\Facades\Pdf`.
3. Copy the `options` array of `config/dompdf.php` into `config/rustpdf.php` (publish it with `php artisan vendor:publish --tag=rustpdf-config`).
4. Render your documents, read `$pdf->getWarnings()` and compare the output. To compare it with what dompdf produced, make a baseline with laravel-dompdf before you switch (`php artisan rustpdf:snapshot pdf.invoice --from=dompdf`) and check against it afterwards (`php artisan rustpdf:snapshot --all --check`). See [snapshots.md](snapshots.md).
5. Pin the exact binary version (`fellipesg/htmlpdf:0.7.2`) and update it together with the package; see [installation.md](installation.md#pinning-the-version).
