# Known limitations

The engine is fulgur 0.41 on Blitz 0.3 (a pre-release). It is not a browser: results on your documents can differ from Chrome's, so look at the output before relying on it.

- **No JavaScript, no inline PHP.** Scripts in the HTML are not run.
- **Remote assets are opt-in and public-only.** With `remote_enabled` (off by default) images, stylesheets, `@import`s and fonts on `http(s)` hosts are fetched before rendering, with timeouts and size and count limits. Loopback, private, link-local and reserved addresses are always refused (also after a redirect), so an asset server inside your Docker network or VPC cannot be used; there is no opt-in for that. Environment proxies are ignored, certificates are checked against the CA bundle built into the binary, and failures are warnings (`asset_remote_*`, which `strict` turns into errors). A relative URL in your HTML is always a local path (there is no `base_url`). Your own app URLs (`asset()`, `url()`) never need this: they are mapped to `public_path()` files.
- **Floats.** `float: left | right` is laid out (text wraps around floats, `clear` works). A float across a page end moves to the next page together with its line, whereas Chrome keeps the following lines on the previous page. A paragraph that holds a float is split at a page end like any other, but the lines after the float follow it to the next page.
- **Tables.** A `rowspan` cell cut by a page break is not drawn on the following pages. `<col>` / `<colgroup>` borders do not take part in `border-collapse: collapse`. In a table of more than 10,000 rows, a `height` on the table is not distributed over its rows.
- **`background-clip: text`** and `border-area` are drawn as `border-box`.
- **Image formats.** PNG, JPEG, GIF and SVG. WebP and BMP are reported as a warning and not drawn. `srcset`, `<picture>` and `<base href>` are not handled.
- **Images with `width: auto; height: auto` and no size of their own.** The engine only knows the intrinsic size of an image file inside `base_path`. For a `data:` image, a remote one, or a file outside `base_path`, htmlpdf supplies the size (an `aspect-ratio` and a `width` hint), but a CSS `width: auto` (for example `img { width: auto; height: auto }` in a reset, with or without `max-height`) overrides that hint and the image is not drawn. Give such an image a `width` or a `height` in CSS, or put the file inside `base_path`.
- **`dpi`** is validated and ignored (the output is vector PDF).
- **Encryption** (`setEncryption()`) and dompdf's `getDomPDF()` are not available.
- **Windows** is not supported yet: there is no Windows binary, and `rustpdf:install-binary` stops on it. Use Docker or WSL.
- **Memory** grows with page count (about 1.4 MB per page), in the `htmlpdf` process.

The engine patches that the binary carries, and what each one fixes, are in [`rust/patches/README.md`](../rust/patches/README.md); the binary's own notes are in [`rust/README.md`](../rust/README.md).
