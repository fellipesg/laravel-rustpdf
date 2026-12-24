<?php

namespace RustPdf\Tests\Feature;

use PHPUnit\Framework\Attributes\DataProvider;
use RustPdf\Console\TryCommand;
use RustPdf\Tests\TestCase;

class TryCommandTest extends TestCase
{
    private string $dir;

    protected function setUp(): void
    {
        parent::setUp();
        $this->dir = sys_get_temp_dir().'/rustpdf-try-'.bin2hex(random_bytes(4));
        mkdir($this->dir);
    }

    protected function tearDown(): void
    {
        array_map('unlink', glob($this->dir.'/*') ?: []);
        @rmdir($this->dir);
        @array_map('unlink', glob(storage_path('app/rustpdf-try/*')) ?: []);

        parent::tearDown();
    }

    public function test_it_renders_a_file_and_writes_the_pdf_next_to_it(): void
    {
        $file = $this->dir.'/doc.html';
        copy(__DIR__.'/../fixtures/page.html', $file);

        $this->artisan('rustpdf:try', ['input' => $file])
            ->expectsOutputToContain('laravel-rustpdf')
            ->expectsOutputToContain('Wall time')
            ->expectsOutputToContain('Peak PHP memory')
            ->expectsOutputToContain('PHP process only')
            ->assertSuccessful();

        $this->assertFileExists($file.'.rustpdf.pdf');
        $this->assertStringStartsWith('%PDF', file_get_contents($file.'.rustpdf.pdf'));
        $this->assertContains('--input', $this->lastCall()['args']);
    }

    public function test_a_relative_file_input_reports_an_absolute_output_path(): void
    {
        copy(__DIR__.'/../fixtures/page.html', $this->dir.'/rel.html');
        $cwd = getcwd();
        chdir($this->dir);

        try {
            $this->artisan('rustpdf:try', ['input' => 'rel.html', '--no-dompdf' => true])
                ->expectsOutputToContain(realpath($this->dir).'/rel.html.rustpdf.pdf')
                ->assertSuccessful();
        } finally {
            chdir($cwd);
        }

        $this->assertFileExists(realpath($this->dir).'/rel.html.rustpdf.pdf');
    }

    public function test_it_passes_paper_and_orientation(): void
    {
        $file = $this->dir.'/doc.html';
        copy(__DIR__.'/../fixtures/page.html', $file);

        $this->artisan('rustpdf:try', ['input' => $file, '--paper' => 'letter', '--orientation' => 'landscape'])->assertSuccessful();

        $options = $this->lastCall()['options'];
        $this->assertSame('letter', $options['paper']);
        $this->assertSame('landscape', $options['orientation']);
    }

    public function test_it_renders_a_view_into_storage(): void
    {
        $this->artisan('rustpdf:try', ['input' => 'invoice', '--no-dompdf' => true, '--data' => '{"number":"7","customer":"Ana"}'])
            ->expectsOutputToContain('skipped (--no-dompdf)')
            ->assertSuccessful();

        $path = storage_path('app/rustpdf-try/invoice.pdf');
        $this->assertFileExists($path);
        $this->assertStringContainsString('Fatura 7',$this->lastCall()['html']);
    }

    public function test_output_option_overrides_the_path(): void
    {
        $file = $this->dir.'/doc.html';
        copy(__DIR__.'/../fixtures/page.html', $file);
        $out = $this->dir.'/custom.pdf';

        $this->artisan('rustpdf:try', ['input' => $file, '--output' => $out])->assertSuccessful();

        $this->assertFileExists($out);
        $this->assertFileDoesNotExist($file.'.rustpdf.pdf');
    }

    public function test_it_says_when_dompdf_is_not_installed(): void
    {
        if (class_exists(\Barryvdh\DomPDF\PDF::class)) {
            $this->markTestSkipped('barryvdh/laravel-dompdf is installed.');
        }
        $file = $this->dir.'/doc.html';
        copy(__DIR__.'/../fixtures/page.html', $file);

        $this->artisan('rustpdf:try', ['input' => $file])
            ->expectsOutputToContain('not installed')
            ->assertSuccessful();

        $this->assertFileDoesNotExist($file.'.dompdf.pdf');
    }

    public function test_it_compares_with_dompdf_when_it_is_installed(): void
    {
        if (! class_exists(\Barryvdh\DomPDF\PDF::class)) {
            $this->markTestSkipped('barryvdh/laravel-dompdf is not installed.');
        }
        $file = $this->dir.'/doc.html';
        copy(__DIR__.'/../fixtures/page.html', $file);

        $this->artisan('rustpdf:try', ['input' => $file])
            ->expectsOutputToContain('laravel-dompdf')
            ->doesntExpectOutputToContain('not installed')
            ->doesntExpectOutputToContain('dompdf: failed')
            ->assertSuccessful();

        $this->assertStringStartsWith('%PDF', file_get_contents(realpath($this->dir).'/doc.html.dompdf.pdf'));
    }

    public function test_it_reports_warnings_without_engine_noise(): void
    {
        $file = $this->dir.'/doc.html';
        file_put_contents($file, '<p>FAKE_WARN</p>');

        $this->artisan('rustpdf:try', ['input' => $file])
            ->expectsOutputToContain('asset_not_found')
            ->doesntExpectOutputToContain('Unexpected token')
            ->assertSuccessful();
    }

    public function test_it_fails_on_an_unknown_input(): void
    {
        $this->artisan('rustpdf:try', ['input' => 'no.such.thing'])
            ->expectsOutputToContain('neither an existing file nor a Blade view')
            ->assertFailed();
    }

    public function test_it_fails_on_a_render_error(): void
    {
        $file = $this->dir.'/doc.html';
        file_put_contents($file, '<p>FAKE_FAIL</p>');

        $this->artisan('rustpdf:try', ['input' => $file])->assertFailed();
    }

    public function test_it_rejects_a_bad_orientation(): void
    {
        $this->artisan('rustpdf:try', ['input' => 'invoice', '--orientation' => 'diagonal'])->assertFailed();
    }

    /**
     * @return array<string, array{string, ?int}>
     */
    public static function pdfs(): array
    {
        return [
            'page tree count' => ["<< /Type /Pages /Kids [1 0 R] /Count 3 >>", 3],
            'page objects only' => ["<< /Type /Page /Parent 1 0 R >> << /Type /Page >>", 2],
            'compact keys' => ["<</Type/Pages/Kids[3 0 R]/Count 12>>", 12],
            'no page info' => ["%PDF-1.7\n%fake\n%%EOF\n", null],
        ];
    }

    #[DataProvider('pdfs')]
    public function test_it_counts_pages_from_the_file(string $pdf, ?int $pages): void
    {
        $this->assertSame($pages, TryCommand::countPages($pdf));
    }
}
