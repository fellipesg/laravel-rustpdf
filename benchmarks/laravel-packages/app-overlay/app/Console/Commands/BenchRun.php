<?php

namespace App\Console\Commands;

use App\Bench\Renderers;
use Illuminate\Console\Command;

/**
 * Orchestrates the whole benchmark. For every (document, package):
 *   cold   - `rounds` fresh `php artisan bench:one` processes, wall time and max RSS from GNU time
 *   memory - one more cold run observed by a /proc sampler (peak of the sum of RSS/PSS over the whole process tree)
 *   warm   - one long-lived `bench:warm` process rendering N times (per round)
 * plus page count and size of the PDF. Failures (timeout, OOM, error) are results, not exceptions.
 */
class BenchRun extends Command
{
    protected $signature = 'bench:run
        {--docs= : comma list of name=/path/doc.html}
        {--out=/out : output directory}
        {--packages= : comma list, default all}
        {--rounds=3}
        {--timeout=900}
        {--skip-warm}
        {--skip-memory}
        {--bulk= : document for the bulk scenario (N renders to N files in one process)}
        {--bulk-n=100}';
    protected $description = 'Run the Laravel PDF package benchmark';

    private string $out;
    private int $timeout;

    public function handle(): int
    {
        $this->out = rtrim($this->option('out'), '/');
        $this->timeout = (int) $this->option('timeout');
        @mkdir("{$this->out}/pdf", 0777, true);
        @mkdir("{$this->out}/tmp", 0777, true);
        $rounds = (int) $this->option('rounds');
        $pkgs = $this->option('packages') ? explode(',', $this->option('packages')) : array_keys(Renderers::LABELS);
        $docs = [];
        foreach (explode(',', (string) $this->option('docs')) as $d) {
            [$name, $path] = explode('=', $d, 2);
            $docs[$name] = $path;
        }

        file_put_contents("{$this->out}/env.json", json_encode(Renderers::environment() + [
            'rounds' => $rounds, 'timeout_seconds' => $this->timeout, 'measured_at' => gmdate('Y-m-d H:i') . ' UTC',
            'cpus' => getenv('BENCH_CPUS') ?: null, 'memory' => getenv('BENCH_MEMORY') ?: null,
        ], JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES));

        $res = [];
        foreach ($docs as $doc => $_) {
            foreach ($pkgs as $p) {
                $res[$doc][$p] = ['cold' => [], 'status' => null];
            }
        }
        $save = function () use (&$res) {
            file_put_contents("{$this->out}/results.json", json_encode($res, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES));
        };

        // Cold: rounds interleaved across packages so drift hits everyone alike.
        for ($r = 1; $r <= $rounds; $r++) {
            foreach ($docs as $doc => $path) {
                foreach ($pkgs as $p) {
                    $cell = &$res[$doc][$p];
                    if ($r > 1 && $cell['status'] !== 'ok') {
                        continue;   // a failure is recorded once, not retried three times (900 s timeouts)
                    }
                    $pdf = "{$this->out}/pdf/$doc.$p.pdf";
                    $run = $this->coldRun($p, $path, $r === 1 ? $pdf : "{$this->out}/tmp/discard.pdf");
                    $cell['cold'][] = $run;
                    if ($r === 1) {
                        $cell['status'] = $run['status'];
                        $cell['error'] = $run['error'] ?? null;
                        if ($run['status'] === 'ok') {
                            $cell['pdf_bytes'] = filesize($pdf);
                            $cell['pages'] = $this->pages($pdf);
                        } else {
                            @unlink($pdf);
                        }
                    }
                    $this->line(sprintf('cold r%d %-14s %-11s %-8s wall=%ss rss=%sMB', $r, $doc, $p, $run['status'], $run['wall'], $run['rss_kb'] ? round($run['rss_kb'] / 1024) : '-'));
                    $save();
                    unset($cell);
                }
            }
        }

        // Memory (sampled process tree) and warm, per pair that rendered.
        foreach ($docs as $doc => $path) {
            foreach ($pkgs as $p) {
                $cell = &$res[$doc][$p];
                if ($cell['status'] !== 'ok') {
                    unset($cell);
                    continue;
                }
                $coldMedian = $this->median(array_column(array_filter($cell['cold'], fn ($c) => $c['status'] === 'ok'), 'wall'));
                if (! $this->option('skip-memory')) {
                    $cell['memory'] = $this->sampledRun($p, $path);
                    $this->line(sprintf('mem    %-14s %-11s tree-rss=%sMB tree-pss=%sMB', $doc, $p, round(($cell['memory']['peak_tree_rss_kb'] ?? 0) / 1024), round(($cell['memory']['peak_tree_pss_kb'] ?? 0) / 1024)));
                }
                if (! $this->option('skip-warm')) {
                    $n = $coldMedian < 1.0 ? 10 : ($coldMedian < 5.0 ? 5 : 3);
                    $warmRounds = $coldMedian <= 30 ? $rounds : 1;
                    $cell['warm'] = ['n' => $n, 'rounds' => []];
                    for ($i = 0; $i < $warmRounds; $i++) {
                        $w = $this->warmRun($p, $path, $n);
                        $cell['warm']['rounds'][] = $w;
                        if ($w['status'] !== 'ok') {
                            break;
                        }
                    }
                    $firsts = array_column(array_map(fn ($w) => ['f' => $w['times'][0] ?? null], $cell['warm']['rounds']), 'f');
                    $rest = [];
                    foreach ($cell['warm']['rounds'] as $w) {
                        $rest = array_merge($rest, array_slice($w['times'], 1));
                    }
                    $cell['warm']['first'] = $firsts ? $this->median(array_filter($firsts)) : null;
                    $cell['warm']['median'] = $rest ? $this->median($rest) : null;
                    $this->line(sprintf('warm   %-14s %-11s first=%ss median=%ss (n=%d x %d)', $doc, $p, round($cell['warm']['first'] ?? 0, 3), round($cell['warm']['median'] ?? 0, 3), $n, count($cell['warm']['rounds'])));
                }
                $save();
                unset($cell);
            }
        }
        $save();
        if ($this->option('bulk')) {
            $this->bulk($pkgs, (string) $this->option('bulk'), (int) $this->option('bulk-n'), $rounds);
        }
        return self::SUCCESS;
    }

    private function artisan(string $sub): string
    {
        return 'php ' . escapeshellarg(base_path('artisan')) . ' ' . $sub;
    }

    private function oomKills(): int
    {
        $f = '/sys/fs/cgroup/memory.events';
        return is_readable($f) && preg_match('/oom_kill (\d+)/', (string) file_get_contents($f), $m) ? (int) $m[1] : 0;
    }

    /** @return array<string, mixed> */
    private function coldRun(string $pkg, string $doc, string $pdf): array
    {
        $tf = "{$this->out}/tmp/time.txt";
        $meta = "{$this->out}/tmp/meta.json";
        $err = "{$this->out}/tmp/stderr.txt";
        array_map('unlink', array_filter([$tf, $meta, $err, $pdf], 'is_file'));
        $cmd = sprintf(
            '/usr/bin/time -o %s -f "%%e %%M" timeout -k 10 %d %s >/dev/null 2>%s',
            escapeshellarg($tf), $this->timeout,
            $this->artisan(sprintf('bench:one %s %s --out=%s --meta=%s', escapeshellarg($pkg), escapeshellarg($doc), escapeshellarg($pdf), escapeshellarg($meta))),
            escapeshellarg($err)
        );
        $oom0 = $this->oomKills();
        $t0 = hrtime(true);
        system($cmd, $rc);
        $wall = (hrtime(true) - $t0) / 1e9;
        $m = is_file($meta) ? json_decode((string) file_get_contents($meta), true) : null;
        $time = is_file($tf) ? trim((string) file_get_contents($tf)) : '';
        $rss = preg_match('/(\d+)\s*$/', $time, $mm) ? (int) $mm[1] : null;
        $stderr = is_file($err) ? trim((string) file_get_contents($err)) : '';
        $status = match (true) {
            $rc === 124 => 'timeout',
            $this->oomKills() > $oom0 || $rc === 137 => 'oom',
            $rc === 0 && ($m['ok'] ?? false) && is_file($pdf) => 'ok',
            default => 'error',
        };
        $e = $m['error'] ?? null;
        if ($status === 'error' && ! $e) {
            $e = $m === null ? 'process died without metrics: ' . mb_substr($stderr, -300) : null;
        }
        return [
            'status' => $status, 'exit_code' => $rc, 'wall' => round($wall, 4), 'rss_kb' => $rss,
            'render_seconds' => $m['render_seconds'] ?? null, 'php_peak_bytes' => $m['php_peak_bytes'] ?? null,
            'error' => $status === 'ok' ? null : ($e ?: ($status === 'timeout' ? 'exceeded ' . $this->timeout . ' s' : null)),
        ];
    }

    /** One cold run observed by a sampler: peak of the summed RSS / PSS of every process under it. */
    private function sampledRun(string $pkg, string $doc): array
    {
        $pdf = "{$this->out}/tmp/sampled.pdf";
        @unlink($pdf);
        $r = $this->sampledCmd(sprintf('bench:one %s %s --out=%s', escapeshellarg($pkg), escapeshellarg($doc), escapeshellarg($pdf)));
        @unlink($pdf);
        return $r;
    }

    private function sampledCmd(string $artisanSub): array
    {
        $cmd = sprintf('exec timeout -k 10 %d %s', $this->timeout, $this->artisan($artisanSub));
        $proc = proc_open(['sh', '-c', $cmd], [0 => ['file', '/dev/null', 'r'], 1 => ['file', '/dev/null', 'w'], 2 => ['file', '/dev/null', 'w']], $pipes);
        $status = proc_get_status($proc);
        $root = $status['pid'];
        $peakRss = $peakPss = $procs = 0;
        while (true) {
            $st = proc_get_status($proc);
            if (! $st['running']) {
                break;
            }
            [$rss, $pss, $n] = $this->treeMemory($root);
            $peakRss = max($peakRss, $rss);
            $peakPss = max($peakPss, $pss);
            $procs = max($procs, $n);
            usleep(20000);
        }
        proc_close($proc);
        return ['peak_tree_rss_kb' => $peakRss, 'peak_tree_pss_kb' => $peakPss, 'max_processes' => $procs];
    }

    /** @return array{0:int,1:int,2:int} sum of RSS kB, sum of PSS kB, process count under $root */
    private function treeMemory(int $root): array
    {
        $children = [];
        foreach (glob('/proc/[0-9]*', GLOB_ONLYDIR) ?: [] as $d) {
            $stat = @file_get_contents("$d/stat");
            if ($stat === false || ! preg_match('/^(\d+) \(.*\) \S (\d+)/s', $stat, $m)) {
                continue;
            }
            $children[(int) $m[2]][] = (int) $m[1];
        }
        $stack = [$root];
        $rss = $pss = $n = 0;
        while ($stack) {
            $pid = array_pop($stack);
            foreach ($children[$pid] ?? [] as $c) {
                $stack[] = $c;
            }
            $sm = @file_get_contents("/proc/$pid/smaps_rollup");
            if ($sm === false) {
                continue;
            }
            $n++;
            $rss += preg_match('/^Rss:\s+(\d+)/m', $sm, $a) ? (int) $a[1] : 0;
            $pss += preg_match('/^Pss:\s+(\d+)/m', $sm, $a) ? (int) $a[1] : 0;
        }
        return [$rss, $pss, $n];
    }

    /** @return array<string, mixed> */
    private function warmRun(string $pkg, string $doc, int $n): array
    {
        $meta = "{$this->out}/tmp/warm.json";
        @unlink($meta);
        $cmd = sprintf(
            'timeout -k 10 %d %s >/dev/null 2>&1',
            $this->timeout, $this->artisan(sprintf('bench:warm %s %s --n=%d --meta=%s', escapeshellarg($pkg), escapeshellarg($doc), $n, escapeshellarg($meta)))
        );
        $oom0 = $this->oomKills();
        system($cmd, $rc);
        $m = is_file($meta) ? json_decode((string) file_get_contents($meta), true) : ['times' => []];
        $status = match (true) {
            $rc === 124 => 'timeout',
            $this->oomKills() > $oom0 || $rc === 137 => 'oom',
            $rc === 0 && count($m['times']) === $n => 'ok',
            default => 'error',
        };
        return ['status' => $status, 'times' => $m['times'] ?? [], 'php_peak_bytes' => $m['php_peak_bytes'] ?? null, 'error' => $m['error'] ?? null];
    }

    /** Bulk scenario: N renders to N files in one PHP process, per package (loop) and laravel-rustpdf batch. */
    private function bulk(array $pkgs, string $doc, int $n, int $rounds): void
    {
        $configs = [];
        foreach ($pkgs as $p) {
            $configs[$p] = ['pkg' => $p, 'mode' => 'loop'];
            if ($p === 'rustpdf') {
                $configs['rustpdf-batch'] = ['pkg' => 'rustpdf', 'mode' => 'batch'];
            }
        }
        $res = [];
        foreach ($configs as $name => $c) {
            $res[$name] = ['n_requested' => $n, 'runs' => []];
            for ($r = 1; $r <= $rounds; $r++) {
                $meta = "{$this->out}/tmp/bulk.json";
                $tf = "{$this->out}/tmp/bulk.time";
                @unlink($meta);
                @unlink($tf);
                $sub = sprintf('bench:bulk %s %s --n=%d --mode=%s --meta=%s', escapeshellarg($c['pkg']), escapeshellarg($doc), $n, $c['mode'], escapeshellarg($meta));
                $oom0 = $this->oomKills();
                $t0 = hrtime(true);
                system(sprintf('/usr/bin/time -o %s -f "%%e %%M" timeout -k 10 %d %s >/dev/null 2>&1', escapeshellarg($tf), $this->timeout, $this->artisan($sub)), $rc);
                $wall = (hrtime(true) - $t0) / 1e9;
                $m = is_file($meta) ? json_decode((string) file_get_contents($meta), true) : null;
                $rss = is_file($tf) && preg_match('/(\d+)\s*$/', trim((string) file_get_contents($tf)), $mm) ? (int) $mm[1] : null;
                $status = match (true) {
                    $rc === 124 => 'timeout',
                    $this->oomKills() > $oom0 || $rc === 137 => 'oom',
                    $rc === 0 && ($m['ok'] ?? false) && ($m['first_pdf_ok'] ?? false) => 'ok',
                    default => 'error',
                };
                $run = ['status' => $status, 'process_wall' => round($wall, 3), 'loop_seconds' => $m['seconds'] ?? null, 'done' => $m['done'] ?? 0,
                    'files' => $m['files'] ?? 0, 'php_peak_bytes' => $m['php_peak_bytes'] ?? null, 'rss_kb' => $rss, 'error' => $m['error'] ?? null,
                    'stopped_by_budget' => $m['stopped_by_budget'] ?? false];
                $res[$name]['runs'][] = $run;
                $this->line(sprintf('bulk r%d %-14s %-8s done=%s loop=%ss', $r, $name, $status, $run['done'], round($run['loop_seconds'] ?? 0, 2)));
                if ($status !== 'ok') {
                    break;
                }
            }
            if (($res[$name]['runs'][0]['status'] ?? '') === 'ok') {
                $res[$name]['memory'] = $this->sampledCmd(sprintf('bench:bulk %s %s --n=%d --mode=%s', escapeshellarg($c['pkg']), escapeshellarg($doc), $n, $c['mode']));
            }
            file_put_contents("{$this->out}/bulk.json", json_encode($res, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES));
        }
    }

    private function pages(string $pdf): ?int
    {
        return preg_match('/^Pages:\s+(\d+)/m', (string) shell_exec('pdfinfo ' . escapeshellarg($pdf) . ' 2>/dev/null'), $m) ? (int) $m[1] : null;
    }

    /** @param array<int, float|int> $v */
    private function median(array $v): ?float
    {
        $v = array_values($v);
        sort($v);
        $c = count($v);
        if (! $c) {
            return null;
        }
        return $c % 2 ? $v[intdiv($c, 2)] : ($v[$c / 2 - 1] + $v[$c / 2]) / 2;
    }
}
