<?php
/**
 * results/*.json  ->  RESULTS.md   (runs inside the container; plain PHP, no dependencies)
 *
 * Environment details come from HOST_* env vars set by run.sh (and are cached in results/env.json).
 * Hand-written visual findings live in visual-findings.md and are included verbatim.
 */
declare(strict_types=1);

$root = __DIR__;
$fixtures = [
    'invoice' => 'Invoice (1 page, tables + floats + logo)',
    'report-50-fixed' => 'Report, dompdf idiom (`position: fixed` header/footer, `counter(page)`)',
    'report-50-gcpm' => 'Report, CSS Paged Media (`@page` margin boxes)',
    'table-20k' => 'Table, 20,000 rows (repeating `thead`)',
    'dashboard' => 'Dashboard (flexbox, grid, CSS bars, inline SVG)',
    'fonts-images' => 'Custom font + PNG/JPEG',
];
$engines = ['dompdf' => 'dompdf', 'chrome' => 'Chrome (headless)', 'fulgur' => 'fulgur-cli 0.41 (raw engine)', 'htmlpdf' => 'htmlpdf (our CLI on fulgur 0.41)'];

// ---- environment ---------------------------------------------------------------------------------
$envFile = "$root/results/env.json";
$env = is_file($envFile) ? json_decode((string) file_get_contents($envFile), true) : [];
if (getenv('HOST_CPU') !== false) {
    $fullRunDate = $env['date'] ?? null;   // a filtered run must not overwrite the date of the full run
    $env = [
        'host_cpu' => getenv('HOST_CPU'),
        'host_os' => getenv('HOST_OS'),
        'docker' => getenv('HOST_DOCKER'),
        'docker_cpus' => getenv('HOST_DOCKER_CPUS'),
        'docker_mem' => getenv('HOST_DOCKER_MEM'),
        'image' => getenv('BENCH_IMAGE') ?: 'rustpdf-bench',
        'memory_cap' => getenv('BENCH_MEMORY') ?: '4g',
        'timeout' => getenv('BENCH_TIMEOUT') ?: '900',
        'date' => (getenv('BENCH_FILTERED') === '1' && $fullRunDate) ? $fullRunDate : gmdate('Y-m-d H:i') . ' UTC',
    ];
    file_put_contents($envFile, json_encode($env, JSON_PRETTY_PRINT) . "\n");
}

// ---- load results ----------------------------------------------------------------------------------
$runs = [];
foreach (glob("$root/results/*.run*.json") ?: [] as $f) {
    $r = json_decode((string) file_get_contents($f), true);
    $runs[$r['fixture']][$r['engine']][] = $r;
}
$compare = is_file("$root/results/compare.json") ? json_decode((string) file_get_contents("$root/results/compare.json"), true) : [];

function median(array $xs): ?float
{
    $xs = array_values(array_filter($xs, fn ($x) => $x !== null));
    if (!$xs) { return null; }
    sort($xs);
    $n = count($xs);
    return $n % 2 ? (float) $xs[intdiv($n, 2)] : ($xs[$n / 2 - 1] + $xs[$n / 2]) / 2;
}
function fmt(?float $v, int $d = 2): string { return $v === null ? '-' : number_format($v, $d, '.', ','); }

$agg = [];   // [fixture][engine] => summary row
foreach ($runs as $fx => $byEng) {
    foreach ($byEng as $eng => $list) {
        $ok = array_values(array_filter($list, fn ($r) => $r['status'] === 'ok'));
        $statuses = array_count_values(array_column($list, 'status'));
        if (count($ok) === count($list)) {
            $status = 'ok';
        } else {
            $bad = array_diff_key($statuses, ['ok' => 1]);
            $status = 'FAILED: ' . implode(', ', array_map(fn ($k, $v) => "$k" . (count($list) > 1 ? " ($v/" . count($list) . ')' : ''), array_keys($bad), $bad));
        }
        // Failed runs still report the wall time / RSS reached before dying; show them in their own cells.
        $failed = array_values(array_filter($list, fn ($r) => $r['status'] !== 'ok'));
        $agg[$fx][$eng] = [
            'status' => $status,
            'n' => count($list),
            'wall' => median(array_column($ok, 'wall_seconds')),
            'rss_mb' => ($m = median(array_column($ok, 'rss_kb'))) === null ? null : $m / 1024,
            'php_mb' => ($m = median(array_column($ok, 'php_peak_bytes'))) === null ? null : $m / 1048576,
            'size_kb' => ($m = median(array_column($ok, 'pdf_bytes'))) === null ? null : $m / 1024,
            'pages' => $ok ? $ok[0]['pages'] : null,
            'fail_wall' => median(array_column($failed, 'wall_seconds')),
            'fail_rss_mb' => ($m = median(array_column($failed, 'rss_kb'))) === null ? null : $m / 1024,
            'note' => $failed[0]['note'] ?? null,
            'stderr' => $list[0]['stderr_tail'] ?? '',
            'stderr_lines' => $list[0]['stderr_lines'] ?? 0,
            'version' => $list[0]['engine_version'],
        ];
    }
}

// ---- write markdown ---------------------------------------------------------------------------------
$md = "# Benchmark results\n\n";
$md .= "> Two Rust columns: **fulgur-cli** is the raw `fulgur` 0.41 CLI (plus a shell runner that registers assets), **htmlpdf** is our own binary "
    . "(`rust/`, fulgur 0.41 as a library) with no asset scanning in the runner. The difference between them is the cost of our layer. "
    . "dompdf and Chrome are the real competitors.\n\n";

$md .= "## Environment\n\n";
$versions = [];
foreach ($agg as $byEng) { foreach ($byEng as $e => $a) { $versions[$e] = $a['version']; } }
$md .= "| | |\n|---|---|\n";
$md .= '| Date | ' . ($env['date'] ?? '-') . " |\n";
$md .= '| Host | ' . ($env['host_cpu'] ?? '-') . ', ' . ($env['host_os'] ?? '-') . " |\n";
$md .= '| Docker | ' . ($env['docker'] ?? '-') . ' (VM: ' . ($env['docker_cpus'] ?? '?') . ' CPUs, ' . ($env['docker_mem'] ?? '?') . " RAM), image `" . ($env['image'] ?? '-') . "`, base `debian:trixie`, arm64 |\n";
$md .= '| Container memory cap | **`--memory ' . ($env['memory_cap'] ?? '4g') . "`** (OOM kills are recorded as failures) |\n";
$md .= '| Per-run timeout | ' . ($env['timeout'] ?? '900') . " s |\n";
$md .= '| dompdf | ' . ($versions['dompdf'] ?? '-') . ", `memory_limit=-1`, `chroot` = fixtures dir, `isRemoteEnabled=false`, A4 |\n";
$md .= '| Chrome | ' . ($versions['chrome'] ?? '-') . ", `--headless --no-sandbox --disable-gpu --no-pdf-header-footer --print-to-pdf` |\n";
$md .= '| fulgur-cli | ' . ($versions['fulgur'] ?? '-') . " (prebuilt CLI, `fulgur render`; the runner scans the HTML and passes `-i` / `-f`) |\n";
$md .= '| htmlpdf | ' . ($versions['htmlpdf'] ?? '-') . " (static musl binary from `scripts/rust.sh build`, `render --options {base_path: <fixtures dir>, system_fonts: true}`, paper from each fixture's `@page`) |\n";
$measured = [];
foreach ($runs as $byEng) { foreach ($byEng as $e => $list) { foreach ($list as $r) { if (isset($r['measured_at'])) { $measured[$e] = max($measured[$e] ?? '', $r['measured_at']); } } } }
$when = [];
foreach ($engines as $e => $label) { if (isset($versions[$e])) { $when[] = "$label: " . ($measured[$e] ?? 'earlier full run (' . ($env['date'] ?? '?') . ')'); } }
$md .= '| Measured | ' . implode('; ', $when) . " |\n";
$md .= "| Method | 3 runs per (fixture, engine), median reported; `table-20k` 1 run. Wall time and max RSS from GNU `time` around the whole process (all engines measured the same way). |\n\n";
$md .= "Notes: Chrome's RSS is approximate (multi-process; GNU time reports the largest single process it waited for, not the sum). "
    . "`PHP peak` is `memory_get_peak_usage(true)` inside the dompdf process. Wall time includes process start-up (PHP/Chromium/fulgur/htmlpdf).\n\n";

$md .= "## Results\n\n";
$md .= "| Fixture | Engine | Status | Wall (s) | Max RSS (MB) | PHP peak (MB) | PDF (KB) | Pages | Diff vs Chrome (RMSE) |\n|---|---|---|---:|---:|---:|---:|---:|---:|\n";
foreach ($fixtures as $fx => $title) {
    foreach ($engines as $eng => $label) {
        $a = $agg[$fx][$eng] ?? null;
        if (!$a) { continue; }
        $wall = $a['wall'] !== null ? fmt($a['wall']) : ($a['fail_wall'] !== null ? '(died at ' . fmt($a['fail_wall'], 1) . ')' : '-');
        $rss = $a['rss_mb'] !== null ? fmt($a['rss_mb'], 0) : ($a['fail_rss_mb'] !== null ? '(peak ' . fmt($a['fail_rss_mb'], 0) . ')' : '-');
        $rm = $compare[$fx][$eng]['rmse'] ?? null;
        $diff = $eng === 'chrome' ? ($a['wall'] !== null ? 'reference' : '-') : ($rm === null ? '-' : fmt((float) $rm, 3));
        $md .= sprintf("| %s | %s | %s | %s | %s | %s | %s | %s | %s |\n", $fx, $label, $a['status'], $wall, $rss, $eng === 'dompdf' ? fmt($a['php_mb'], 0) : '-', fmt($a['size_kb'], 0), $a['pages'] ?? '-', $diff);
    }
}
foreach ($agg as $fx => $byEng) {
    foreach ($byEng as $eng => $a) {
        if ($a['status'] !== 'ok') {
            $md .= sprintf("\n- `%s` / %s: %s%s", $fx, $engines[$eng], $a['status'], $a['note'] ? " ({$a['note']})" : '');
        }
    }
}
$md .= "\n\nThe diff score is the normalized RMSE of page 1 (72 dpi) against Chrome (0 = identical, higher = further). It measures layout distance, not quality: Chrome itself is wrong for `report-50-fixed` (see below), so that row's score is not meaningful.\n\n";

// ---- summary (computed) -----------------------------------------------------------------------------
$md .= "## Summary (computed from the runs above)\n\n";
foreach ($fixtures as $fx => $title) {
    $d = $agg[$fx]['dompdf'] ?? null; $c = $agg[$fx]['chrome'] ?? null; $f = $agg[$fx]['fulgur'] ?? null;
    if (!$f || !$f['wall']) { continue; }
    $line = "- **$fx**: fulgur-cli " . fmt($f['wall']) . ' s, ' . fmt($f['rss_mb'], 0) . ' MB RSS, ' . ($f['pages'] ?? '?') . ' pages';
    $h2 = $agg[$fx]['htmlpdf'] ?? null;
    if ($h2 && $h2['wall'] !== null) {
        $line .= '; htmlpdf ' . fmt($h2['wall']) . ' s, ' . fmt($h2['rss_mb'], 0) . ' MB RSS, ' . ($h2['pages'] ?? '?') . ' pages';
    }
    if ($d) {
        $line .= $d['wall'] !== null
            ? '; dompdf ' . fmt($d['wall']) . ' s (' . fmt($d['wall'] / $f['wall'], 1) . 'x), ' . fmt($d['rss_mb'], 0) . ' MB RSS, ' . ($d['pages'] ?? '?') . ' pages'
            : '; dompdf ' . $d['status'] . ($d['fail_wall'] !== null ? ' after ' . fmt($d['fail_wall'], 1) . ' s' : '') . ($d['fail_rss_mb'] !== null ? ' at ~' . fmt($d['fail_rss_mb'], 0) . ' MB RSS' : '');
    }
    if ($c && $c['wall'] !== null) {
        $line .= '; Chrome ' . fmt($c['wall']) . ' s (' . fmt($c['wall'] / $f['wall'], 1) . 'x), ' . fmt($c['rss_mb'], 0) . ' MB RSS (approx.)';
    } elseif ($c) {
        $line .= '; Chrome ' . $c['status'];
    }
    $md .= $line . ".\n";
}
$md .= "\n";

// ---- overhead of our layer ------------------------------------------------------------------------
$md .= "## Overhead of our layer (htmlpdf vs fulgur-cli)\n\n";
$md .= "Same engine, same fixtures. fulgur-cli is the raw CLI driven by a shell/grep runner; htmlpdf adds options parsing, an HTML parse to find assets "
    . "(skipped when the document has no `<img>`, `url(` or `<link`), chroot checks, stdout capture and an atomic file write.\n\n";
$md .= "| Fixture | fulgur-cli wall (s) | htmlpdf wall (s) | Delta | fulgur-cli RSS (MB) | htmlpdf RSS (MB) | Pages (cli / htmlpdf) | PDF KB (cli / htmlpdf) |\n|---|---:|---:|---:|---:|---:|---:|---:|\n";
foreach ($fixtures as $fx => $title) {
    $f = $agg[$fx]['fulgur'] ?? null; $h = $agg[$fx]['htmlpdf'] ?? null;
    if (!$f || !$h || $f['wall'] === null || $h['wall'] === null) { continue; }
    $delta = $h['wall'] - $f['wall'];
    $md .= sprintf("| %s | %s | %s | %s%s s (%s%s%%) | %s | %s | %s / %s | %s / %s |\n", $fx, fmt($f['wall']), fmt($h['wall']),
        $delta >= 0 ? '+' : '-', fmt(abs($delta)), $delta >= 0 ? '+' : '-', fmt(abs($delta) / max($f['wall'], 0.001) * 100, 0),
        fmt($f['rss_mb'], 0), fmt($h['rss_mb'], 0), $f['pages'] ?? '-', $h['pages'] ?? '-', fmt($f['size_kb'], 0), fmt($h['size_kb'], 0));
}
$md .= "\nWall times of a few tens of milliseconds are dominated by process start-up and noise (3 runs, median); the large fixtures show the real overhead. "
    . "fonts-images is larger in htmlpdf because it draws the JPEG that fulgur-cli drops (see the visual findings). htmlpdf is faster on report-50-gcpm; not investigated (likely reason: fulgur-cli resolves system fonts through fontconfig, htmlpdf registers the font files itself). The extra ~10-30 ms on tiny documents is the font directory scan plus the asset parse.\n\n";

// ---- montages ---------------------------------------------------------------------------------------
$md .= "## Visual comparison (page 1, 72 dpi: Chrome | dompdf | fulgur-cli | htmlpdf)\n\n";
foreach ($fixtures as $fx => $title) {
    if (!is_file("$root/results/montage/$fx.png")) { continue; }
    $md .= "### $fx\n\n$title\n\n![$fx](results/montage/$fx.png)\n\n";
    $f = $agg[$fx]['fulgur'] ?? null;
    $noise = $f ? array_values(array_filter(explode("\n", $f['stderr']), fn ($l) => $l !== '' && !str_starts_with($l, 'PDF written'))) : [];
    if ($noise) {
        $md .= "fulgur stderr: `{$noise[0]}` (" . count($noise) . " line(s) in the last 8 kept); exit code 0 and PDF written.\n\n";
    }
    $h = $agg[$fx]['htmlpdf'] ?? null;
    if ($h && $h['stderr_lines'] > 0) {
        $codes = [];
        foreach (explode("\n", $h['stderr']) as $l) { $j = json_decode($l, true); if (is_array($j)) { $codes[$j['code'] ?? '?'] = ($codes[$j['code'] ?? '?'] ?? 0) + 1; } }
        $md .= "htmlpdf stderr: {$h['stderr_lines']} JSON diagnostic line(s) (" . implode(', ', array_map(fn ($k, $v) => "`$k` x$v", array_keys($codes), $codes)) . "); the PDF is the only thing on stdout.\n\n";
    }
}
if (is_file("$root/visual-findings.md")) {
    $md .= trim((string) file_get_contents("$root/visual-findings.md")) . "\n\n";
}
$md .= "## Reproduce\n\n```bash\nbash benchmarks/run.sh            # everything\nbash benchmarks/run.sh --fixture invoice --engine htmlpdf,fulgur --runs 1   # filtered: other engines' results are kept\n```\n\nSee `benchmarks/NOTES.md` for methodology, fulgur behaviour notes and known limitations.\n";

file_put_contents("$root/RESULTS.md", $md);
echo "RESULTS.md written (" . strlen($md) . " bytes)\n";
