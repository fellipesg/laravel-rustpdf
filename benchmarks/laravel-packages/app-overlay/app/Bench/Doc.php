<?php

namespace App\Bench;

/**
 * Helpers shared by every adapter: the document's own @page margin (mm), if it declares one.
 */
final class Doc
{
    /**
     * The first `@page { margin: ... }` of the document in millimetres [top, right, bottom, left], or null.
     * Only mm values are understood (every fixture uses mm); anything else counts as "not declared".
     *
     * @return array{0: float, 1: float, 2: float, 3: float}|null
     */
    public static function pageMargin(string $html, ?string $dir = null): ?array
    {
        // Local linked stylesheets count as part of the document (tailwind.html declares its @page in assets/tailwind.css).
        if ($dir !== null && preg_match_all('/<link\b[^>]*\bhref="([^"]+\.css)"[^>]*>/i', $html, $links)) {
            foreach ($links[1] as $href) {
                $file = $dir . '/' . $href;
                if (! preg_match('#^[a-z]+://#i', $href) && is_file($file)) {
                    $html .= "\n" . file_get_contents($file);
                }
            }
        }
        if (! preg_match('/@page\s*(?:[:\w-]*)\s*\{([^}]*)\}/s', $html, $block)) {
            return null;
        }
        if (! preg_match('/(?<![-\w])margin\s*:\s*([^;}]+)/', $block[1], $m)) {
            return null;
        }
        $parts = preg_split('/\s+/', trim($m[1]));
        $mm = [];
        foreach ($parts as $p) {
            if (! preg_match('/^([\d.]+)mm$/', $p, $n)) {
                return null;
            }
            $mm[] = (float) $n[1];
        }
        return match (count($mm)) {
            1 => [$mm[0], $mm[0], $mm[0], $mm[0]],
            2 => [$mm[0], $mm[1], $mm[0], $mm[1]],
            3 => [$mm[0], $mm[1], $mm[2], $mm[1]],
            4 => $mm,
            default => null,
        };
    }

    /** Margin used when the document declares none: 10 mm, wkhtmltopdf's own default. */
    public const DEFAULT_MARGIN_MM = 10.0;
}
