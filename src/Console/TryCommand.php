<?php

namespace RustPdf\Console;

use Illuminate\Console\Command;
use RustPdf\Diagnostic;
use RustPdf\Exceptions\BinaryNotFoundException;
use RustPdf\Exceptions\RenderException;
use RustPdf\PDF;
use Throwable;

/**
 * `php artisan rustpdf:try {file-or-view}`: render one of your own documents and see time, pages,
 * warnings and memory, next to laravel-dompdf when that is installed.
 */
class TryCommand extends Command
{
    protected $signature = 'rustpdf:try
        {input : An HTML file path or a Blade view name}
        {--paper=a4 : Paper keyword (a4, letter...)}
        {--orientation=portrait : portrait or landscape}
        {--no-dompdf : Do not render with laravel-dompdf even when it is installed}
        {--output= : Where to write the laravel-rustpdf PDF}
        {--data= : JSON object passed to a Blade view as its data}';

    protected $description = 'Render an HTML file or Blade view with laravel-rustpdf (and dompdf, if installed) and compare';

    public function handle(): int
    {
        $input = (string) $this->argument('input');
        $paper = (string) $this->option('paper');
        $orientation = (string) $this->option('orientation');

        if (! in_array($orientation, ['portrait', 'landscape'], true)) {
            $this->components->error('--orientation must be portrait or landscape.');

            return self::INVALID;
        }

        $data = json_decode((string) ($this->option('data') ?: '{}'), true);
        if (! is_array($data)) {
            $this->components->error('--data must be a JSON object.');

            return self::INVALID;
        }

        $isFile = is_file($input);
        if ($isFile) {
            $input = realpath($input) ?: $input;
        }
        if (! $isFile && ! view()->exists($input)) {
            $this->components->error("`{$input}` is neither an existing file nor a Blade view.");

            return self::INVALID;
        }

        $target = $this->outputPath($input, $isFile);
        $dir = dirname($target);
        if (! is_dir($dir) && ! @mkdir($dir, 0775, true) && ! is_dir($dir)) {
            $this->components->error("Cannot create the directory {$dir}.");

            return self::FAILURE;
        }

        $this->components->info(($isFile ? "File {$input}" : "View {$input}".($data === [] ? ' (rendered without data)' : ''))." on {$paper}, {$orientation}");

        try {
            $rust = $this->measure(function () use ($input, $isFile, $data, $paper, $orientation, $target) {
                /** @var PDF $pdf */
                $pdf = app(PDF::class);
                $isFile ? $pdf->loadFile($input) : $pdf->loadView($input, $data);
                $pdf->setPaper($paper, $orientation)->save($target);

                return array_map(fn (Diagnostic $d) => (string) $d, array_values(array_filter(
                    $pdf->getWarnings(),
                    fn (Diagnostic $d) => ! $d->isEngineNoise(),
                )));
            }, $target);
        } catch (RenderException|BinaryNotFoundException $e) {
            $this->components->error($e->getMessage());

            return self::FAILURE;
        }

        $dompdf = null;
        $dompdfNote = null;
        if ($this->option('no-dompdf')) {
            $dompdfNote = 'skipped (--no-dompdf)';
        } elseif (! $this->dompdfInstalled()) {
            $dompdfNote = 'not installed (composer require barryvdh/laravel-dompdf to compare)';
        } else {
            $dompdfTarget = $this->dompdfPath($target);
            try {
                $dompdf = $this->measure(function () use ($input, $isFile, $data, $paper, $orientation, $dompdfTarget) {
                    $pdf = app('dompdf.wrapper');
                    if ($isFile) {
                        // dompdf refuses a plain path ("communication protocol is not supported"): hand it the
                        // HTML and the file's directory as base path, so relative assets still resolve.
                        $pdf->setBasePath(dirname($input))->loadHTML((string) file_get_contents($input));
                    } else {
                        $pdf->loadView($input, $data);
                    }
                    $pdf->setPaper($paper, $orientation);
                    file_put_contents($dompdfTarget, $pdf->output());

                    return [];
                }, $dompdfTarget);
            } catch (Throwable $e) {
                $dompdfNote = 'failed: '.$e->getMessage();
            }
        }

        $this->report($rust, $dompdf, $dompdfNote);

        return self::SUCCESS;
    }

    /**
     * Whether barryvdh/laravel-dompdf is available (a soft dependency: it is not in composer.json).
     */
    protected function dompdfInstalled(): bool
    {
        return class_exists(\Barryvdh\DomPDF\PDF::class) && app()->bound('dompdf.wrapper');
    }

    /**
     * @param  callable(): list<string>  $render
     * @return array{seconds: float, pages: ?int, bytes: int, warnings: list<string>, peak: int, path: string}
     */
    private function measure(callable $render, string $path): array
    {
        gc_collect_cycles();
        memory_reset_peak_usage();
        $start = hrtime(true);
        $warnings = $render();
        $seconds = (hrtime(true) - $start) / 1e9;
        $peak = memory_get_peak_usage(true);

        $bytes = (string) @file_get_contents($path);

        return [
            'seconds' => $seconds,
            'pages' => self::countPages($bytes),
            'bytes' => strlen($bytes),
            'warnings' => $warnings,
            'peak' => $peak,
            'path' => $path,
        ];
    }

    /**
     * htmlpdf does not report a page count, so count page objects in the file. Returns null when the page
     * tree sits in a compressed object stream and cannot be read this way.
     */
    public static function countPages(string $pdf): ?int
    {
        if (preg_match_all('/\/Type\s*\/Pages\b[^>]*?\/Count\s+(\d+)/s', $pdf, $m) && $m[1] !== []) {
            return (int) max($m[1]);
        }
        if (preg_match_all('/\/Type\s*\/Page(?![A-Za-z])/', $pdf, $m) && count($m[0]) > 0) {
            return count($m[0]);
        }

        return null;
    }

    private function outputPath(string $input, bool $isFile): string
    {
        $output = $this->option('output');
        if (is_string($output) && $output !== '') {
            return $output;
        }

        if ($isFile) {
            return $input.'.rustpdf.pdf';
        }

        return storage_path('app/rustpdf-try/'.preg_replace('/[^A-Za-z0-9_.-]+/', '-', $input).'.pdf');
    }

    private function dompdfPath(string $rustTarget): string
    {
        $base = str_ends_with($rustTarget, '.rustpdf.pdf') ? substr($rustTarget, 0, -strlen('.rustpdf.pdf')) : preg_replace('/\.pdf$/', '', $rustTarget);

        return $base.'.dompdf.pdf';
    }

    /**
     * @param  array{seconds: float, pages: ?int, bytes: int, warnings: list<string>, peak: int, path: string}  $rust
     * @param  array{seconds: float, pages: ?int, bytes: int, warnings: list<string>, peak: int, path: string}|null  $dompdf
     */
    private function report(array $rust, ?array $dompdf, ?string $dompdfNote): void
    {
        $cell = fn (array $r, string $key) => match ($key) {
            'time' => number_format($r['seconds'], 3).' s',
            'pages' => $r['pages'] === null ? 'unknown' : (string) $r['pages'],
            'size' => number_format($r['bytes'] / 1024, 1).' KiB',
            'warnings' => (string) count($r['warnings']),
            'memory' => number_format($r['peak'] / 1048576, 1).' MiB',
            'file' => $r['path'],
        };

        $rows = [];
        foreach (['time' => 'Wall time', 'pages' => 'Pages', 'size' => 'PDF size', 'warnings' => 'Warnings', 'memory' => 'Peak PHP memory', 'file' => 'Written to'] as $key => $label) {
            $row = [$label, $cell($rust, $key)];
            if ($dompdf !== null) {
                $row[] = $cell($dompdf, $key);
            }
            $rows[] = $row;
        }

        $this->table($dompdf === null ? ['', 'laravel-rustpdf'] : ['', 'laravel-rustpdf', 'laravel-dompdf'], $rows);

        $this->line('Memory is the PHP process only: htmlpdf runs as a separate process and its own memory is not included.');
        $this->line('Page counts are read from the PDF file; htmlpdf does not report them.');

        if ($dompdf !== null && $dompdf['seconds'] > 0 && $rust['seconds'] > 0) {
            $this->line(sprintf('laravel-rustpdf took %.2fx the time of dompdf.', $rust['seconds'] / $dompdf['seconds']));
        }
        if ($dompdfNote !== null) {
            $this->line('dompdf: '.$dompdfNote);
        }

        foreach ($rust['warnings'] as $warning) {
            $this->components->warn($warning);
        }
        $this->line('One run, one machine: check the PDF by eye before you decide.');
    }
}
