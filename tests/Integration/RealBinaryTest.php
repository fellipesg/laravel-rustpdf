<?php

namespace RustPdf\Tests\Integration;

use RustPdf\Exceptions\RenderException;
use RustPdf\Facades\Pdf;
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
