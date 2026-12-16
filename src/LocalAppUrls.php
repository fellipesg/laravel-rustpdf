<?php

namespace RustPdf;

/**
 * Rewrites URLs that point at this application (`asset('logo.png')`, `url('/img/x.png')`, anything starting with
 * `config('app.url')`) to the matching file under public_path(), so a document does not need the network to
 * draw its own images, stylesheets and fonts. It runs before the HTML reaches htmlpdf and does not depend on
 * `remote_enabled`.
 *
 * Only `<img src>`, `<link href>` and `url()` inside `<style>` blocks and `style` attributes are touched, never
 * links or text. A URL is rewritten only when the file exists and its real path stays inside public_path()
 * (no `..`, no symlink out); anything else is left exactly as written.
 */
final class LocalAppUrls
{
    /**
     * @param  list<string>  $roots  application URLs: `https://app.test`, `https://app.test/sub`
     */
    public static function rewrite(string $html, array $roots, string $publicPath): string
    {
        $base = realpath($publicPath);
        $roots = self::normalizeRoots($roots);

        if ($base === false || $roots === [] || ! preg_match('/<img\b|<link\b|url\(/i', $html)) {
            return $html;
        }

        $local = fn (string $url): ?string => self::localPath($url, $roots, $base);

        $html = preg_replace_callback(
            '/(<img\b[^>]*?\bsrc\s*=\s*)(["\'])(.*?)\2/is',
            fn (array $m) => $m[1].$m[2].self::swap($m[3], $local).$m[2],
            $html,
        ) ?? $html;

        $html = preg_replace_callback(
            '/(<link\b[^>]*?\bhref\s*=\s*)(["\'])(.*?)\2/is',
            fn (array $m) => $m[1].$m[2].self::swap($m[3], $local).$m[2],
            $html,
        ) ?? $html;

        $html = preg_replace_callback(
            '/(<style\b[^>]*>)(.*?)(<\/style>)/is',
            fn (array $m) => $m[1].self::swapCss($m[2], $local).$m[3],
            $html,
        ) ?? $html;

        return preg_replace_callback(
            '/(\bstyle\s*=\s*)(["\'])(.*?)\2/is',
            fn (array $m) => $m[1].$m[2].self::swapCss($m[3], $local).$m[2],
            $html,
        ) ?? $html;
    }

    /**
     * @param  callable(string): ?string  $local
     */
    private static function swap(string $attribute, callable $local): string
    {
        $path = $local(html_entity_decode($attribute, ENT_QUOTES | ENT_HTML5));

        return $path ?? $attribute;
    }

    /**
     * @param  callable(string): ?string  $local
     */
    private static function swapCss(string $css, callable $local): string
    {
        return preg_replace_callback(
            '/url\(\s*(["\']?)(.*?)\1\s*\)/is',
            function (array $m) use ($local) {
                $path = $local(html_entity_decode($m[2], ENT_QUOTES | ENT_HTML5));

                return $path === null ? $m[0] : 'url('.$m[1].$path.$m[1].')';
            },
            $css,
        ) ?? $css;
    }

    /**
     * @param  list<string>  $roots
     * @return list<array{scheme: string, host: string, port: ?int, path: string}>
     */
    private static function normalizeRoots(array $roots): array
    {
        $out = [];

        foreach ($roots as $root) {
            $parts = is_string($root) ? parse_url(trim($root)) : false;
            if (! is_array($parts) || ! isset($parts['scheme'], $parts['host'])) {
                continue;
            }
            $entry = [
                'scheme' => strtolower($parts['scheme']),
                'host' => strtolower($parts['host']),
                'port' => $parts['port'] ?? null,
                'path' => rtrim($parts['path'] ?? '', '/'),
            ];
            if (! in_array($entry, $out, true)) {
                $out[] = $entry;
            }
        }

        // Longest path prefix first, so `https://x/sub` wins over `https://x`.
        usort($out, fn ($a, $b) => strlen($b['path']) <=> strlen($a['path']));

        return $out;
    }

    /**
     * @param  list<array{scheme: string, host: string, port: ?int, path: string}>  $roots
     */
    private static function localPath(string $url, array $roots, string $base): ?string
    {
        $url = trim($url);
        if ($url === '' || str_contains($url, "\0") || ! preg_match('#^[a-z][a-z0-9+.-]*://#i', $url)) {
            return null;
        }

        $parts = parse_url($url);
        if (! is_array($parts) || ! isset($parts['scheme'], $parts['host']) || isset($parts['user']) || isset($parts['pass'])) {
            return null;
        }

        $scheme = strtolower($parts['scheme']);
        $host = strtolower($parts['host']);
        $path = $parts['path'] ?? '';

        foreach ($roots as $root) {
            if ($root['scheme'] !== $scheme || $root['host'] !== $host || $root['port'] !== ($parts['port'] ?? null)) {
                continue;
            }
            if ($root['path'] !== '' && $path !== $root['path'] && ! str_starts_with($path, $root['path'].'/')) {
                continue;
            }

            $relative = rawurldecode(substr($path, strlen($root['path'])));
            if ($relative === '' || str_contains($relative, "\0")) {
                return null;
            }

            $real = realpath($base.DIRECTORY_SEPARATOR.ltrim($relative, '/'));
            if ($real === false || ! is_file($real) || ! str_starts_with($real, $base.DIRECTORY_SEPARATOR)) {
                return null;
            }

            return implode('/', array_map('rawurlencode', explode('/', $real)));
        }

        return null;
    }
}
