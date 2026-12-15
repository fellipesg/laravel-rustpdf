<?php

namespace App\Console\Commands;

use App\Bench\Renderers;
use Illuminate\Console\Command;

/**
 * One render in a fresh process (the "cold" case): boot Laravel, render one document with one package, write the PDF.
 * The caller (bench:run) measures wall time and max RSS around this whole process.
 */
class BenchOne extends Command
{
    protected $signature = 'bench:one {package} {document : path to the .html file} {--out= : PDF output path} {--meta= : JSON metrics output path}';
    protected $description = 'Render one document with one PDF package (one fresh process = one cold render)';

    public function handle(): int
    {
        $pkg = $this->argument('package');
        $path = $this->argument('document');
        $meta = ['package' => $pkg, 'ok' => false];
        $t0 = hrtime(true);
        try {
            $pdf = Renderers::render($pkg, $path);
            $meta['render_seconds'] = (hrtime(true) - $t0) / 1e9;
            if ($this->option('out')) {
                file_put_contents($this->option('out'), $pdf);
            }
            $meta['pdf_bytes'] = strlen($pdf);
            $meta['ok'] = str_starts_with($pdf, '%PDF');
            if (! $meta['ok']) {
                $meta['error'] = 'output is not a PDF';
            }
        } catch (\Throwable $e) {
            $meta['render_seconds'] = (hrtime(true) - $t0) / 1e9;
            $meta['error'] = get_class($e) . ': ' . mb_substr($e->getMessage(), 0, 600);
        }
        $meta['php_peak_bytes'] = memory_get_peak_usage(true);
        $meta['php_peak_used_bytes'] = memory_get_peak_usage(false);
        if ($this->option('meta')) {
            file_put_contents($this->option('meta'), json_encode($meta));
        }
        return $meta['ok'] ? self::SUCCESS : self::FAILURE;
    }
}
