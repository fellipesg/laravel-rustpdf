<?php

namespace RustPdf\Console;

use Illuminate\Console\Command;
use Illuminate\Http\Client\Factory as Http;
use Illuminate\Http\Client\PendingRequest;
use RustPdf\Binary\Release;
use Throwable;

class InstallBinaryCommand extends Command
{
    protected $signature = 'rustpdf:install-binary
        {--path= : Where to write the binary (default: base_path("bin/htmlpdf"))}
        {--force : Overwrite an existing file}
        {--os= : Override the detected OS (Linux or Darwin)}
        {--arch= : Override the detected architecture (x86_64 or arm64)}';

    protected $description = 'Download the htmlpdf binary for this machine from the GitHub Release and verify its checksum';

    public function handle(Http $http): int
    {
        $os = $this->option('os') ?: PHP_OS_FAMILY;
        $arch = $this->option('arch') ?: php_uname('m');
        $platform = Release::platform($os, $arch);
        if ($platform === null) {
            $this->components->error(sprintf(
                'No htmlpdf binary is published for %s %s (supported: %s). With Docker use COPY --from=fellipesg/htmlpdf:%s /htmlpdf /usr/local/bin/htmlpdf instead.',
                $os,
                $arch,
                implode(', ', Release::PLATFORMS),
                Release::imageTag(),
            ));

            return self::FAILURE;
        }

        $path = $this->option('path') ?: base_path('bin/htmlpdf');
        if (file_exists($path) && ! $this->option('force')) {
            $this->components->error("{$path} exists already; pass --force to overwrite it.");

            return self::FAILURE;
        }

        $asset = Release::assetName($platform);
        $request = $http->timeout(300)->withOptions(['allow_redirects' => ['max' => 5, 'protocols' => ['https']]]);

        try {
            $sums = $this->download($request, Release::url(Release::CHECKSUMS));
            $binary = $this->download($request, Release::url($asset));
        } catch (Throwable $e) {
            $this->components->error('Download failed: '.$e->getMessage());
            $this->line('Binaries are attached to the GitHub Release htmlpdf-v'.Release::VERSION.'. If it does not exist yet, use the Docker image or build the binary yourself (docs/installation.md).');

            return self::FAILURE;
        }

        $expected = $this->expectedHash($sums, $asset);
        if ($expected === null) {
            $this->components->error(Release::CHECKSUMS." has no entry for {$asset}; nothing was installed.");

            return self::FAILURE;
        }
        $actual = hash('sha256', $binary);
        if (! hash_equals($expected, $actual)) {
            $this->components->error("Checksum mismatch for {$asset} (expected {$expected}, got {$actual}); nothing was installed.");

            return self::FAILURE;
        }

        if (! $this->write($path, $binary)) {
            return self::FAILURE;
        }

        $this->components->info('Installed htmlpdf '.Release::VERSION." ({$platform}, sha256 verified) at {$path}");
        $this->line('Add this to your .env:');
        $this->line("RUSTPDF_BINARY={$path}");

        return self::SUCCESS;
    }

    private function download(PendingRequest $request, string $url): string
    {
        return $request->get($url)->throw()->body();
    }

    /** Looks up `<sha256>  <name>` lines (sha256sum format, optional `*` binary marker). */
    private function expectedHash(string $sums, string $asset): ?string
    {
        foreach (preg_split('/\R/', $sums) as $line) {
            if (preg_match('/^([0-9a-fA-F]{64})\s+\*?(\S+)\s*$/', $line, $m) && $m[2] === $asset) {
                return strtolower($m[1]);
            }
        }

        return null;
    }

    private function write(string $path, string $binary): bool
    {
        $dir = dirname($path);
        if (! is_dir($dir) && ! @mkdir($dir, 0755, true) && ! is_dir($dir)) {
            $this->components->error("Cannot create {$dir}.");

            return false;
        }

        $tmp = $path.'.tmp'.getmypid();
        if (@file_put_contents($tmp, $binary) === false || ! @chmod($tmp, 0755) || ! @rename($tmp, $path)) {
            @unlink($tmp);
            $this->components->error("Cannot write {$path}.");

            return false;
        }

        return true;
    }
}
