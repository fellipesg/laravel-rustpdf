<?php

namespace RustPdf\Snapshot;

use Composer\InstalledVersions;
use Illuminate\Container\Container;
use InvalidArgumentException;
use RustPdf\Exceptions\SnapshotException;
use RustPdf\PDF;
use Throwable;

/**
 * One snapshot assertion, without PHPUnit: finds the baselines that exist for a name, compares the PDF with each,
 * writes reports, creates or updates baselines. InteractsWithPdfSnapshots turns the outcome into a pass, an
 * incomplete test or a failure.
 *
 * Files, in the snapshots directory: `<name>.<source>.json` (structure), `<name>.<source>.p<N>.png` (visual
 * baseline), `<name>.accepted.json` (written by the user, never by this class), and the generated
 * `<name>.<source>.diff.txt` and `<name>.<source>.p<N>.diff.png`.
 *
 * @phpstan-import-type Accepted from Comparator
 */
class Matcher
{
    public const SOURCES = ['rustpdf', 'dompdf'];

    private const OPTIONS = [
        'ignore_whitespace', 'max_dx', 'max_dy', 'max_step_dy', 'min_line_match', 'page_breaks',
        'visual', 'max_pixel_diff', 'max_rmse', 'allow_remote', 'source', 'checks',
    ];

    /** The render options that change the layout, recorded in a rustpdf baseline and compared. */
    private const LAYOUT_OPTIONS = ['paper', 'orientation', 'margin', 'line_height', 'box_sizing', 'default_font'];

    private const ACCEPTED_KINDS = ['moved', 'text', 'inserted', 'removed', 'page_break'];

    private readonly bool $ci;

    private readonly bool $update;

    private readonly bool $check;

    private readonly bool $strict;

    private readonly Extractor $extractor;

    private readonly Raster $raster;

    private readonly Comparator $comparator;

    /**
     * `$ci` and `$update` default to the CI and RUSTPDF_UPDATE_SNAPSHOTS environment variables. `$check` compares
     * only: it never writes a baseline and a missing one is a failure. `$strict` makes a stale accepted difference
     * a failure too. The last two are for `rustpdf:snapshot --check [--strict]`; the assertion uses neither.
     */
    public function __construct(
        private readonly string $directory,
        ?bool $ci = null,
        ?bool $update = null,
        ?Poppler $poppler = null,
        bool $check = false,
        bool $strict = false,
    ) {
        $poppler ??= new Poppler;
        $this->ci = $ci ?? (string) getenv('CI') !== '';
        $this->update = $update ?? filter_var(getenv('RUSTPDF_UPDATE_SNAPSHOTS'), FILTER_VALIDATE_BOOLEAN);
        $this->check = $check;
        $this->strict = $strict;
        $this->extractor = new Extractor($poppler);
        $this->raster = new Raster($poppler);
        $this->comparator = new Comparator;
    }

    /**
     * The directory of the application's snapshots: `rustpdf.snapshots.path`, else tests/__snapshots__/rustpdf
     * under the application's base path, else under the working directory.
     */
    public static function defaultDirectory(): string
    {
        $container = Container::getInstance();

        if ($container->bound('config') && is_string($path = $container->make('config')->get('rustpdf.snapshots.path')) && $path !== '') {
            return $path;
        }

        $base = method_exists($container, 'basePath') ? $container->basePath() : (string) getcwd();

        return rtrim($base, '/\\').'/tests/__snapshots__/rustpdf';
    }

    /**
     * @param  array<string, mixed>  $options
     * @return array{status: 'passed'|'created'|'updated'|'failed', message: string, warnings: list<string>}
     */
    public function assert(PDF|string $input, string $name, array $options = []): array
    {
        $this->validate($name, $options);

        $source = $options['source'] ?? 'rustpdf';
        $visual = (bool) ($options['visual'] ?? false);
        // A PDF that dompdf made is only ever compared with the dompdf baseline: the engines differ.
        $checks = $options['checks'] ?? ($source === 'dompdf' && is_string($input) ? ['dompdf'] : self::SOURCES);
        $warnings = [];

        if ($input instanceof PDF && ! ($options['allow_remote'] ?? false) && ($input->getOptions()['remote_enabled'] ?? false)) {
            throw new SnapshotException('This PDF was rendered with remote_enabled on, so it depends on the network and cannot be pinned. Turn it off, or pass allow_remote => true.');
        }

        $path = $input instanceof PDF ? $this->write($input) : $input;

        try {
            if (! is_file($path)) {
                throw new InvalidArgumentException("No PDF at {$path}.");
            }

            $current = $this->snapshotOf($input, $path, $source);
            $accepted = $this->accepted($name);
            $used = [];
            $rasters = [];
            $failures = [];

            $existing = array_values(array_filter(
                array_intersect(self::SOURCES, $checks),
                fn (string $s) => is_file($this->file($name, $s, 'json')) && ! ($this->update && $s === $source),
            ));

            foreach ($existing as $existingSource) {
                $baseline = Snapshot::fromJson((string) file_get_contents($this->file($name, $existingSource, 'json')));
                $result = $this->comparator->compare($baseline, $current, $options, $accepted);
                $differences = $result['differences'];
                $used = array_merge($used, $result['used']);

                if ($visual) {
                    if (! is_file($this->file($name, $existingSource, 'p1.png')) && $current->pageCount() > 0) {
                        $warnings[] = "No visual baseline for the {$existingSource} snapshot '{$name}', so it was not compared visually.";
                    } else {
                        array_push($differences, ...$this->compareVisual($name, $existingSource, $path, $current->pageCount(), $options, $rasters));
                    }
                }

                $report = $this->file($name, $existingSource, 'diff.txt');
                if ($differences === []) {
                    $this->deleteReports($name, $existingSource);

                    continue;
                }

                $this->put($report, Report::full($name, $baseline, $differences, $result['notes'], Comparator::stale($accepted, $result['used'])));
                $failures[] = Report::short($name, $existingSource, $differences, $result['notes'], $report);
            }

            if (! $this->update && ! $this->strict) {
                foreach (Comparator::stale($accepted, array_values(array_unique($used))) as $entry) {
                    $warnings[] = "Accepted difference matched nothing (stale), remove it from {$name}.accepted.json: "
                        .json_encode($entry, JSON_UNESCAPED_UNICODE | JSON_UNESCAPED_SLASHES);
                }
            }

            if ($this->strict && ! $this->update) {
                foreach (Comparator::stale($accepted, array_values(array_unique($used))) as $entry) {
                    $failures[] = "Accepted difference matched nothing (stale), remove it from {$name}.accepted.json: "
                        .json_encode($entry, JSON_UNESCAPED_UNICODE | JSON_UNESCAPED_SLASHES);
                }
            }

            if ($failures !== []) {
                $message = implode("\n\n", $failures);

                // The baseline of this render's own source does not depend on the other baselines passing: write
                // it when it is missing (and writing is allowed), and still fail.
                if (! $this->update && ! $this->check && ! $this->ci && ! is_file($this->file($name, $source, 'json'))) {
                    $created = $this->createOrUpdate($input, $path, $name, $source, $options, $current, $existing, $rasters, $warnings);
                    if ($created['status'] === 'created') {
                        $message .= "\n\n".$created['message'];
                    }
                    $warnings = $created['warnings'];
                }

                return ['status' => 'failed', 'message' => $message, 'warnings' => $warnings];
            }

            return $this->createOrUpdate($input, $path, $name, $source, $options, $current, $existing, $rasters, $warnings);
        } finally {
            if ($input instanceof PDF) {
                @unlink($path);
            }
        }
    }

    /**
     * @param  array<string, mixed>  $options
     * @param  list<string>  $existing  the baselines that were compared
     * @param  array<int, array{width: int, height: int, rgb: string}>  $rasters
     * @param  list<string>  $warnings
     * @return array{status: 'passed'|'created'|'updated'|'failed', message: string, warnings: list<string>}
     */
    private function createOrUpdate(PDF|string $input, string $path, string $name, string $source, array $options, Snapshot $current, array $existing, array $rasters, array $warnings): array
    {
        $visual = (bool) ($options['visual'] ?? false) && $current->pageCount() > 0;
        $jsonFile = $this->file($name, $source, 'json');
        $needJson = ! is_file($jsonFile);
        $needPng = $visual && ! is_file($this->file($name, $source, 'p1.png'));
        $anyExisting = $existing !== [] || array_filter(self::SOURCES, fn (string $s) => is_file($this->file($name, $s, 'json'))) !== [];

        if ($this->check && ! $this->update) {
            // Compare only: nothing to compare against, or no image to compare with, is a failure.
            $missing = $existing === [] ? $jsonFile : ($needPng ? $this->file($name, $source, 'p1.png') : null);

            return $missing === null
                ? ['status' => 'passed', 'message' => '', 'warnings' => $warnings]
                : ['status' => 'failed', 'message' => "PDF snapshot missing: {$missing}. Create it with rustpdf:snapshot (without --check).", 'warnings' => $warnings];
        }

        $write = $this->update || ($needJson && (! $anyExisting || isset($options['source']))) || (! $needJson && $needPng);

        if (! $write) {
            return ['status' => 'passed', 'message' => '', 'warnings' => $warnings];
        }

        if (! $this->update && $this->ci) {
            return [
                'status' => 'failed',
                'message' => 'PDF snapshot missing: '.($needJson ? $jsonFile : $this->file($name, $source, 'p1.png'))
                    .". CI is set, so it is not created. Create it locally and commit it, or run with RUSTPDF_UPDATE_SNAPSHOTS=1.",
                'warnings' => $warnings,
            ];
        }

        if ($input instanceof PDF) {
            // Only a PDF this class renders can be rendered again.
            $againPath = $path.'.again.pdf';
            try {
                // setOptions([]) only forgets the cached bytes, so the clone renders again.
                file_put_contents($againPath, (clone $input)->setOptions([])->output());
                $difference = $current->firstDifference($this->snapshotOf($input, $againPath, $source));
            } finally {
                @unlink($againPath);
            }
            if ($difference !== null) {
                throw new SnapshotException("The PDF is not deterministic: {$difference} between two renders, so it cannot be pinned. Fix the dates, ids and random data of the template.");
            }
        }

        $written = [];
        if ($this->update || $needJson) {
            $this->put($jsonFile, $current->toJson());
            $written[] = $jsonFile;
        }
        if ($visual) {
            $this->deleteImages($name, $source);
            for ($page = 1; $page <= $current->pageCount(); $page++) {
                $file = $this->file($name, $source, "p{$page}.png");
                $this->put($file, Raster::writePng($rasters[$page] ??= $this->raster->render($path, $page)));
                $written[] = $file;
            }
        }
        $this->deleteReports($name, $source);

        $verb = $this->update ? 'updated' : 'created';

        return ['status' => $verb, 'message' => "snapshot {$verb}: ".implode(', ', $written), 'warnings' => $warnings];
    }

    /**
     * @param  array<string, mixed>  $options
     * @param  array<int, array{width: int, height: int, rgb: string}>  $rasters  pages already rendered, filled in here
     * @return list<Difference>
     */
    private function compareVisual(string $name, string $source, string $pdfPath, int $pages, array $options, array &$rasters): array
    {
        $o = array_merge(Comparator::defaults($source), array_filter($options, fn ($v) => $v !== null));
        $differences = [];

        for ($page = 1; $page <= $pages; $page++) {
            $file = $this->file($name, $source, "p{$page}.png");
            if (! is_file($file)) {
                if ($page > 1) {
                    $differences[] = new Difference('visual', $page, "page {$page} has no baseline image ({$file})");
                }

                continue;
            }

            $baseline = Raster::readPng((string) file_get_contents($file));
            $image = $rasters[$page] ??= $this->raster->render($pdfPath, $page);

            if ($baseline['width'] !== $image['width'] || $baseline['height'] !== $image['height']) {
                $differences[] = new Difference('visual', $page, "page {$page} renders as {$image['width']} x {$image['height']} px, the baseline image is {$baseline['width']} x {$baseline['height']} px");

                continue;
            }

            $diff = Raster::compare($baseline, $image);
            $tooManyPixels = $o['max_pixel_diff'] !== null && $diff['pixel_share'] > $o['max_pixel_diff'];
            $tooFar = $o['max_rmse'] !== null && $diff['rmse'] > $o['max_rmse'];
            if (! $tooManyPixels && ! $tooFar) {
                continue;
            }

            $diffFile = $this->file($name, $source, "p{$page}.diff.png");
            $this->put($diffFile, Raster::writePng(Raster::diffImage($baseline, $image)));
            $differences[] = new Difference('visual', $page, sprintf(
                'page %d looks different: %.2f%% of the pixels differ%s, RMSE %.3f%s (%s)',
                $page,
                $diff['pixel_share'] * 100,
                $o['max_pixel_diff'] !== null ? sprintf(' (limit %.2f%%)', $o['max_pixel_diff'] * 100) : '',
                $diff['rmse'],
                $o['max_rmse'] !== null ? sprintf(' (limit %.3f)', $o['max_rmse']) : '',
                $diffFile,
            ));
        }

        return $differences;
    }

    private function snapshotOf(PDF|string $input, string $path, string $source): Snapshot
    {
        $snapshot = new Snapshot($source, $this->extractor->pages($path), $this->version('rustpdf/laravel-rustpdf'));

        if ($source === 'dompdf') {
            return $snapshot->withMeta($snapshot->package, null, $this->version('dompdf/dompdf'), null);
        }

        if (! $input instanceof PDF) {
            return $snapshot;
        }

        $options = $input->getOptions();
        $layout = [];
        foreach (self::LAYOUT_OPTIONS as $key) {
            if (isset($options[$key])) {
                $layout[$key] = $options[$key];
            }
        }

        try {
            $htmlpdf = $input->getRenderer()->version();
        } catch (Throwable) {
            $htmlpdf = null;
        }

        return $snapshot->withMeta($snapshot->package, $htmlpdf, null, $layout);
    }

    private function version(string $package): ?string
    {
        try {
            return InstalledVersions::isInstalled($package) ? InstalledVersions::getPrettyVersion($package) : null;
        } catch (Throwable) {
            return null;
        }
    }

    private function write(PDF $pdf): string
    {
        $path = tempnam(sys_get_temp_dir(), 'rustpdf-snap-').'.pdf';
        file_put_contents($path, $pdf->output());

        return $path;
    }

    /**
     * @return list<Accepted>
     */
    private function accepted(string $name): array
    {
        $file = $this->directory.'/'.$name.'.accepted.json';
        if (! is_file($file)) {
            return [];
        }

        $entries = json_decode((string) file_get_contents($file), true);
        if (! is_array($entries) || ! array_is_list($entries)) {
            throw SnapshotException::unreadable("{$file} must be a JSON list of accepted differences");
        }

        foreach ($entries as $i => $entry) {
            if (! is_array($entry) || ! in_array($entry['kind'] ?? null, self::ACCEPTED_KINDS, true)
                || ! is_int($entry['page'] ?? null) || ! is_string($entry['text'] ?? null)
                || ! is_string($entry['reason'] ?? null) || trim($entry['reason']) === '') {
                throw SnapshotException::unreadable("entry {$i} of {$file} needs a kind (".implode(', ', self::ACCEPTED_KINDS).'), a page, a text and a reason');
            }
        }

        return $entries;
    }

    /**
     * @param  array<string, mixed>  $options
     */
    private function validate(string $name, array $options): void
    {
        if (! preg_match('#^[A-Za-z0-9][A-Za-z0-9._/-]*$#', $name) || str_contains($name, '..') || str_contains($name, '//')) {
            throw new InvalidArgumentException("Invalid snapshot name '{$name}': use letters, digits, '.', '_', '-' and '/'.");
        }

        if ($unknown = array_diff(array_keys($options), self::OPTIONS)) {
            throw new InvalidArgumentException('Unknown PDF snapshot option(s): '.implode(', ', $unknown).'. Known: '.implode(', ', self::OPTIONS).'.');
        }

        if (isset($options['source']) && ! in_array($options['source'], self::SOURCES, true)) {
            throw new InvalidArgumentException("The 'source' option must be rustpdf or dompdf.");
        }

        if (isset($options['checks']) && (! is_array($options['checks']) || array_diff($options['checks'], self::SOURCES))) {
            throw new InvalidArgumentException("The 'checks' option must be a list of rustpdf and/or dompdf.");
        }
    }

    private function file(string $name, string $source, string $suffix): string
    {
        return "{$this->directory}/{$name}.{$source}.{$suffix}";
    }

    private function put(string $file, string $contents): void
    {
        if (! is_dir(dirname($file))) {
            mkdir(dirname($file), 0777, true);
        }
        file_put_contents($file, $contents);
    }

    private function deleteReports(string $name, string $source): void
    {
        @unlink($this->file($name, $source, 'diff.txt'));
        array_map('unlink', glob($this->file($name, $source, 'p*.diff.png')) ?: []);
    }

    private function deleteImages(string $name, string $source): void
    {
        array_map('unlink', array_filter(glob($this->file($name, $source, 'p*.png')) ?: [], fn (string $f) => ! str_ends_with($f, '.diff.png')));
    }
}
