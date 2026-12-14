<?php

return [

    /*
    | Path to the htmlpdf binary. Null finds `htmlpdf` on the PATH; in Docker:
    | COPY --from=ghcr.io/fellipesg/htmlpdf:0.3 /htmlpdf /usr/local/bin/htmlpdf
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

        // Remote URLs are never fetched; true only produces a warning.
        'remote_enabled' => false,

        // wkhtmltopdf-compatible page breaks: a forced break that would only add a
        // blank page (nothing placed since the previous forced break, e.g. an empty
        // div with both page-break-before and page-break-after: always) collapses
        // into one. Off by default, like Chrome.
        'collapse_adjacent_breaks' => env('RUSTPDF_COLLAPSE_ADJACENT_BREAKS', false),
    ],

];
