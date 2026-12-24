<?php

namespace RustPdf\Tests\Integration;

use Illuminate\Filesystem\Filesystem;
use PHPUnit\Framework\AssertionFailedError;
use PHPUnit\Framework\IncompleteTestError;
use RustPdf\Exceptions\SnapshotException;
use RustPdf\Facades\Pdf;
use RustPdf\Testing\InteractsWithPdfSnapshots;
use RustPdf\Tests\TestCase;
use Symfony\Component\Process\ExecutableFinder;
use Symfony\Component\Process\Process;

/**
 * assertPdfMatchesSnapshot() against the real htmlpdf and poppler. Skipped when either is missing, unless
 * RUSTPDF_REQUIRE_BINARY is set (see RealBinaryTest).
 */
class PdfSnapshotTest extends TestCase
{
    use InteractsWithPdfSnapshots;

    private string $dir;

    /** @var list<string> */
    private array $warnings = [];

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

        $this->dir = sys_get_temp_dir().'/rustpdf-snap-'.uniqid();
        mkdir($this->dir, 0777, true);
        config(['rustpdf.snapshots.path' => $this->dir.'/snapshots']);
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

    protected function pdfSnapshotWarning(string $message): void
    {
        $this->warnings[] = $message;
    }

    private function items(int $count, string $before = ''): \RustPdf\PDF
    {
        $html = '<style>p{margin:0}</style>'.$before;
        for ($n = 1; $n <= $count; $n++) {
            $html .= "<p>Item {$n}</p>";
        }

        return Pdf::loadHTML($html)->setPaper('a4');
    }

    private function snapshotFile(string $suffix): string
    {
        return "{$this->dir}/snapshots/{$suffix}";
    }

    /**
     * @param  array<string, mixed>  $options
     * @return 'passed'|'incomplete'|string the failure message
     */
    private function attempt(\RustPdf\PDF|string $pdf, string $name, array $options = []): string
    {
        try {
            $this->assertPdfMatchesSnapshot($pdf, $name, $options);
        } catch (IncompleteTestError $e) {
            return 'incomplete: '.$e->getMessage();
        } catch (AssertionFailedError $e) {
            return $e->getMessage();
        }

        return 'passed';
    }

    public function test_the_first_run_creates_the_snapshot_and_the_second_passes(): void
    {
        $this->assertStringStartsWith('incomplete: snapshot created: ', $this->attempt($this->items(90), 'list'));

        $json = json_decode(file_get_contents($this->snapshotFile('list.rustpdf.json')), true);
        $this->assertSame(1, $json['format']);
        $this->assertSame('rustpdf', $json['source']);
        $this->assertCount(3, $json['pages']);
        $this->assertStringStartsWith('htmlpdf ', $json['htmlpdf']);
        $this->assertSame('Item 1', $json['pages'][0]['first']);
        $this->assertSame('Item 90', $json['pages'][2]['last']);
        $this->assertSame('dompdf', $json['layout']['line_height']);

        $this->assertSame('passed', $this->attempt($this->items(90), 'list'));
    }

    public function test_a_changed_template_fails_with_a_readable_diff_naming_the_moved_page_break(): void
    {
        $this->attempt($this->items(90), 'list');

        $message = $this->attempt($this->items(90, '<p>Extra one</p><p>Extra two</p><p>Extra three</p>'), 'list');

        $this->assertStringContainsString("The PDF no longer matches the rustpdf snapshot 'list'", $message);
        $this->assertMatchesRegularExpression("/page 2 starts with 'Item \d+' instead of 'Item \d+'/", $message);
        $this->assertStringContainsString("page 1: line inserted: 'Extra one'", $message);
        $this->assertStringNotContainsString('line removed', $message, 'lines that only crossed a page break are not reported again');
        $this->assertStringNotContainsString('more', $message, 'drifting lines are reported once per run, not line by line');
        $this->assertStringContainsString('list.rustpdf.diff.txt', $message);
        $this->assertFileExists($this->snapshotFile('list.rustpdf.diff.txt'));
        $this->assertStringContainsString("page 2 starts with 'Item ", file_get_contents($this->snapshotFile('list.rustpdf.diff.txt')));

        // The report goes away when the PDF matches again.
        $this->assertSame('passed', $this->attempt($this->items(90), 'list'));
        $this->assertFileDoesNotExist($this->snapshotFile('list.rustpdf.diff.txt'));
    }

    public function test_tolerances_decide_what_a_small_move_is(): void
    {
        $shifted = fn (int $pt) => Pdf::loadHTML("<style>p{margin:0}</style><p>Head</p><p style=\"padding-left:{$pt}pt\">Total</p>");
        $this->attempt($shifted(10), 'small');

        $this->assertSame('passed', $this->attempt($shifted(11), 'small'));
        $this->assertStringContainsString("line 'Total' moved 3 pt right", $this->attempt($shifted(13), 'small'));
        $this->assertSame('passed', $this->attempt($shifted(13), 'small', ['max_dx' => 3]));
    }

    public function test_accepted_differences_are_honoured_and_stale_ones_warn(): void
    {
        $page = fn (int $pt) => Pdf::loadHTML("<style>p{margin:0}</style><p>Head</p><p style=\"padding-left:{$pt}pt\">Total</p><p>Foot</p>");
        $this->attempt($page(10), 'acc');
        $this->assertStringContainsString("line 'Total' moved 3 pt right", $this->attempt($page(13), 'acc'));

        file_put_contents($this->snapshotFile('acc.accepted.json'), json_encode([
            ['page' => 1, 'text' => 'Total', 'kind' => 'moved', 'max_dx' => 3.0, 'reason' => 'new padding'],
            ['page' => 1, 'text' => 'Gone', 'kind' => 'removed', 'reason' => 'old row'],
        ]));

        $this->assertSame('passed', $this->attempt($page(13), 'acc'));
        $this->assertCount(1, $this->warnings);
        $this->assertStringContainsString('stale', $this->warnings[0]);
        $this->assertStringContainsString('Gone', $this->warnings[0]);

        // Past the accepted limit it fails again.
        $this->assertStringContainsString("line 'Total' moved 5 pt right", $this->attempt($page(15), 'acc'));
    }

    public function test_update_mode_rewrites_the_snapshot_instead_of_failing(): void
    {
        $this->attempt($this->items(10), 'upd');
        putenv('RUSTPDF_UPDATE_SNAPSHOTS=1');

        $this->assertStringStartsWith('incomplete: snapshot updated: ', $this->attempt($this->items(12), 'upd'));

        putenv('RUSTPDF_UPDATE_SNAPSHOTS');
        $this->assertSame('passed', $this->attempt($this->items(12), 'upd'));
    }

    public function test_a_missing_snapshot_fails_when_ci_is_set(): void
    {
        putenv('CI=true');

        $message = $this->attempt($this->items(5), 'ci');

        $this->assertStringStartsWith('PDF snapshot missing: ', $message);
        $this->assertStringContainsString('CI is set', $message);
        $this->assertFileDoesNotExist($this->snapshotFile('ci.rustpdf.json'));

        putenv('RUSTPDF_UPDATE_SNAPSHOTS=1');
        $this->assertStringStartsWith('incomplete: snapshot updated', $this->attempt($this->items(5), 'ci'));
    }

    public function test_a_missing_poppler_is_an_error_that_says_how_to_install_it(): void
    {
        putenv('RUSTPDF_POPPLER_PATH=/nonexistent/poppler');

        try {
            $this->assertPdfMatchesSnapshot($this->items(3), 'nopoppler');
            $this->fail('A missing poppler must not pass silently.');
        } catch (SnapshotException $e) {
            $this->assertStringContainsString('pdfinfo', $e->getMessage());
            $this->assertStringContainsString('apt-get install poppler-utils', $e->getMessage());
            $this->assertStringContainsString('brew install poppler', $e->getMessage());
        }
    }

    public function test_a_pdf_rendered_with_remote_enabled_is_refused_unless_allowed(): void
    {
        $pdf = $this->items(3)->setOption('remote_enabled', true);

        try {
            $this->assertPdfMatchesSnapshot($pdf, 'remote');
            $this->fail('remote_enabled must be refused.');
        } catch (SnapshotException $e) {
            $this->assertStringContainsString('remote_enabled', $e->getMessage());
        }

        $this->assertStringStartsWith('incomplete: snapshot created', $this->attempt($pdf, 'remote', ['allow_remote' => true]));
    }

    public function test_a_path_to_an_existing_pdf_can_be_pinned_as_a_dompdf_baseline_next_to_the_rustpdf_one(): void
    {
        $path = $this->dir.'/existing.pdf';
        $this->items(90)->save($path);

        $this->attempt($this->items(90), 'both');
        $this->assertStringStartsWith('incomplete: snapshot created', $this->attempt($path, 'both', ['source' => 'dompdf']));
        $this->assertFileExists($this->snapshotFile('both.dompdf.json'));
        $this->assertSame('dompdf', json_decode(file_get_contents($this->snapshotFile('both.dompdf.json')), true)['source']);

        // Every baseline that exists is checked, each with its own tolerances.
        $this->assertSame('passed', $this->attempt($this->items(90), 'both'));
        $message = $this->attempt($this->items(90, '<p>Extra one</p><p>Extra two</p><p>Extra three</p>'), 'both');
        $this->assertStringContainsString("rustpdf snapshot 'both'", $message);
        $this->assertStringContainsString("dompdf snapshot 'both'", $message);
    }

    public function test_a_dompdf_pdf_is_never_compared_with_a_rustpdf_baseline(): void
    {
        $this->attempt($this->items(90), 'solo');
        $path = $this->dir.'/other.pdf';
        $this->items(40)->save($path);

        // Only a rustpdf baseline exists: nothing to compare with, so the dompdf baseline is created.
        $this->assertStringStartsWith('incomplete: snapshot created', $this->attempt($path, 'solo', ['source' => 'dompdf']));
        $this->assertFileExists($this->snapshotFile('solo.dompdf.json'));
        $this->assertFileDoesNotExist($this->snapshotFile('solo.rustpdf.diff.txt'));
    }

    public function test_a_missing_baseline_of_the_renders_own_source_is_created_even_when_another_baseline_fails(): void
    {
        $path = $this->dir.'/old.pdf';
        $this->items(90)->save($path);
        $this->attempt($path, 'mig', ['source' => 'dompdf']);

        $message = $this->attempt($this->items(40), 'mig', ['source' => 'rustpdf']);

        $this->assertStringContainsString("dompdf snapshot 'mig'", $message);
        $this->assertStringContainsString('snapshot created: ', $message);
        $this->assertStringStartsNotWith('incomplete', $message);
        $this->assertFileExists($this->snapshotFile('mig.rustpdf.json'));
    }

    public function test_the_visual_option_passes_against_itself_and_fails_on_a_visible_change(): void
    {
        $block = fn (string $color) => Pdf::loadHTML("<p>Same text</p><div style=\"height:200pt;background:{$color}\"></div>");

        $this->assertStringStartsWith('incomplete: snapshot created', $this->attempt($block('#000'), 'vis', ['visual' => true]));
        $this->assertFileExists($this->snapshotFile('vis.rustpdf.p1.png'));
        $this->assertSame('passed', $this->attempt($block('#000'), 'vis', ['visual' => true]));

        // Same text and positions: only the pixels tell.
        $message = $this->attempt($block('#f00'), 'vis', ['visual' => true]);

        $this->assertStringContainsString('page 1 looks different', $message);
        $this->assertStringContainsString('of the pixels differ', $message);
        $this->assertFileExists($this->snapshotFile('vis.rustpdf.p1.diff.png'));
        $this->assertSame('passed', $this->attempt($block('#f00'), 'vis'), 'without the visual option the pixels are not compared');
    }
}
