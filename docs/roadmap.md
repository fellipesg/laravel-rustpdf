# Roadmap

What is still open. Nothing here is a promise or a date: order and scope can change, and an item moves once someone needs it. To ask for one, or to say that you depend on one, open an issue.

The engine (fulgur on Blitz 0.3, a pre-release) sets most of the limits; the current ones are listed in [limitations.md](limitations.md).

## Next

- **First release with standalone binaries.** `php artisan rustpdf:install-binary` downloads from a GitHub Release, and no release has them attached yet. The workflow that builds them (Linux and macOS, x86_64 and arm64) is in place.
- **Track the engine.** Move to newer fulgur and Blitz releases as they appear, and drop the local engine patches that upstream has taken. The patches and their status are in [`rust/patches/README.md`](../rust/patches/README.md).
- **Floats across page breaks.** Today a float at a page end moves to the next page with its line, and a paragraph that holds a float is not split. Chrome splits the paragraph.
- **Tables.** A `rowspan` cell cut by a page break is not drawn on the following pages, and `<col>` / `<colgroup>` borders are ignored with `border-collapse: collapse`.

## Later

- **Images.** `srcset`, `<picture>`, SVG `<image>` and `<use>` references, and WebP and BMP.
- **`<base href>`** and a `base_url` for relative URLs.
- **Remote assets from private networks.** An explicit opt-in for hosts that are refused today (loopback, private and link-local ranges), for asset servers inside a VPC or a Docker network.
- **`background-clip: text`** and `border-area`, which are drawn as `border-box`.
- **Large tables.** Distribute a `height` on the table over its rows in tables of more than 10,000 rows.
- **Package-level test coverage** for the remaining engine areas that are checked only on small documents (see the open gaps in [`rust/patches/README.md`](../rust/patches/README.md)).

## Not planned

- **JavaScript.** Scripts in the HTML are not run, and neither is inline PHP.
- **`setEncryption()`** and **`getDomPDF()`** from dompdf.
- **Windows binaries.** Use Docker or WSL.
- **Signed or notarized macOS binaries.** A binary downloaded by `rustpdf:install-binary` is not quarantined; one downloaded through a browser is, see [installation.md](installation.md).
- **Matching Chrome exactly.** The aim is close output for typical documents (invoices, reports, labels), not a browser.
