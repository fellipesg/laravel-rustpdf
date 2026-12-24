<?php

namespace RustPdf\Tests\Feature;

use Illuminate\Support\Facades\Storage;
use RustPdf\Diagnostic;
use RustPdf\Exceptions\BinaryNotFoundException;
use RustPdf\Exceptions\RenderException;
use RustPdf\Facades\Pdf;
use RustPdf\PDF as Document;
use RustPdf\Tests\TestCase;

class PdfTest extends TestCase
{
    public function test_load_view_renders_the_blade_view_through_stdin(): void
    {
        $pdf = Pdf::loadView('invoice', ['number' => 42, 'customer' => 'José'])->output();

        $this->assertStringStartsWith('%PDF-', $pdf);
        $call = $this->lastCall();
        $this->assertStringContainsString('Fatura 42', $call['html']);
        $this->assertStringContainsString('Cliente: José', $call['html']);
        $this->assertSame(['render', '--options'], array_slice($call['args'], 0, 2));
        $this->assertNotContains('--input', $call['args']);
        $this->assertNotContains('--output', $call['args']);
    }

    public function test_base_path_defaults_to_the_public_path_for_html(): void
    {
        Pdf::loadHTML('<p>x</p>')->output();

        $this->assertSame(public_path(), $this->lastCall()['options']['base_path']);
    }

    public function test_load_file_passes_the_file_and_lets_htmlpdf_use_its_directory(): void
    {
        $file = __DIR__.'/../fixtures/page.html';
        Pdf::loadFile($file)->output();

        $call = $this->lastCall();
        $this->assertSame($file, $call['args'][array_search('--input', $call['args']) + 1]);
        $this->assertArrayNotHasKey('base_path', $call['options']);
        $this->assertStringContainsString('from a file', $call['html']);
    }

    public function test_set_base_path_wins(): void
    {
        Pdf::loadFile(__DIR__.'/../fixtures/page.html')->setBasePath('/srv/assets')->output();

        $this->assertSame('/srv/assets', $this->lastCall()['options']['base_path']);
    }

    public function test_paper_orientation_info_and_dompdf_option_names(): void
    {
        Pdf::loadHTML('<p>x</p>')
            ->setPaper('letter', 'Landscape')
            ->setOption(['defaultFont' => 'DejaVu Serif', 'isRemoteEnabled' => false, 'fontDir' => '/tmp/fonts'])
            ->setOption('chroot', '/srv/shared')
            ->addInfo(['Title' => 'Fatura', 'Author' => 'ACME', 'Subject' => 'ignored'])
            ->output();

        $options = $this->lastCall()['options'];
        $this->assertSame('letter', $options['paper']);
        $this->assertSame('landscape', $options['orientation']);
        $this->assertSame('DejaVu Serif', $options['default_font']);
        $this->assertSame(['/srv/shared'], $options['chroot']);
        $this->assertSame('Fatura', $options['title']);
        $this->assertSame('ACME', $options['author']);
        $this->assertArrayNotHasKey('fontDir', $options);
        $this->assertFalse($options['remote_enabled']);
    }

    public function test_config_options_are_used_and_nulls_are_not_sent(): void
    {
        config(['rustpdf.options' => ['paper' => null, 'margin' => '10mm', 'chroot' => [], 'default_fonts' => true]]);

        Pdf::loadHTML('<p>x</p>')->output();

        $options = $this->lastCall()['options'];
        $this->assertSame('10mm', $options['margin']);
        $this->assertTrue($options['default_fonts']);
        $this->assertArrayNotHasKey('paper', $options);
        $this->assertArrayNotHasKey('chroot', $options);
    }

    public function test_collapse_adjacent_breaks_is_an_option_and_off_by_default(): void
    {
        $this->assertFalse(Pdf::loadHTML('<p>x</p>')->getOptions()['collapse_adjacent_breaks'] ?? false);

        $doc = Pdf::loadHTML('<p>x</p>')->collapseAdjacentBreaks();
        $doc->output();
        $this->assertTrue($doc->getOptions()['collapse_adjacent_breaks']);
        $this->assertTrue($this->lastCall()['options']['collapse_adjacent_breaks']);

        $this->assertFalse(Pdf::loadHTML('<p>x</p>')->collapseAdjacentBreaks()->collapseAdjacentBreaks(false)->getOptions()['collapse_adjacent_breaks']);
        $this->assertTrue(Pdf::loadHTML('<p>x</p>')->setOption('collapse_adjacent_breaks', true)->getOptions()['collapse_adjacent_breaks']);
    }

    public function test_collapse_adjacent_breaks_config_default_is_false(): void
    {
        $this->assertFalse(config('rustpdf.options.collapse_adjacent_breaks'));
    }

    public function test_line_height_defaults_to_the_dompdf_model_and_can_go_back_to_css(): void
    {
        $this->assertSame('dompdf', config('rustpdf.options.line_height'));

        $doc = Pdf::loadHTML('<p>x</p>');
        $doc->output();
        $this->assertSame('dompdf', $this->lastCall()['options']['line_height']);

        $css = Pdf::loadHTML('<p>x</p>')->lineHeight('css');
        $css->output();
        $this->assertSame('css', $this->lastCall()['options']['line_height']);
        $this->assertSame('css', Pdf::loadHTML('<p>x</p>')->setOption('line_height', 'css')->getOptions()['line_height']);
    }

    public function test_box_sizing_defaults_to_the_dompdf_model_and_can_go_back_to_css(): void
    {
        $this->assertSame('dompdf', config('rustpdf.options.box_sizing'));

        $doc = Pdf::loadHTML('<p>x</p>');
        $doc->output();
        $this->assertSame('dompdf', $this->lastCall()['options']['box_sizing']);

        $css = Pdf::loadHTML('<p>x</p>')->boxSizing('css');
        $css->output();
        $this->assertSame('css', $this->lastCall()['options']['box_sizing']);
        $this->assertSame('css', Pdf::loadHTML('<p>x</p>')->setOption('box_sizing', 'css')->getOptions()['box_sizing']);
    }

    public function test_default_margin_is_dompdfs_12mm_and_can_be_changed_or_dropped(): void
    {
        $this->assertSame('1.2cm', config('rustpdf.options.default_margin'));

        Pdf::loadHTML('<p>x</p>')->output();
        $this->assertSame('1.2cm', $this->lastCall()['options']['default_margin']);
        $this->assertArrayNotHasKey('margin', $this->lastCall()['options']);

        Pdf::loadHTML('<p>x</p>')->defaultMargin('10mm 15mm')->output();
        $this->assertSame('10mm 15mm', $this->lastCall()['options']['default_margin']);

        Pdf::loadHTML('<p>x</p>')->defaultMargin(12)->output();
        $this->assertSame(12, $this->lastCall()['options']['default_margin']);

        // Null drops the key, so the binary keeps its own 20 mm.
        Pdf::loadHTML('<p>x</p>')->defaultMargin(null)->output();
        $this->assertArrayNotHasKey('default_margin', $this->lastCall()['options']);

        config(['rustpdf.options.default_margin' => '20mm']);
        Pdf::loadHTML('<p>x</p>')->output();
        $this->assertSame('20mm', $this->lastCall()['options']['default_margin']);
        $this->assertSame('5mm', Pdf::loadHTML('<p>x</p>')->setOption('default_margin', '5mm')->getOptions()['default_margin']);
    }

    public function test_each_facade_call_is_a_new_document(): void
    {
        $a = Pdf::loadHTML('<p>a</p>')->setPaper('a5');
        $b = Pdf::loadHTML('<p>b</p>');

        $this->assertNotSame($a, $b);
        $this->assertArrayNotHasKey('paper', $b->getOptions());
    }

    public function test_output_is_rendered_once_and_reset_by_setters(): void
    {
        $pdf = Pdf::loadHTML('<p>x</p>');
        $first = $pdf->output();
        file_put_contents($this->fakeLog, '');
        $this->assertSame($first, $pdf->output());
        $this->assertSame('', file_get_contents($this->fakeLog), 'second output() must not run the binary');

        $pdf->setPaper('a5')->output();
        $this->assertSame('a5', $this->lastCall()['options']['paper']);
    }

    public function test_save_lets_the_binary_write_the_file(): void
    {
        $path = sys_get_temp_dir().'/rustpdf-test-'.uniqid().'.pdf';

        try {
            Pdf::loadHTML('<p>x</p>')->save($path);

            $args = $this->lastCall()['args'];
            $this->assertSame($path, $args[array_search('--output', $args) + 1]);
            $this->assertStringStartsWith('%PDF-', file_get_contents($path));
        } finally {
            @unlink($path);
        }
    }

    public function test_save_to_a_disk(): void
    {
        Storage::fake('pdfs');

        Pdf::loadHTML('<p>x</p>')->save('out/doc.pdf', 'pdfs');

        Storage::disk('pdfs')->assertExists('out/doc.pdf');
        $this->assertStringStartsWith('%PDF-', Storage::disk('pdfs')->get('out/doc.pdf'));
    }

    public function test_download_and_stream_responses(): void
    {
        $download = Pdf::loadHTML('<p>x</p>')->download('Fatura nº 1.pdf');
        $this->assertSame('application/pdf', $download->headers->get('Content-Type'));
        $this->assertStringStartsWith('attachment; filename="Fatura no 1.pdf"', $download->headers->get('Content-Disposition'));
        $this->assertStringContainsString("filename*=utf-8''Fatura%20n%C2%BA%201.pdf", $download->headers->get('Content-Disposition'));
        $this->assertStringStartsWith('%PDF-', $download->getContent());

        $stream = Pdf::loadHTML('<p>x</p>')->stream('a/b.pdf');
        $this->assertSame('inline; filename=a-b.pdf', $stream->headers->get('Content-Disposition'));
    }

    public function test_warnings_are_collected(): void
    {
        $pdf = Pdf::loadHTML('<p>FAKE_WARN</p>');
        $pdf->output();

        $codes = array_map(fn (Diagnostic $d) => $d->code, $pdf->getWarnings());
        $this->assertSame(['asset_not_found', 'engine'], $codes);
        $this->assertSame('img/x.png', $pdf->getWarnings()[0]->fields['url']);
    }

    public function test_set_warnings_throws_on_warnings_but_not_on_engine_noise(): void
    {
        try {
            Pdf::loadHTML('<p>FAKE_WARN</p>')->setWarnings(true)->output();
            $this->fail('expected a RenderException');
        } catch (RenderException $e) {
            $this->assertSame('asset_not_found', $e->diagnosticCode);
            $this->assertStringContainsString('img/x.png: not found', $e->getMessage());
            $this->assertStringNotContainsString('Unexpected token', $e->getMessage());
        }
    }

    public function test_show_warnings_from_config(): void
    {
        config(['rustpdf.show_warnings' => true]);

        $this->expectException(RenderException::class);
        Pdf::loadHTML('<p>FAKE_WARN</p>')->output();
    }

    public function test_strict_passes_the_flag(): void
    {
        Pdf::loadHTML('<p>x</p>')->setStrict()->output();

        $this->assertContains('--strict', $this->lastCall()['args']);
    }

    public function test_a_failed_render_throws_with_the_error_diagnostic(): void
    {
        try {
            Pdf::loadHTML('<p>FAKE_FAIL</p>')->output();
            $this->fail('expected a RenderException');
        } catch (RenderException $e) {
            $this->assertSame('render_failed', $e->diagnosticCode);
            $this->assertSame(4, $e->exitCode);
            $this->assertStringContainsString('[render_failed] engine exploded', $e->getMessage());
            $this->assertStringContainsString('[asset_not_found] a.png: not found', $e->getMessage());
            $this->assertCount(2, $e->diagnostics);
        }
    }

    public function test_timeout(): void
    {
        config(['rustpdf.timeout' => 1]);

        try {
            Pdf::loadHTML('<p>FAKE_SLEEP</p>')->output();
            $this->fail('expected a RenderException');
        } catch (RenderException $e) {
            $this->assertSame('timeout', $e->diagnosticCode);
        }
    }

    public function test_rendering_nothing_is_an_error(): void
    {
        $this->expectException(RenderException::class);
        $this->expectExceptionMessage('Nothing to render');

        app(Document::class)->output();
    }

    public function test_missing_binary(): void
    {
        config(['rustpdf.binary' => '/nope/htmlpdf']);

        $this->expectException(BinaryNotFoundException::class);
        $this->expectExceptionMessage('/nope/htmlpdf');

        Pdf::loadHTML('<p>x</p>')->output();
    }

    public function test_without_a_configured_binary_htmlpdf_must_be_on_the_path(): void
    {
        config(['rustpdf.binary' => null]);
        $path = getenv('PATH');
        putenv('PATH=/nonexistent');
        $_SERVER['PATH'] = '/nonexistent';

        try {
            $this->expectException(BinaryNotFoundException::class);
            $this->expectExceptionMessage('COPY --from=fellipesg/htmlpdf');
            Pdf::loadHTML('<p>x</p>')->output();
        } finally {
            putenv("PATH={$path}");
            $_SERVER['PATH'] = $path;
        }
    }

    public function test_non_utf8_input_is_converted(): void
    {
        Pdf::loadHTML(mb_convert_encoding('<p>Ação</p>', 'ISO-8859-1', 'UTF-8'), 'ISO-8859-1')->output();

        $this->assertStringContainsString('Ação', $this->lastCall()['html']);
    }

    public function test_version(): void
    {
        $this->assertSame("htmlpdf 0.0.0-fake\nfulgur 0.0.0", app(\RustPdf\Renderer::class)->version());
    }
}
