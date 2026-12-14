<?php

namespace RustPdf\Tests\Feature;

use InvalidArgumentException;
use RustPdf\BatchItemResult;
use RustPdf\Exceptions\RenderException;
use RustPdf\Facades\Pdf;
use RustPdf\Tests\TestCase;

class BatchTest extends TestCase
{
    private string $dir;

    protected function setUp(): void
    {
        parent::setUp();
        $this->dir = sys_get_temp_dir().'/rustpdf-batch-'.uniqid();
        mkdir($this->dir);
    }

    protected function tearDown(): void
    {
        array_map('unlink', glob($this->dir.'/*') ?: []);
        @rmdir($this->dir);
        parent::tearDown();
    }

    public function test_one_process_renders_every_document_to_its_file(): void
    {
        $result = Pdf::batch()
            ->setPaper('a5')
            ->addView('invoice', ['number' => 1, 'customer' => 'Ana'], "{$this->dir}/a.pdf", id: 'a')
            ->addHtml('<p>b</p>', "{$this->dir}/b.pdf", ['margin' => 10], id: 'b')
            ->addFile(__DIR__.'/../fixtures/page.html', "{$this->dir}/c.pdf", id: 'c')
            ->jobs(2)
            ->run();

        $this->assertCount(3, $result);
        $this->assertTrue($result->allSucceeded());
        $this->assertSame(['a', 'b', 'c'], array_map(fn (BatchItemResult $i) => $i->id, $result->items), 'results follow the order added, not completion');
        foreach (['a', 'b', 'c'] as $name) {
            $this->assertStringStartsWith('%PDF-', file_get_contents("{$this->dir}/{$name}.pdf"));
        }
        $this->assertSame("{$this->dir}/a.pdf", $result->get('a')->output);
        $this->assertGreaterThan(0, $result->get('a')->bytes);

        $call = $this->lastCall();
        $this->assertSame(['batch', '--jobs', '2'], $call['args']);
        $this->assertCount(3, $call['jobs']);
        [$a, $b, $c] = $call['jobs'];
        $this->assertStringContainsString('Fatura 1', $a['html']);
        $this->assertSame('a5', $a['options']['paper']);
        $this->assertSame(public_path(), $a['options']['base_path']);
        $this->assertSame(10, $b['options']['margin']);
        $this->assertSame('a5', $b['options']['paper'], 'batch-wide options apply to every document');
        $this->assertArrayHasKey('input', $c);
        $this->assertArrayNotHasKey('html', $c);
        $this->assertArrayNotHasKey('base_path', $c['options'] ?? []);
    }

    public function test_item_options_override_the_batch_ones_and_do_not_leak(): void
    {
        Pdf::batch()
            ->setPaper('a4')
            ->addHtml('<p>1</p>', "{$this->dir}/1.pdf", ['paper' => 'letter'])
            ->addHtml('<p>2</p>', "{$this->dir}/2.pdf")
            ->run();

        $jobs = $this->lastCall()['jobs'];
        $this->assertSame('letter', $jobs[0]['options']['paper']);
        $this->assertSame('a4', $jobs[1]['options']['paper']);
        $this->assertSame([0, 1], [$jobs[0]['id'], $jobs[1]['id']], 'ids default to the position');
    }

    public function test_a_failing_document_does_not_stop_the_others(): void
    {
        $result = Pdf::batch()
            ->addHtml('<p>ok</p>', "{$this->dir}/ok.pdf", id: 'ok')
            ->addHtml('<p>FAKE_FAIL</p>', "{$this->dir}/bad.pdf", id: 'bad')
            ->addHtml('<p>FAKE_WARN</p>', "{$this->dir}/warn.pdf", id: 'warn')
            ->run();

        $this->assertFalse($result->allSucceeded());
        $this->assertCount(2, $result->successful());
        $this->assertCount(1, $result->failed());
        $bad = $result->get('bad');
        $this->assertTrue($bad->failed());
        $this->assertNull($bad->output);
        $this->assertSame('render_failed', $bad->errorCode());
        $this->assertSame('engine exploded', $bad->errorMessage());
        $this->assertFileDoesNotExist("{$this->dir}/bad.pdf");
        $this->assertFileExists("{$this->dir}/warn.pdf");
        $this->assertSame('asset_not_found', $result->get('warn')->diagnostics[0]->code);
        $this->assertSame('img/x.png', $result->get('warn')->diagnostics[0]->fields['url']);
    }

    public function test_throw_if_failed_names_each_failed_document(): void
    {
        $result = Pdf::batch()
            ->addHtml('<p>FAKE_FAIL</p>', "{$this->dir}/bad.pdf", id: 'inv-9')
            ->run();

        try {
            $result->throwIfFailed();
            $this->fail('expected a RenderException');
        } catch (RenderException $e) {
            $this->assertSame('render_failed', $e->diagnosticCode);
            $this->assertStringContainsString('[inv-9] render_failed: engine exploded', $e->getMessage());
        }
    }

    public function test_a_failure_of_the_process_itself_throws(): void
    {
        try {
            Pdf::batch()->addHtml('FAKE_BATCH_DIE', "{$this->dir}/x.pdf")->run();
            $this->fail('expected a RenderException');
        } catch (RenderException $e) {
            $this->assertSame(2, $e->exitCode);
            $this->assertSame('usage', $e->diagnosticCode);
        }
    }

    public function test_add_many_and_the_items_argument_of_the_facade(): void
    {
        $result = Pdf::batch([
            ['view' => 'invoice', 'data' => ['number' => 3, 'customer' => 'Zé'], 'output' => "{$this->dir}/v.pdf", 'id' => 'v'],
            ['html' => '<p>h</p>', 'output' => "{$this->dir}/h.pdf", 'options' => ['title' => 'T']],
            ['file' => __DIR__.'/../fixtures/page.html', 'output' => "{$this->dir}/f.pdf", 'strict' => true],
        ])->run();

        $this->assertCount(3, $result);
        $jobs = $this->lastCall()['jobs'];
        $this->assertSame('T', $jobs[1]['options']['title']);
        $this->assertTrue($jobs[2]['strict']);
        $this->assertArrayNotHasKey('strict', $jobs[0]);
    }

    public function test_empty_batch_does_not_run_the_binary(): void
    {
        $this->assertCount(0, Pdf::batch()->run());
        $this->assertSame('', file_get_contents($this->fakeLog));
    }

    public function test_bad_items_are_rejected_before_running(): void
    {
        $this->expectException(InvalidArgumentException::class);
        Pdf::batch([['html' => '<p>x</p>']]);
    }

    public function test_duplicate_ids_are_rejected(): void
    {
        $batch = Pdf::batch()->addHtml('<p>1</p>', "{$this->dir}/1.pdf", id: 'same');

        $this->expectException(InvalidArgumentException::class);
        $batch->addHtml('<p>2</p>', "{$this->dir}/2.pdf", id: 'same');
    }

    public function test_jobs_must_be_positive(): void
    {
        $this->expectException(InvalidArgumentException::class);
        Pdf::batch()->jobs(0);
    }
}
