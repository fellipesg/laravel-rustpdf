<?php

namespace App\Console\Commands;

use App\Bench\Renderers;
use Illuminate\Console\Command;

/**
 * Bulk scenario: N renders of one document to N separate files, in this one PHP process.
 * mode=loop renders one by one through the package's facade; mode=batch (laravel-rustpdf only) uses Pdf::batch().
 */
class BenchBulk extends Command
{
    protected $signature = 'bench:bulk {package} {document} {--n=100} {--mode=loop} {--jobs=4} {--budget=180} {--dir=/tmp/bulk} {--meta=}';
    protected $description = 'Render the same document N times to separate files in one process';

    public function handle(): int
    {
        $pkg = $this->argument('package');
        $path = $this->argument('document');
        $n = (int) $this->option('n');
        $dir = rtrim($this->option('dir'), '/');
        @mkdir($dir, 0777, true);
        array_map('unlink', glob("$dir/*.pdf") ?: []);
        $meta = ['package' => $pkg, 'mode' => $this->option('mode'), 'requested' => $n, 'done' => 0, 'ok' => true];
        $t0 = hrtime(true);
        try {
            if ($this->option('mode') === 'batch') {
                $outs = [];
                for ($i = 1; $i <= $n; $i++) {
                    $outs[] = "$dir/doc_$i.pdf";
                }
                $meta['done'] = Renderers::renderBatch($path, $outs, (int) $this->option('jobs'));
            } else {
                $budget = (float) $this->option('budget');
                for ($i = 1; $i <= $n; $i++) {
                    file_put_contents("$dir/doc_$i.pdf", Renderers::render($pkg, $path));
                    $meta['done'] = $i;
                    if ((hrtime(true) - $t0) / 1e9 > $budget) {
                        $meta['stopped_by_budget'] = true;
                        break;
                    }
                }
            }
        } catch (\Throwable $e) {
            $meta['ok'] = false;
            $meta['error'] = get_class($e) . ': ' . mb_substr($e->getMessage(), 0, 500);
        }
        $meta['seconds'] = (hrtime(true) - $t0) / 1e9;
        $meta['php_peak_bytes'] = memory_get_peak_usage(true);
        $files = glob("$dir/*.pdf") ?: [];
        $meta['files'] = count($files);
        $meta['first_pdf_ok'] = $files && str_starts_with((string) file_get_contents($files[0], false, null, 0, 5), '%PDF');
        array_map('unlink', $files);
        if ($this->option('meta')) {
            file_put_contents($this->option('meta'), json_encode($meta));
        }
        return $meta['ok'] ? self::SUCCESS : self::FAILURE;
    }
}
