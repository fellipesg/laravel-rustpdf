<?php

namespace RustPdf\Tests\Feature;

use Illuminate\Support\Facades\Http;
use RustPdf\Binary\Release;
use RustPdf\Tests\TestCase;

class InstallBinaryCommandTest extends TestCase
{
    private string $dir;

    protected function setUp(): void
    {
        parent::setUp();
        $this->dir = sys_get_temp_dir().'/rustpdf-install-'.uniqid();
    }

    protected function tearDown(): void
    {
        foreach (glob($this->dir.'/*') ?: [] as $f) {
            @unlink($f);
        }
        @rmdir($this->dir);
        parent::tearDown();
    }

    private function fakeRelease(string $body, ?string $sums = null): void
    {
        $sums ??= collect(Release::PLATFORMS)
            ->map(fn ($p) => hash('sha256', "binary for {$p}").'  '.Release::assetName($p))
            ->implode("\n")."\n";

        Http::fake([
            Release::url(Release::CHECKSUMS) => Http::response($sums),
            Release::url('*') => Http::response($body),
        ]);
    }

    public function test_installs_the_asset_for_the_platform_when_the_checksum_matches(): void
    {
        $this->fakeRelease('binary for macos-aarch64');

        $this->artisan('rustpdf:install-binary', ['--os' => 'Darwin', '--arch' => 'arm64', '--path' => $this->dir.'/htmlpdf'])
            ->expectsOutputToContain('RUSTPDF_BINARY='.$this->dir.'/htmlpdf')
            ->assertExitCode(0);

        $this->assertSame('binary for macos-aarch64', file_get_contents($this->dir.'/htmlpdf'));
        $this->assertTrue(is_executable($this->dir.'/htmlpdf'));
        Http::assertSent(fn ($r) => $r->url() === Release::url('htmlpdf-'.Release::VERSION.'-macos-aarch64'));
        Http::assertSent(fn ($r) => $r->url() === Release::url('SHA256SUMS'));
    }

    public function test_picks_each_platforms_asset(): void
    {
        $cases = [
            ['Linux', 'x86_64', 'linux-x86_64'],
            ['Linux', 'aarch64', 'linux-aarch64'],
            ['Darwin', 'x86_64', 'macos-x86_64'],
        ];
        Http::fake(array_merge(
            [Release::url(Release::CHECKSUMS) => Http::response(collect(Release::PLATFORMS)
                ->map(fn ($p) => hash('sha256', "binary for {$p}").'  '.Release::assetName($p))
                ->implode("\n"))],
            collect(Release::PLATFORMS)->mapWithKeys(fn ($p) => [Release::url(Release::assetName($p)) => Http::response("binary for {$p}")])->all(),
        ));
        foreach ($cases as [$os, $arch, $platform]) {
            $this->artisan('rustpdf:install-binary', ['--os' => $os, '--arch' => $arch, '--path' => $this->dir.'/htmlpdf', '--force' => true])
                ->assertExitCode(0);

            Http::assertSent(fn ($r) => $r->url() === Release::url(Release::assetName($platform)));
        }
    }

    public function test_refuses_to_install_on_a_checksum_mismatch(): void
    {
        $this->fakeRelease('tampered');

        $this->artisan('rustpdf:install-binary', ['--os' => 'Linux', '--arch' => 'x86_64', '--path' => $this->dir.'/htmlpdf'])
            ->expectsOutputToContain('Checksum mismatch')
            ->assertExitCode(1);

        $this->assertFileDoesNotExist($this->dir.'/htmlpdf');
    }

    public function test_refuses_when_the_checksum_file_has_no_entry_for_the_asset(): void
    {
        $this->fakeRelease('binary for linux-x86_64', hash('sha256', 'x').'  htmlpdf-other'."\n");

        $this->artisan('rustpdf:install-binary', ['--os' => 'Linux', '--arch' => 'x86_64', '--path' => $this->dir.'/htmlpdf'])
            ->expectsOutputToContain('has no entry')
            ->assertExitCode(1);

        $this->assertFileDoesNotExist($this->dir.'/htmlpdf');
    }

    public function test_unsupported_platform_downloads_nothing(): void
    {
        Http::fake();

        $this->artisan('rustpdf:install-binary', ['--os' => 'Windows', '--arch' => 'x86_64', '--path' => $this->dir.'/htmlpdf'])
            ->expectsOutputToContain('No htmlpdf binary is published')
            ->assertExitCode(1);

        Http::assertNothingSent();
        $this->assertFileDoesNotExist($this->dir.'/htmlpdf');
    }

    public function test_a_missing_release_fails_cleanly(): void
    {
        Http::fake(['*' => Http::response('Not Found', 404)]);

        $this->artisan('rustpdf:install-binary', ['--os' => 'Linux', '--arch' => 'x86_64', '--path' => $this->dir.'/htmlpdf'])
            ->expectsOutputToContain('Download failed')
            ->assertExitCode(1);

        $this->assertFileDoesNotExist($this->dir.'/htmlpdf');
    }

    public function test_does_not_overwrite_without_force(): void
    {
        mkdir($this->dir);
        file_put_contents($this->dir.'/htmlpdf', 'old');
        Http::fake();

        $this->artisan('rustpdf:install-binary', ['--os' => 'Linux', '--arch' => 'x86_64', '--path' => $this->dir.'/htmlpdf'])
            ->assertExitCode(1);

        $this->assertSame('old', file_get_contents($this->dir.'/htmlpdf'));
        Http::assertNothingSent();
    }
}
