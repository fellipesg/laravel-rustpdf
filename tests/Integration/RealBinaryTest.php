<?php

namespace RustPdf\Tests\Integration;

use RustPdf\Exceptions\RenderException;
use RustPdf\Facades\Pdf;
use PHPUnit\Framework\Attributes\Group;
use RustPdf\Tests\TestCase;
use Symfony\Component\Process\ExecutableFinder;
use Symfony\Component\Process\Process;

/**
 * The package against the real htmlpdf: RUSTPDF_BINARY, else `htmlpdf` on
 * the PATH. Skipped when there is none (scripts/php-test.sh runs it in Linux
 * against bin/htmlpdf-linux-<arch>). With RUSTPDF_REQUIRE_BINARY=1 (set in CI)
 * a missing binary or poppler fails the suite instead of skipping it.
 */
class RealBinaryTest extends TestCase
{
    private string $dir;

    protected static function binary(): string
    {
        return getenv('RUSTPDF_BINARY') ?: ((new ExecutableFinder)->find('htmlpdf') ?? 'htmlpdf');
    }

    protected function setUp(): void
    {
        parent::setUp();

        $binary = static::binary();
        if (! is_executable($binary) || (new Process([$binary, '--version']))->run() !== 0) {
            $this->skipOrFail("no runnable htmlpdf at {$binary}");
        }
        if (! $this->hasPoppler()) {
            $this->skipOrFail('pdftotext (poppler-utils) is not installed');
        }

        $this->dir = sys_get_temp_dir().'/rustpdf-it-'.uniqid();
        mkdir($this->dir.'/img', 0777, true);
        copy(__DIR__.'/../fixtures/dot.png', $this->dir.'/img/dot.png');
        config(['rustpdf.public_path' => $this->dir]);
    }

    /**
     * Skips, unless RUSTPDF_REQUIRE_BINARY is set: CI must never pass because the real renderer was missing.
     */
    private function skipOrFail(string $reason): void
    {
        if (filter_var(getenv('RUSTPDF_REQUIRE_BINARY'), FILTER_VALIDATE_BOOLEAN)) {
            $this->fail("RUSTPDF_REQUIRE_BINARY is set but the real-binary suite cannot run: {$reason}");
        }

        $this->markTestSkipped($reason);
    }

    protected function tearDown(): void
    {
        if (isset($this->dir)) {
            (new \Illuminate\Filesystem\Filesystem)->deleteDirectory($this->dir);
        }

        parent::tearDown();
    }

    public function test_renders_a_blade_view_with_accents(): void
    {
        $pdf = Pdf::loadView('invoice', ['number' => 7, 'customer' => 'João Ávila'])->output();

        $this->assertStringStartsWith('%PDF-', $pdf);
        $text = $this->text($pdf);
        $this->assertStringContainsString('Fatura 7', $text);
        $this->assertStringContainsString('Cliente: João Ávila', $text);
    }

    public function test_paper_and_page_breaks(): void
    {
        $html = '<style>.pb{page-break-after:always}</style><p class="pb">one</p><p class="pb">two</p><p>three</p>';
        $path = $this->dir.'/out.pdf';

        Pdf::loadHTML($html)->setPaper('a5', 'landscape')->save($path);

        $info = $this->exec(['pdfinfo', $path]);
        $this->assertMatchesRegularExpression('/^Pages:\s+3$/m', $info);
        // A5 landscape: 595.28 x 419.53 pt.
        $this->assertMatchesRegularExpression('/^Page size:\s+595\.\d+ x 419\.\d+ pts/m', $info);
    }

    public function test_a_document_without_a_page_margin_gets_dompdfs_12mm_not_20mm(): void
    {
        $html = '<style>body{margin:0}</style><p style="margin:0">margem</p>';

        $left = function (\RustPdf\PDF $doc): float {
            $path = $this->dir.'/margin.pdf';
            file_put_contents($path, $doc->output());
            preg_match('/<word xMin="([\d.]+)"/', $this->exec(['pdftotext', '-bbox', $path, '-']), $m);

            return (float) $m[1];
        };

        // 1.2cm = 34.0pt, 20mm = 56.7pt.
        $this->assertEqualsWithDelta(34.0, $left(Pdf::loadHTML($html)), 0.6);
        $this->assertEqualsWithDelta(56.7, $left(Pdf::loadHTML($html)->defaultMargin(null)), 0.6);
        $this->assertEqualsWithDelta(42.5, $left(Pdf::loadHTML('<style>@page{margin:15mm}</style>'.$html)), 0.6);
    }

    public function test_relative_image_resolves_against_public_path(): void
    {
        $pdf = Pdf::loadHTML('<img src="img/dot.png" style="width:50px"><p>ok</p>');
        $bytes = $pdf->output();

        $this->assertSame([], array_filter($pdf->getWarnings(), fn ($d) => str_starts_with($d->code, 'asset_')));
        $path = $this->dir.'/img.pdf';
        file_put_contents($path, $bytes);
        $list = array_filter(explode("\n", trim($this->exec(['pdfimages', '-list', $path]))));
        $this->assertCount(3, $list, 'pdfimages: two header lines and one image');
    }

    public function test_app_urls_become_local_files_without_any_network(): void
    {
        config(['app.url' => 'https://app.example']);

        $pdf = Pdf::loadHTML('<img src="'.asset('img/dot.png').'" style="width:50px"><p>ok</p>');
        $bytes = $pdf->output();

        $this->assertSame([], array_filter($pdf->getWarnings(), fn ($d) => str_starts_with($d->code, 'asset_') || $d->code === 'remote_asset_skipped'));
        $this->assertSame(1, $this->imageCount($bytes));
    }

    public function test_a_local_server_is_refused_by_the_release_binary_and_never_contacted(): void
    {
        [$server, $port, $log] = $this->startAssetServer();

        try {
            $pdf = Pdf::loadHTML('<img src="http://127.0.0.1:'.$port.'/img/dot.png"><p>ok</p>')->setOption('remote_enabled', true);
            $bytes = $pdf->output();

            $blocked = array_values(array_filter($pdf->getWarnings(), fn ($d) => $d->code === 'asset_remote_blocked'));
            $this->assertCount(1, $blocked, 'loopback must be refused: '.json_encode($pdf->getWarnings()));
            $this->assertSame(0, $this->imageCount($bytes));
            $this->assertSame('', @file_get_contents($log) ?: '', 'the server must not see a request');
        } finally {
            $server->stop();
        }
    }

    /**
     * Needs a debug build of htmlpdf (RUSTPDF_DEBUG_BINARY): only debug builds have the hook that lets a
     * test exempt its own loopback server from the address check. The release binary has no such hook.
     */
    #[Group('debug-binary')]
    public function test_a_remote_image_is_fetched_from_a_local_server_with_the_debug_binary(): void
    {
        $debug = getenv('RUSTPDF_DEBUG_BINARY');
        if (! $debug || ! is_executable($debug)) {
            $this->markTestSkipped('RUSTPDF_DEBUG_BINARY is not set');
        }

        [$server, $port, $log] = $this->startAssetServer();
        config(['rustpdf.binary' => $debug]);
        putenv("HTMLPDF_TEST_ALLOW_ADDR=127.0.0.1:{$port}");
        $_SERVER['HTMLPDF_TEST_ALLOW_ADDR'] = "127.0.0.1:{$port}";

        try {
            $pdf = Pdf::loadHTML('<img src="http://127.0.0.1:'.$port.'/img/dot.png?sig=secret" style="width:50px"><p>ok</p>')
                ->setOption('remote_enabled', true);
            $bytes = $pdf->output();

            $this->assertSame([], $pdf->getWarnings());
            $this->assertSame(1, $this->imageCount($bytes));
            $this->assertStringContainsString('/img/dot.png', (string) file_get_contents($log));
        } finally {
            $server->stop();
            putenv('HTMLPDF_TEST_ALLOW_ADDR');
            unset($_SERVER['HTMLPDF_TEST_ALLOW_ADDR']);
        }
    }

    /**
     * @return array{0: Process, 1: int, 2: string} the server, its port and the file that logs request paths
     */
    private function startAssetServer(): array
    {
        $probe = stream_socket_server('tcp://127.0.0.1:0');
        $port = (int) substr(strrchr((string) stream_socket_get_name($probe, false), ':'), 1);
        fclose($probe);

        $log = $this->dir.'/requests.log';
        file_put_contents($log, '');
        file_put_contents($this->dir.'/router.php', '<?php file_put_contents('.var_export($log, true).', $_SERVER["REQUEST_URI"]."\n", FILE_APPEND); return false;');

        $server = new Process([PHP_BINARY, '-S', "127.0.0.1:{$port}", '-t', $this->dir, $this->dir.'/router.php']);
        $server->start();
        for ($i = 0; $i < 50; $i++) {
            if (($c = @fsockopen('127.0.0.1', $port)) !== false) {
                fclose($c);
                // The readiness probe is not a request for the test.
                usleep(50000);
                file_put_contents($log, '');

                return [$server, $port, $log];
            }
            usleep(100000);
        }
        $this->fail('the local asset server did not start');
    }

    private function imageCount(string $pdf): int
    {
        $path = $this->dir.'/count.pdf';
        file_put_contents($path, $pdf);

        return max(0, count(array_filter(explode("\n", trim($this->exec(['pdfimages', '-list', $path]))))) - 2);
    }

    public function test_missing_image_is_a_warning_and_strict_makes_it_fail(): void
    {
        $pdf = Pdf::loadHTML('<img src="img/missing.png"><p>ok</p>');
        $pdf->output();
        $this->assertContains('asset_not_found', array_map(fn ($d) => $d->code, $pdf->getWarnings()));

        try {
            Pdf::loadHTML('<img src="img/missing.png"><p>ok</p>')->setStrict()->output();
            $this->fail('expected a RenderException');
        } catch (RenderException $e) {
            $this->assertSame('strict_violation', $e->diagnosticCode);
            $this->assertSame(4, $e->exitCode);
        }
    }

    public function test_invalid_option_fails_with_exit_2(): void
    {
        try {
            Pdf::loadHTML('<p>x</p>')->setPaper('not-a-paper')->output();
            $this->fail('expected a RenderException');
        } catch (RenderException $e) {
            $this->assertSame(2, $e->exitCode);
            $this->assertSame('invalid_option', $e->diagnosticCode);
        }
    }

    public function test_batch_renders_many_documents_in_one_process_with_the_same_bytes(): void
    {
        $single = $this->dir.'/single.pdf';
        Pdf::loadView('invoice', ['number' => 5, 'customer' => 'Zé'])->setPaper('a5')->save($single);

        $result = Pdf::batch()
            ->setPaper('a5')
            ->jobs(2)
            ->addView('invoice', ['number' => 5, 'customer' => 'Zé'], $this->dir.'/a.pdf', id: 'a')
            ->addHtml('<p>Olá</p>', $this->dir.'/b.pdf', id: 'b')
            ->addFile($this->dir.'/missing.html', $this->dir.'/c.pdf', id: 'c')
            ->addHtml('<p>Fim</p><img src="img/none.png">', $this->dir.'/d.pdf', id: 'd')
            ->run();

        $this->assertCount(4, $result);
        $this->assertSame(['c'], array_map(fn ($i) => $i->id, $result->failed()));
        $this->assertSame('input_unreadable', $result->get('c')->errorCode());
        $this->assertFileDoesNotExist($this->dir.'/c.pdf');
        $this->assertSame(file_get_contents($single), file_get_contents($this->dir.'/a.pdf'), 'a batch document is byte-identical to its single render');
        $this->assertStringContainsString('Olá', $this->text(file_get_contents($this->dir.'/b.pdf')));
        $this->assertSame(['asset_not_found'], array_map(fn ($d) => $d->code, $result->get('d')->diagnostics));
        $this->assertGreaterThan(0, $result->get('a')->bytes);
    }

    public function test_title_metadata(): void
    {
        $path = $this->dir.'/meta.pdf';
        Pdf::loadHTML('<p>x</p>')->addInfo(['Title' => 'Relatório'])->save($path);

        $this->assertMatchesRegularExpression('/^Title:\s+Relatório$/m', $this->exec(['pdfinfo', $path]));
    }

    private function text(string $pdf): string
    {
        $path = $this->dir.'/text.pdf';
        file_put_contents($path, $pdf);

        return $this->exec(['pdftotext', '-layout', $path, '-']);
    }

    /**
     * @param  list<string>  $command
     */
    private function exec(array $command): string
    {
        $process = new Process($command);
        $process->mustRun();

        return $process->getOutput();
    }

    private function hasPoppler(): bool
    {
        return (new Process(['pdftotext', '-v']))->run() === 0;
    }
}
