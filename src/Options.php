<?php

namespace RustPdf;

/**
 * Turns laravel-dompdf style option arrays into htmlpdf's options JSON keys.
 */
final class Options
{
    /** dompdf / laravel-dompdf names for htmlpdf keys. */
    private const ALIASES = [
        'defaultFont' => 'default_font',
        'default_font' => 'default_font',
        'isRemoteEnabled' => 'remote_enabled',
        'is_remote_enabled' => 'remote_enabled',
        'enable_remote' => 'remote_enabled',
        'allowedRemoteHosts' => 'allowed_remote_hosts',
        'defaultPaperSize' => 'paper',
        'default_paper_size' => 'paper',
        'defaultPaperOrientation' => 'orientation',
        'default_paper_orientation' => 'orientation',
    ];

    /**
     * dompdf settings with no htmlpdf counterpart. Dropped without a warning
     * so an existing config/dompdf.php can be reused as is.
     */
    private const DOMPDF_ONLY = [
        'fontDir', 'font_dir', 'fontCache', 'font_cache', 'tempDir', 'temp_dir',
        'logOutputFile', 'log_output_file', 'defaultMediaType', 'default_media_type',
        'fontHeightRatio', 'font_height_ratio', 'isPhpEnabled', 'is_php_enabled',
        'isJavascriptEnabled', 'is_javascript_enabled', 'isHtml5ParserEnabled',
        'is_html5_parser_enabled', 'isFontSubsettingEnabled', 'is_font_subsetting_enabled',
        'isPdfAEnabled', 'is_pdf_a_enabled', 'pdfBackend', 'pdf_backend',
        'pdflibLicense', 'pdflib_license', 'allowedProtocols', 'allowed_protocols',
        'artifactPathValidation',
        'artifact_path_validation', 'httpContext', 'http_context',
        'debugPng', 'debug_png', 'debugKeepTemp', 'debug_keep_temp', 'debugCss', 'debug_css',
        'debugLayout', 'debug_layout', 'debugLayoutLines', 'debug_layout_lines',
        'debugLayoutBlocks', 'debug_layout_blocks', 'debugLayoutInline', 'debug_layout_inline',
        'debugLayoutPaddingBox', 'debug_layout_padding_box', 'rootDir', 'root_dir',
    ];

    /**
     * @param  array<string, mixed>  $options
     * @return array<string, mixed>
     */
    public static function normalize(array $options): array
    {
        $out = [];

        foreach ($options as $key => $value) {
            if (in_array($key, self::DOMPDF_ONLY, true)) {
                continue;
            }

            $out[self::ALIASES[$key] ?? $key] = $value;
        }

        if (isset($out['allowed_remote_hosts']) && is_string($out['allowed_remote_hosts'])) {
            $out['allowed_remote_hosts'] = array_values(array_filter(array_map('trim', explode(',', $out['allowed_remote_hosts']))));
        }

        if (isset($out['chroot']) && is_string($out['chroot'])) {
            $out['chroot'] = [$out['chroot']];
        }

        if (isset($out['fonts']) && is_string($out['fonts'])) {
            $out['fonts'] = [$out['fonts']];
        }

        if (isset($out['orientation']) && is_string($out['orientation'])) {
            $out['orientation'] = strtolower($out['orientation']);
        }

        return $out;
    }

    /**
     * Drop unset (null) keys and empty lists, so htmlpdf's own defaults apply.
     *
     * @param  array<string, mixed>  $options
     * @return array<string, mixed>
     */
    public static function compact(array $options): array
    {
        return array_filter($options, fn ($value) => $value !== null && $value !== []);
    }
}
