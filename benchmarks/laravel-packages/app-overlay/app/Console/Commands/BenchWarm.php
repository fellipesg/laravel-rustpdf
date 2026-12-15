<?php

namespace App\Console\Commands;

use App\Bench\Renderers;
use Illuminate\Console\Command;

/**
 * The "warm" case: one long-lived PHP process (a queue worker) renders the same document N times.
 */
class BenchWarm extends Command
{
    protected $signature = 'bench:warm {package} {document} {--n=10} {--meta= : JSON output path}';
    protected $description = 'Render the same document N times in this one process';

    public function handle(): int
    {
        $pkg = $this->argument('package');
        $path = $this->argument('document');
        $meta = ['package' => $pkg, 'times' => [], 'ok' => true];
        $metaFile = $this->option('meta');
        $flush = function () use (&$meta, $metaFile) {
            $meta['php_peak_bytes'] = memory_get_peak_usage(true);
            if ($metaFile) {
                file_put_contents($metaFile, json_encode($meta));
            }
        };
        for ($i = 0; $i < (int) $this->option('n'); $i++) {
            $t0 = hrtime(true);
            try {
                $pdf = Renderers::render($pkg, $path);
                $meta['times'][] = (hrtime(true) - $t0) / 1e9;
                if (! str_starts_with($pdf, '%PDF')) {
                    throw new \RuntimeException('output is not a PDF');
                }
                unset($pdf);
            } catch (\Throwable $e) {
                $meta['ok'] = false;
                $meta['error'] = get_class($e) . ': ' . mb_substr($e->getMessage(), 0, 600);
                break;
            }
            $flush();   // so a timeout kill still leaves the renders done so far
        }
        $flush();
        return $meta['ok'] ? self::SUCCESS : self::FAILURE;
    }
}
