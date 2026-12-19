<?php

namespace RustPdf\Binary;

/**
 * The htmlpdf release this version of the package expects, and where its binaries are published.
 * The asset names must match the matrix in .github/workflows/release-binaries.yml (a test checks it).
 */
final class Release
{
    /** The htmlpdf version the package expects. Keep in step with rust/Cargo.toml and the image tag in the docs. */
    public const VERSION = '0.7.0';

    public const REPOSITORY = 'fellipesg/laravel-rustpdf';

    /** Platform suffixes of the release assets: htmlpdf-<version>-<suffix>. */
    public const PLATFORMS = ['linux-x86_64', 'linux-aarch64', 'macos-aarch64', 'macos-x86_64'];

    public const CHECKSUMS = 'SHA256SUMS';

    /**
     * @param  string  $os  PHP_OS_FAMILY (Darwin, Linux, Windows...)
     * @param  string  $arch  php_uname('m') (arm64, aarch64, x86_64, amd64...)
     * @return string|null the platform suffix, or null when no binary is published for it
     */
    public static function platform(string $os, string $arch): ?string
    {
        $os = match (strtolower($os)) {
            'darwin', 'macos' => 'macos',
            'linux' => 'linux',
            default => null,
        };
        $arch = match (strtolower($arch)) {
            'arm64', 'aarch64' => 'aarch64',
            'x86_64', 'amd64' => 'x86_64',
            default => null,
        };

        return $os && $arch ? "{$os}-{$arch}" : null;
    }

    public static function assetName(string $platform): string
    {
        return 'htmlpdf-'.self::VERSION.'-'.$platform;
    }

    public static function url(string $file): string
    {
        return 'https://github.com/'.self::REPOSITORY.'/releases/download/htmlpdf-v'.self::VERSION.'/'.$file;
    }

    /** The Docker image tag that follows every release of this version (0.7.0 -> 0.7). */
    public static function imageTag(): string
    {
        return implode('.', array_slice(explode('.', self::VERSION), 0, 2));
    }
}
