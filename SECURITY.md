# Security Policy

## Supported versions

| Version | Supported |
|---|---|
| 0.5.x | Yes |
| < 0.5 | No |

The package and the `htmlpdf` binary are released together; upgrade both.

## Reporting a vulnerability

Please do not open a public issue. Report it privately through GitHub: <https://github.com/fellipesg/laravel-rustpdf/security/advisories/new>.

Include the affected versions, the smallest HTML or code that reproduces it, and the impact you see. You will get an answer as soon as it can be looked at, and a fix is released with an advisory crediting you unless you prefer not to be named.

## Threat surface

What to keep in mind when you render HTML that you did not write:

- `htmlpdf` does not run JavaScript or PHP in the document, and it never fetches remote URLs: `http:`, `https:` and `//` URLs are skipped with a warning, whatever `remote_enabled` says. The binary has no HTTP client.
- It does read local files that the document refers to (images, stylesheets, fonts). Reads are confined to the base directory (`public_path`, default `public_path()`) and the `chroot` list (default `[base_path()]`); a path outside them, including through `..` or a symlink, is refused with an `asset_outside_chroot` warning, and `setStrict()` turns that into a failed render. If you render untrusted HTML, narrow `chroot` to the directories the document needs, because the default allows reading under the whole application directory.
- Paths you pass to the `fonts` option and to `loadFile()` are trusted and not subject to the chroot: do not build them from user input.
- Blade views and HTML strings are rendered by PHP before they reach the binary; escape user data in your views as usual.
- A hostile document can still make a render slow or memory-hungry. The `timeout` option (default 120 seconds) kills a render that runs too long; set limits on the process or container as well.
