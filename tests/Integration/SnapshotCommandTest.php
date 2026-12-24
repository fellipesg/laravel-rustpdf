<?php

namespace RustPdf\Tests\Integration;

use Illuminate\Filesystem\Filesystem;
use Illuminate\Support\Facades\Artisan;
use RustPdf\Tests\TestCase;
use Symfony\Component\Process\ExecutableFinder;
use Symfony\Component\Process\Process;

/**
 * `php artisan rustpdf:snapshot` against the real htmlpdf and poppler. Skipped when either is missing, unless
 * RUSTPDF_REQUIRE_BINARY is set (see RealBinaryTest).
 */
class SnapshotCommandTest extends TestCase
{
    private string $dir;

    /** @var array<string, string|false> */
    private array $env = [];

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
        foreach (['pdftotext', 'pdfinfo', 'pdftoppm'] as $program) {
            if ((new Process([$program, '-v']))->run() !== 0) {
                $this->skipOrFail("{$program} (poppler-utils) is not installed");
            }
        }

        foreach (['CI', 'RUSTPDF_UPDATE_SNAPSHOTS', 'RUSTPDF_POPPLER_PATH'] as $name) {
            $this->env[$name] = getenv($name);
            putenv($name);
        }

        $this->dir = sys_get_temp_dir().'/rustpdf-snapcmd-'.uniqid();
        mkdir($this->dir, 0777, true);
        config(['rustpdf.snapshots.path' => $this->dir.'/snapshots', 'rustpdf.snapshots.documents' => []]);
    }

    protected function tearDown(): void
    {
        foreach ($this->env as $name => $value) {
            $value === false ? putenv($name) : putenv("{$name}={$value}");
        }
        if (isset($this->dir)) {
            (new Filesystem)->deleteDirectory($this->dir);
        }

        parent::tearDown();
    }

    private function skipOrFail(string $reason): void
    {
        if (filter_var(getenv('RUSTPDF_REQUIRE_BINARY'), FILTER_VALIDATE_BOOLEAN)) {
            $this->fail("RUSTPDF_REQUIRE_BINARY is set but the real-binary suite cannot run: {$reason}");
        }

        $this->markTestSkipped($reason);
    }

    private function file(string $name): string
    {
        return "{$this->dir}/snapshots/{$name}";
    }

    /**
     * @param  array<string, mixed>  $arguments
     * @return array{int, string} the exit code and the output
     */
    private function snapshot(array $arguments): array
    {
        $code = Artisan::call('rustpdf:snapshot', $arguments);

        return [$code, Artisan::output()];
    }

    private function dataFile(string $title): string
    {
        file_put_contents($file = $this->dir.'/data.json', json_encode(['title' => $title]));

        return $file;
    }

    public function test_create_then_check_passes(): void
    {
        [$code, $output] = $this->snapshot(['view' => 'snap-a']);
        $this->assertSame(0, $code, $output);
        $this->assertStringContainsString('created snap-a: snapshot created: ', $output);
        $this->assertFileExists($this->file('snap-a.rustpdf.json'));

        [$code, $output] = $this->snapshot(['view' => 'snap-a', '--check' => true]);
        $this->assertSame(0, $code, $output);
        $this->assertStringContainsString('OK snap-a', $output);

        // Without --check an existing baseline is compared, not rewritten.
        [$code, $output] = $this->snapshot(['view' => 'snap-a']);
        $this->assertSame(0, $code, $output);
        $this->assertStringContainsString('OK snap-a', $output);
    }

    public function test_a_changed_view_makes_check_fail_with_the_readable_diff(): void
    {
        $this->snapshot(['view' => 'snap-a', '--data' => $this->dataFile('One')]);
        $before = file_get_contents($this->file('snap-a.rustpdf.json'));

        [$code, $output] = $this->snapshot(['view' => 'snap-a', '--check' => true, '--data' => $this->dataFile('Another title')]);

        $this->assertSame(1, $code, $output);
        $this->assertStringContainsString("FAILED snap-a: The PDF no longer matches the rustpdf snapshot 'snap-a'", $output);
        $this->assertStringContainsString('Heading Another title', $output);
        $this->assertSame($before, file_get_contents($this->file('snap-a.rustpdf.json')), '--check never writes a baseline');
    }

    public function test_check_with_a_missing_baseline_fails_and_writes_nothing(): void
    {
        [$code, $output] = $this->snapshot(['view' => 'snap-a', '--check' => true]);

        $this->assertSame(1, $code, $output);
        $this->assertStringContainsString('FAILED snap-a: PDF snapshot missing', $output);
        $this->assertDirectoryDoesNotExist($this->dir.'/snapshots');
    }

    public function test_the_default_run_compares_an_existing_baseline_and_fails_on_a_difference(): void
    {
        $this->snapshot(['view' => 'snap-a', '--data' => $this->dataFile('One')]);

        [$code, $output] = $this->snapshot(['view' => 'snap-a', '--data' => $this->dataFile('Two')]);

        $this->assertSame(1, $code, $output);
        $this->assertStringContainsString('FAILED snap-a', $output);
    }

    public function test_update_rewrites_the_baseline(): void
    {
        $this->snapshot(['view' => 'snap-a', '--data' => $this->dataFile('One')]);

        [$code, $output] = $this->snapshot(['view' => 'snap-a', '--update' => true, '--data' => $this->dataFile('Two')]);
        $this->assertSame(0, $code, $output);
        $this->assertStringContainsString('updated snap-a: snapshot updated: ', $output);
        $this->assertStringContainsString('Heading Two', file_get_contents($this->file('snap-a.rustpdf.json')));

        [$code, $output] = $this->snapshot(['view' => 'snap-a', '--check' => true, '--data' => $this->dataFile('Two')]);
        $this->assertSame(0, $code, $output);
    }

    public function test_the_name_option_names_the_files_and_the_default_replaces_dots(): void
    {
        $this->snapshot(['view' => 'snap-b', '--name' => 'custom']);
        $this->assertFileExists($this->file('custom.rustpdf.json'));

        // view('snap-a') has no dots; a dotted name becomes dashes.
        mkdir(__DIR__.'/../fixtures/views/dotted', 0777, true);
        copy(__DIR__.'/../fixtures/views/snap-b.blade.php', __DIR__.'/../fixtures/views/dotted/doc.blade.php');
        try {
            $this->snapshot(['view' => 'dotted.doc']);
        } finally {
            unlink(__DIR__.'/../fixtures/views/dotted/doc.blade.php');
            rmdir(__DIR__.'/../fixtures/views/dotted');
        }
        $this->assertFileExists($this->file('dotted-doc.rustpdf.json'));
    }

    public function test_all_runs_every_configured_document(): void
    {
        file_put_contents($php = $this->dir.'/data.php', '<?php return ["title" => "From PHP"];');
        config(['rustpdf.snapshots.documents' => [
            ['view' => 'snap-a', 'data' => $php, 'name' => 'first', 'options' => []],
            ['view' => 'snap-b', 'data' => null, 'name' => null, 'options' => []],
        ]]);

        [$code, $output] = $this->snapshot(['--all' => true]);
        $this->assertSame(0, $code, $output);
        $this->assertStringContainsString('created first', $output);
        $this->assertStringContainsString('created snap-b', $output);
        $this->assertStringContainsString('2 document(s): 2 created.', $output);
        $this->assertStringContainsString('Heading From PHP', file_get_contents($this->file('first.rustpdf.json')));

        [$code, $output] = $this->snapshot(['--all' => true, '--check' => true]);
        $this->assertSame(0, $code, $output);
        $this->assertStringContainsString('2 document(s): 2 OK.', $output);

        // One document changes: the other still reports OK, and the run fails.
        config(['rustpdf.snapshots.documents.0.data' => ['title' => 'Changed']]);
        [$code, $output] = $this->snapshot(['--all' => true, '--check' => true]);
        $this->assertSame(1, $code, $output);
        $this->assertStringContainsString('FAILED first', $output);
        $this->assertStringContainsString('OK snap-b', $output);
        $this->assertStringContainsString('2 document(s): 1 FAILED, 1 OK.', $output);
    }

    public function test_strict_fails_on_a_stale_accepted_difference_and_plain_check_only_warns(): void
    {
        $this->snapshot(['view' => 'snap-a']);
        file_put_contents($this->file('snap-a.accepted.json'), json_encode([
            ['page' => 1, 'text' => 'Gone', 'kind' => 'removed', 'reason' => 'old row'],
        ]));

        [$code, $output] = $this->snapshot(['view' => 'snap-a', '--check' => true]);
        $this->assertSame(0, $code, $output);
        $this->assertStringContainsString('stale', $output);

        [$code, $output] = $this->snapshot(['view' => 'snap-a', '--check' => true, '--strict' => true]);
        $this->assertSame(1, $code, $output);
        $this->assertStringContainsString('FAILED snap-a', $output);
        $this->assertStringContainsString('stale', $output);
    }

    public function test_visual_baselines_are_written_and_checked(): void
    {
        [$code, $output] = $this->snapshot(['view' => 'snap-a', '--visual' => true]);
        $this->assertSame(0, $code, $output);
        $this->assertFileExists($this->file('snap-a.rustpdf.p1.png'));

        [$code, $output] = $this->snapshot(['view' => 'snap-a', '--visual' => true, '--check' => true]);
        $this->assertSame(0, $code, $output);

        unlink($this->file('snap-a.rustpdf.p1.png'));
        [$code, $output] = $this->snapshot(['view' => 'snap-a', '--visual' => true, '--check' => true]);
        $this->assertSame(1, $code, $output);
        $this->assertFileDoesNotExist($this->file('snap-a.rustpdf.p1.png'));
    }

    public function test_a_dompdf_baseline_is_created_and_a_rustpdf_render_checks_against_it(): void
    {
        if (! class_exists(\Barryvdh\DomPDF\PDF::class)) {
            $this->markTestSkipped('barryvdh/laravel-dompdf is not installed.');
        }

        [$code, $output] = $this->snapshot(['view' => 'snap-a', '--from' => 'dompdf']);
        $this->assertSame(0, $code, $output);
        $this->assertFileExists($this->file('snap-a.dompdf.json'));
        $this->assertFileDoesNotExist($this->file('snap-a.rustpdf.json'));
        $json = json_decode(file_get_contents($this->file('snap-a.dompdf.json')), true);
        $this->assertSame('dompdf', $json['source']);
        $this->assertNotNull($json['dompdf']);

        [$code, $output] = $this->snapshot(['view' => 'snap-a', '--check' => true]);
        $this->assertSame(0, $code, $output);
        $this->assertStringContainsString('OK snap-a', $output);
        $this->assertFileDoesNotExist($this->file('snap-a.rustpdf.json'));

        [$code, $output] = $this->snapshot(['view' => 'snap-a', '--check' => true, '--data' => $this->dataFile('Not the same')]);
        $this->assertSame(1, $code, $output);
        $this->assertStringContainsString('dompdf snapshot', $output);
    }

    public function test_a_dompdf_render_is_not_compared_with_a_rustpdf_baseline(): void
    {
        if (! class_exists(\Barryvdh\DomPDF\PDF::class)) {
            $this->markTestSkipped('barryvdh/laravel-dompdf is not installed.');
        }

        $this->snapshot(['view' => 'snap-a', '--data' => $this->dataFile('One')]);

        [$code, $output] = $this->snapshot(['view' => 'snap-a', '--from' => 'dompdf', '--data' => $this->dataFile('Something else entirely')]);

        $this->assertSame(0, $code, $output);
        $this->assertStringContainsString('created snap-a', $output);
        $this->assertFileExists($this->file('snap-a.dompdf.json'));
    }

    public function test_the_rustpdf_baseline_is_created_even_when_the_dompdf_one_differs(): void
    {
        if (! class_exists(\Barryvdh\DomPDF\PDF::class)) {
            $this->markTestSkipped('barryvdh/laravel-dompdf is not installed.');
        }

        $this->snapshot(['view' => 'snap-a', '--from' => 'dompdf', '--data' => $this->dataFile('One')]);

        [$code, $output] = $this->snapshot(['view' => 'snap-a', '--data' => $this->dataFile('A quite different title')]);

        $this->assertSame(1, $code, $output);
        $this->assertStringContainsString('dompdf snapshot', $output);
        $this->assertStringContainsString('snapshot created: ', $output);
        $this->assertFileExists($this->file('snap-a.rustpdf.json'));

        // The rustpdf baseline exists now: --check reports only the dompdf differences.
        [$code, $output] = $this->snapshot(['view' => 'snap-a', '--check' => true, '--data' => $this->dataFile('A quite different title')]);
        $this->assertSame(1, $code, $output);
        $this->assertStringContainsString('dompdf snapshot', $output);
        $this->assertStringNotContainsString('rustpdf snapshot', $output);
    }
}
