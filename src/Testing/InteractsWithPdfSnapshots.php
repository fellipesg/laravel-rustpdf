<?php

namespace RustPdf\Testing;

use RustPdf\PDF;
use RustPdf\Snapshot\Matcher;

/**
 * Pin a PDF in a PHPUnit test and fail when it changes. Use it in a test case:
 *
 *     $this->assertPdfMatchesSnapshot(Pdf::loadView('pdf.invoice', $data), 'invoice');
 *
 * The first run writes tests/__snapshots__/rustpdf/invoice.rustpdf.json and marks the test incomplete. With the
 * environment variable CI set a missing snapshot fails instead; RUSTPDF_UPDATE_SNAPSHOTS=1 rewrites it.
 * Needs poppler (pdftotext, pdfinfo, and pdftoppm for visual snapshots) on the machine that runs the tests.
 */
trait InteractsWithPdfSnapshots
{
    /**
     * @param  PDF|string  $pdfOrPath  a document, or the path of an existing PDF
     * @param  string  $name  the snapshot name, which is also its file name
     * @param  array{
     *     ignore_whitespace?: bool,
     *     max_dx?: float|int,
     *     max_dy?: float|int,
     *     max_step_dy?: float|int,
     *     min_line_match?: float|int,
     *     page_breaks?: bool,
     *     visual?: bool,
     *     max_pixel_diff?: float|int,
     *     max_rmse?: float|int,
     *     allow_remote?: bool,
     *     source?: 'rustpdf'|'dompdf',
     *     checks?: list<'rustpdf'|'dompdf'>,
     * }  $options  tolerances and switches, each defaulting to the value of the baseline's source
     */
    public function assertPdfMatchesSnapshot(PDF|string $pdfOrPath, string $name, array $options = []): void
    {
        $outcome = (new Matcher($this->pdfSnapshotDirectory()))->assert($pdfOrPath, $name, $options);

        foreach ($outcome['warnings'] as $warning) {
            $this->pdfSnapshotWarning($warning);
        }

        match ($outcome['status']) {
            'failed' => $this->fail($outcome['message']),
            'passed' => $this->addToAssertionCount(1),
            default => $this->markTestIncomplete($outcome['message']),
        };
    }

    /**
     * Where the snapshots live: `rustpdf.snapshots.path`, by default tests/__snapshots__/rustpdf.
     */
    protected function pdfSnapshotDirectory(): string
    {
        return Matcher::defaultDirectory();
    }

    /**
     * A stale accepted difference and the like. Written to stderr: raising a PHP warning would be turned into an
     * exception by Laravel's error handler.
     */
    protected function pdfSnapshotWarning(string $message): void
    {
        fwrite(STDERR, "\nWARNING: {$message}\n");
    }
}
