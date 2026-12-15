<?php
/**
 * Turns <out>/{results,fidelity,env}.json into Markdown tables (runs inside the container).
 *   php report.php --out=/out --md=/md/RESULTS.md [--title="..."] 
 */
declare(strict_types=1);

$o = getopt('', ['out:', 'md:', 'title::']);
$out = rtrim($o['out'], '/');
$res = json_decode((string) file_get_contents("$out/results.json"), true);
$fid = json_decode((string) @file_get_contents("$out/fidelity.json"), true) ?: [];
$env = json_decode((string) file_get_contents("$out/env.json"), true);
$labels = $env['labels'];
$short = ['dompdf' => 'dompdf', 'snappy' => 'snappy (wkhtmltopdf)', 'browsershot' => 'Browsershot', 'spatie' => 'spatie/laravel-pdf', 'rustpdf' => 'laravel-rustpdf'];
$pkgs = array_values(array_filter(array_keys($short), fn ($p) => isset(reset($res)[$p])));
$docs = array_keys($res);

function med(array $v): ?float
{
    $v = array_values($v);
    sort($v);
    $c = count($v);
    return $c ? ($c % 2 ? $v[intdiv($c, 2)] : ($v[$c / 2 - 1] + $v[$c / 2]) / 2) : null;
}
function p95(array $v): ?float
{
    $v = array_values($v);
    sort($v);
    return $v ? $v[(int) max(0, ceil(0.95 * count($v)) - 1)] : null;
}
function sec(?float $s): string
{
    return $s === null ? '-' : ($s >= 100 ? sprintf('%.0f', $s) : ($s >= 10 ? sprintf('%.1f', $s) : sprintf('%.2f', $s)));
}
function mb($kb): string
{
    return $kb === null ? '-' : number_format($kb / 1024, 0);
}
function failLabel(array $c): string
{
    return match ($c['status']) { 'timeout' => 'TIMEOUT', 'oom' => 'OOM', default => 'ERROR' };
}
function table(array $head, array $rows): string
{
    $s = '| ' . implode(' | ', $head) . " |\n|" . str_repeat('---|', count($head)) . "\n";
    foreach ($rows as $r) {
        $s .= '| ' . implode(' | ', $r) . " |\n";
    }
    return $s . "\n";
}
$heads = array_merge(['Document'], array_map(fn ($p) => $short[$p], $pkgs));

$md = '# ' . ($o['title'] ?? 'Laravel PDF packages benchmark') . "\n\n";
$md .= "Measured {$env['measured_at']}. Docker `--cpus {$env['cpus']} --memory {$env['memory']}`, {$env['rounds']} cold rounds, timeout {$env['timeout_seconds']} s. Method, options and caveats: see `README.md`.\n\n";

$md .= "## Versions\n\n" . table(['Component', 'Version'], array_merge(
    array_map(fn ($k, $v) => ["`$k`", (string) $v], array_keys($env['packages']), $env['packages']),
    array_map(fn ($k, $v) => [$k, (string) $v], array_keys($env['runtime']), $env['runtime'])
));

// Cold
$md .= "## Cold: one fresh `php artisan bench:one` process per render (seconds: median / p95 over the rounds; with 3 rounds p95 is the slowest)\n\nWall time of the whole process (Laravel boot + render + write), measured by the parent. This is the web request or one-off job case.\n\n";
$rows = [];
foreach ($docs as $d) {
    $r = [$d];
    foreach ($pkgs as $p) {
        $c = $res[$d][$p];
        $ok = array_values(array_filter($c['cold'], fn ($x) => $x['status'] === 'ok'));
        if ($c['status'] !== 'ok') {
            $r[] = '**' . failLabel($c['cold'][0]) . '** (' . sec($c['cold'][0]['wall']) . ' s)';
            continue;
        }
        $w = array_column($ok, 'wall');
        $r[] = sec(med($w)) . ' / ' . sec(p95($w));
    }
    $rows[] = $r;
}
$md .= table($heads, $rows);

// Warm
$md .= "## Warm: one long-lived PHP process rendering the same document N times (seconds: first render / median / p95 of the following renders)\n\nA queue worker that stays up. Laravel is already booted and the package's classes loaded; each render builds a new document through the facade. N is 10, 5 or 3 depending on cost; documents whose cold render took over 30 s get a single process.\n\n";
$rows = [];
foreach ($docs as $d) {
    $r = [$d];
    foreach ($pkgs as $p) {
        $c = $res[$d][$p];
        if ($c['status'] !== 'ok') {
            $r[] = '-';
            continue;
        }
        $w = $c['warm'] ?? null;
        if (!$w || ($w['rounds'][0]['status'] ?? '') !== 'ok') {
            $r[] = $w ? '**' . strtoupper($w['rounds'][0]['status'] ?? 'n/a') . '**' : 'n/a';
            continue;
        }
        $all = [];
        foreach ($w['rounds'] as $wr) {
            $all = array_merge($all, array_slice($wr['times'], 1));
        }
        $r[] = sec($w['first']) . ' / ' . sec($w['median']) . ' / ' . sec(p95($all)) . ' (n=' . $w['n'] . ')';
    }
    $rows[] = $r;
}
$md .= table($heads, $rows);

// Memory
$md .= "## Memory (MB): PHP peak / max RSS of the largest process (GNU time) / peak of the summed PSS of the whole process tree\n\nPHP peak = `memory_get_peak_usage(true)` inside the render process. GNU time's max RSS is the largest single process it waited for. The tree figure is sampled every 20 ms from `/proc/*/smaps_rollup` over php + node + Chromium (or wkhtmltopdf / htmlpdf) in one extra cold run, PSS so shared pages are counted once.\n\n";
$rows = [];
foreach ($docs as $d) {
    $r = [$d];
    foreach ($pkgs as $p) {
        $c = $res[$d][$p];
        if ($c['status'] !== 'ok') {
            $r[] = '-';
            continue;
        }
        $okc = array_values(array_filter($c['cold'], fn ($x) => $x['status'] === 'ok'));
        $php = med(array_filter(array_column($okc, 'php_peak_bytes')));
        $rss = med(array_filter(array_column($okc, 'rss_kb')));
        $r[] = ($php !== null ? number_format($php / 1048576, 0) : '-') . ' / ' . mb($rss) . ' / ' . mb($c['memory']['peak_tree_pss_kb'] ?? null);
    }
    $rows[] = $r;
}
$md .= table($heads, $rows);

// Pages and size
$md .= "## Pages / PDF size (KB)\n\n";
$rows = [];
foreach ($docs as $d) {
    $r = [$d];
    foreach ($pkgs as $p) {
        $c = $res[$d][$p];
        $r[] = $c['status'] === 'ok' ? ($c['pages'] ?? '?') . ' / ' . number_format($c['pdf_bytes'] / 1024, 0) : '-';
    }
    $rows[] = $r;
}
$md .= table($heads, $rows);

// Fidelity
$md .= "## Fidelity: style and page-break checks passed / total, page-1 RMSE against Browsershot's PDF (0 = identical)\n\nChecks are `benchmarks/checks/*.json`, evaluated with the existing `checks/run.php`; RMSE is the existing `compare/compare.php` (72 dpi, ImageMagick). Browsershot is Chrome, so it is the reference (RMSE 0; the few `chrome_exempt` checks count against it, see `../RESULTS.md`). Where Browsershot produced no PDF there is no RMSE. spatie/laravel-pdf drives the same Chrome with different defaults, so its RMSE shows how far two Chrome setups drift.\n\n";
$rows = [];
foreach ($docs as $d) {
    $r = [$d];
    foreach ($pkgs as $p) {
        $f = $fid[$d][$p] ?? null;
        $c = $res[$d][$p];
        if ($c['status'] !== 'ok' || !$f) {
            $r[] = '-';
            continue;
        }
        $parts = [];
        $parts[] = ($f['checks_passed'] ?? '?') . '/' . ($f['checks_total'] ?? '?');
        $parts[] = $f['rmse'] === null ? 'RMSE -' : sprintf('RMSE %.3f', $f['rmse']);
        $r[] = implode(', ', array_filter($parts));
    }
    $rows[] = $r;
}
$md .= table($heads, $rows);

// Bulk
$bulkFile = "$out/bulk.json";
if (is_file($bulkFile)) {
    $bulk = json_decode((string) file_get_contents($bulkFile), true);
    $bn = reset($bulk)['n_requested'] ?? '?';
    $md .= "## Bulk: $bn invoices to $bn separate files, in one long-lived PHP process (warm)\n\nThe `invoice` fixture rendered again and again, each package the natural way: a loop of facade calls; laravel-rustpdf also with `Pdf::batch()->jobs(4)` (one `htmlpdf batch` process, 4 workers). A loop that passes a 180 s budget stops and reports how many documents it did render (N). Total = wall time of the loop inside the process (median of the rounds). Memory: PHP peak / max RSS of the largest process / peak summed PSS of the whole process tree.\n\n";
    $bl = ['dompdf' => 'dompdf (loop)', 'snappy' => 'snappy (loop)', 'browsershot' => 'Browsershot (loop)', 'spatie' => 'spatie/laravel-pdf (loop)', 'rustpdf' => 'laravel-rustpdf (loop)', 'rustpdf-batch' => 'laravel-rustpdf `Pdf::batch()` jobs(4)'];
    $rows = [];
    foreach ($bulk as $k => $b) {
        $ok = array_values(array_filter($b['runs'], fn ($x) => $x['status'] === 'ok'));
        if (!$ok) {
            $rows[] = [$bl[$k] ?? $k, '**' . strtoupper($b['runs'][0]['status'] ?? 'n/a') . '**', '-', '-', '-', '-'];
            continue;
        }
        $t = med(array_column($ok, 'loop_seconds'));
        $done = $ok[0]['done'];
        $php = med(array_column($ok, 'php_peak_bytes'));
        $rss = med(array_filter(array_column($ok, 'rss_kb')));
        $rows[] = [$bl[$k] ?? $k, $done . ($ok[0]['stopped_by_budget'] ? ' (stopped at the 180 s budget)' : ''), sec($t), sprintf('%.1f', $done / $t),
            number_format($php / 1048576, 0) . ' / ' . mb($rss) . ' / ' . mb($b['memory']['peak_tree_pss_kb'] ?? null), count($ok) . '/' . count($b['runs'])];
    }
    $md .= table(['Approach', 'N rendered', 'Total (s)', 'docs/s', 'Memory (MB)', 'ok rounds'], $rows);
}

// Failures
$fails = [];
foreach ($docs as $d) {
    foreach ($pkgs as $p) {
        $c = $res[$d][$p];
        if ($c['status'] !== 'ok') {
            $fails[] = "- `$d` / {$short[$p]}: **" . failLabel($c['cold'][0]) . '** after ' . sec($c['cold'][0]['wall']) . ' s' . ($c['error'] ? ': ' . str_replace(["\n", '|'], [' ', '/'], mb_substr((string) $c['error'], 0, 300)) : '');
        } elseif (isset($c['warm']) && ($c['warm']['rounds'][0]['status'] ?? 'ok') !== 'ok') {
            $fails[] = "- `$d` / {$short[$p]}: warm loop {$c['warm']['rounds'][0]['status']}" . ($c['warm']['rounds'][0]['error'] ? ': ' . mb_substr((string) $c['warm']['rounds'][0]['error'], 0, 200) : '');
        }
    }
}
$md .= "## Failures\n\n" . ($fails ? implode("\n", $fails) : 'None: every package rendered every document.') . "\n\n";

$md .= "## Options used (exactly as run)\n\n";
$labels['rustpdf-batch'] = 'rustpdf/laravel-rustpdf, bulk batch';
foreach (array_merge($pkgs, is_file($bulkFile) ? ['rustpdf-batch'] : []) as $p) {
    $md .= "- **{$labels[$p]}**: `" . str_replace('`', "'", $env['options'][$p]) . "`\n";
}
$notes = '/bench-src/laravel-packages/NOTES.md';
if (is_file($notes)) {
    $md .= "\n" . trim((string) file_get_contents($notes)) . "\n";
}
file_put_contents($o['md'], $md . "\n");
echo "wrote {$o['md']}\n";
