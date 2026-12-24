<?php

namespace RustPdf\Tests\Feature;

use PHPUnit\Framework\TestCase;
use RustPdf\Binary\Release;

/**
 * Keeps the version the package expects, the Rust crate, the docs and the release workflow in step.
 */
class ReleaseTest extends TestCase
{
    private const ROOT = __DIR__.'/../..';

    public function test_version_matches_cargo_toml(): void
    {
        preg_match('/^version = "([^"]+)"/m', file_get_contents(self::ROOT.'/rust/Cargo.toml'), $m);

        $this->assertSame($m[1], Release::VERSION, 'Release::VERSION must equal the version in rust/Cargo.toml');
    }

    public function test_image_tag_in_docs_matches_the_version(): void
    {
        foreach (['README.md', 'docs/installation.md', 'config/rustpdf.php'] as $file) {
            $found = preg_match_all('#fellipesg/htmlpdf:(\d+\.\d+(?:\.\d+)?)(?![\d.])#', file_get_contents(self::ROOT.'/'.$file), $m);

            $this->assertGreaterThan(0, $found, "{$file} should show the image tag");
            // The moving tag (0.7) or the exact pin (0.7.2) of this release, nothing older.
            $this->assertSame([], array_values(array_diff($m[1], [Release::imageTag(), Release::VERSION])), "image tag in {$file}");
        }
    }

    public function test_asset_names_match_the_release_workflow(): void
    {
        $workflow = file_get_contents(self::ROOT.'/.github/workflows/release-binaries.yml');

        preg_match_all('/^\s+- platform: (\S+)$/m', $workflow, $m);
        $this->assertEqualsCanonicalizing(Release::PLATFORMS, $m[1], 'platforms in the workflow matrix');
        $this->assertStringContainsString('htmlpdf-${VERSION}-${{ matrix.platform }}', $workflow);
        $this->assertStringContainsString(Release::CHECKSUMS, $workflow);
        $this->assertStringContainsString('htmlpdf-v', $workflow);
    }

    public function test_platform_detection(): void
    {
        $this->assertSame('macos-aarch64', Release::platform('Darwin', 'arm64'));
        $this->assertSame('macos-x86_64', Release::platform('Darwin', 'x86_64'));
        $this->assertSame('linux-x86_64', Release::platform('Linux', 'x86_64'));
        $this->assertSame('linux-x86_64', Release::platform('Linux', 'amd64'));
        $this->assertSame('linux-aarch64', Release::platform('Linux', 'aarch64'));
        $this->assertNull(Release::platform('Windows', 'x86_64'));
        $this->assertNull(Release::platform('Linux', 'riscv64'));
        $this->assertNull(Release::platform('FreeBSD', 'x86_64'));
    }

    public function test_urls(): void
    {
        $this->assertSame(
            'https://github.com/fellipesg/laravel-rustpdf/releases/download/htmlpdf-v'.Release::VERSION.'/htmlpdf-'.Release::VERSION.'-linux-x86_64',
            Release::url(Release::assetName('linux-x86_64')),
        );
    }
}
