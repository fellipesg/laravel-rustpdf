<?php

return [

    /*
    | Path to the htmlpdf binary. Null finds `htmlpdf` on the PATH; in Docker:
    | COPY --from=fellipesg/htmlpdf:0.8.0 /htmlpdf /usr/local/bin/htmlpdf
    */
    'binary' => env('RUSTPDF_BINARY'),

    /*
    | Seconds a render may take before the process is killed. Null disables it.
    */
    'timeout' => env('RUSTPDF_TIMEOUT', 120),

    /*
    | Throw a RenderException when htmlpdf reports a warning (a missing image,
    | a font it cannot use, a remote URL it skipped...). `engine` warnings are
    | never thrown: fulgur prints them for ordinary HTML parse errors.
    | Warnings are always available from Pdf::getWarnings().
    */
    'show_warnings' => false,

    /*
    | Pass --strict to htmlpdf: any asset_* warning (missing image or font,
    | file outside the chroot) fails the render before anything is written.
    */
    'strict' => false,

    /*
    | Directory relative URLs in loadView()/loadHTML() resolve against, and the
    | first directory assets may be read from. Null means public_path().
    | loadFile() uses the file's own directory unless setBasePath() was called.
    */
    'public_path' => null,

    /*
    | Options passed to htmlpdf (rust/README.md, "Options JSON"). dompdf names
    | such as defaultFont, isRemoteEnabled or defaultPaperSize are accepted
    | too, and dompdf-only settings (fontDir, tempDir, isPhpEnabled...) are
    | ignored, so an existing config/dompdf.php "options" array can be copied.
    */
    'options' => [

        // A dompdf paper keyword (a4, letter, legal...) or [width_pt, height_pt].
        // Null lets the document's @page { size } decide.
        'paper' => null,

        'orientation' => 'portrait',

        // Number (mm) or CSS lengths ("10mm 15mm"). Null: @page decides.
        'margin' => null,

        // Extra directories assets may be read from, like dompdf's chroot.
        // Absolute paths such as public_path('img/logo.png') or
        // storage_path(...) must live in public_path or one of these.
        'chroot' => [base_path()],

        // Font files or directories to register (ttf, otf, ttc, woff2).
        'fonts' => [],

        'default_font' => null,

        // The binary embeds DejaVu Sans/Serif/Mono and maps the generic
        // families (sans-serif, serif, monospace) onto them.
        'default_fonts' => true,

        'system_fonts' => false,

        // Fetch http(s) images, stylesheets and fonts while rendering. Off by default.
        // Only public hosts are contacted (loopback, private and link-local
        // addresses are always refused, redirects included), with the limits
        // below. Environment proxies are ignored. See rust/README.md.
        'remote_enabled' => env('RUSTPDF_REMOTE_ENABLED', false),

        // Hosts remote_enabled may contact: 'example.com' (exactly that host)
        // or '*.example.com' (its subdomains). Empty means any public host.
        // Also applied to every redirect target. dompdf's allowedRemoteHosts
        // is accepted too.
        'allowed_remote_hosts' => [],

        // Seconds per remote asset (redirects included) and for all of one
        // document; bytes per asset; assets per document; redirects per asset;
        // parallel downloads.
        'remote_timeout' => 10,
        'remote_total_timeout' => 30,
        'remote_max_bytes' => 10 * 1024 * 1024,
        'remote_max_assets' => 50,
        'remote_max_redirects' => 3,
        'remote_concurrency' => 4,

        // URLs of this application (config('app.url'), url(), asset()) in
        // <img src>, <link href> and url() are replaced by the matching file
        // in public_path() before rendering, so asset('logo.png') needs no
        // network even with remote_enabled off. A file outside public_path()
        // or a missing one leaves the URL as it is.
        'local_app_urls' => true,

        // wkhtmltopdf-compatible page breaks: a forced break that would only add a
        // blank page (nothing placed since the previous forced break, e.g. an empty
        // div with both page-break-before and page-break-after: always) collapses
        // into one. Off by default, like Chrome.
        'collapse_adjacent_breaks' => env('RUSTPDF_COLLAPSE_ADJACENT_BREAKS', false),

        // How text lines are sized and placed. 'dompdf' (the default: this package is a
        // drop-in for barryvdh/laravel-dompdf) gives the line boxes dompdf 3.1.4 draws, so a
        // table of 9pt rows has the row heights, and a page the same number of lines, as before
        // the switch. 'css' is the browser's model (Chrome's line-height: normal, whole-pixel
        // lines), about 25% tighter for the same HTML.
        'line_height' => env('RUSTPDF_LINE_HEIGHT', 'dompdf'),

        // Whether `box-sizing` is honoured. dompdf 3.1.4 does not implement it: every box is
        // content-box, even under `* { box-sizing: border-box }`. 'dompdf' (the default) does the
        // same, so width and height keep meaning the content box; 'css' honours the property.
        'box_sizing' => env('RUSTPDF_BOX_SIZING', 'dompdf'),

        // The page margin of a document with no `@page { margin }` of its own (number = mm, or
        // 1 to 4 CSS lengths like 'margin'). dompdf 3.1.4's user-agent stylesheet gives every
        // page `@page { margin: 1.2cm }`, so this is the default here: the same usable width and
        // page breaks as dompdf. Applied side by side, as in dompdf: `@page { margin-top: 2cm }`
        // keeps 1.2cm on the other three sides. 'margin' above overrides it. Set null (or
        // RUSTPDF_DEFAULT_MARGIN=20mm) for htmlpdf's own 20mm.
        'default_margin' => env('RUSTPDF_DEFAULT_MARGIN', '1.2cm'),
    ],

    /*
    | PDF snapshots (RustPdf\Testing\InteractsWithPdfSnapshots and `php artisan rustpdf:snapshot`).
    |
    | `path`: the directory the baselines are written to.
    |
    | `documents`: what `rustpdf:snapshot --all` reads. A list of entries:
    |   'view'    the Blade view name (required)
    |   'data'    the view data: the path of a JSON file, of a PHP file that returns an array, an array, or null
    |   'name'    the snapshot name; default: the view name with dots replaced by dashes
    |   'options' the assertion options (max_dx, max_dy, visual, checks...), plus 'from' => 'rustpdf'|'dompdf'
    |             (alias 'source'), the renderer and baseline source for this entry (default: --from, else rustpdf)
    |
    |   ['view' => 'pdf.invoice', 'data' => base_path('tests/fixtures/invoice.php'), 'name' => 'invoice', 'options' => []],
    */
    'snapshots' => [
        'path' => base_path('tests/__snapshots__/rustpdf'),
        'documents' => [],
    ],

];
