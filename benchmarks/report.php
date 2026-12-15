<?php
/**
 * results/*.json  ->  RESULTS.md   (runs inside the container; plain PHP, no dependencies)
 *
 * Environment details come from HOST_* env vars set by run.sh (and are cached in results/env.json).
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
    'tailwind' => 'Tailwind v4 report card (linked compiled CSS: flex, grid, ring, oklch, `@layer`)',
    'breaks' => 'Page-break behaviour (forced breaks, `break-inside`/`break-after: avoid`, repeating `thead`, `orphans`/`widows`)',
];
$engines = ['dompdf' => 'dompdf', 'chrome' => 'Chrome (headless)', 'wkhtmltopdf' => 'wkhtmltopdf', 'fulgur' => 'fulgur-cli 0.41', 'htmlpdf' => 'htmlpdf'];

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
$checks = is_file("$root/results/checks.json") ? json_decode((string) file_get_contents("$root/results/checks.json"), true) : [];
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
$versions = [];
foreach ($agg as $byEng) { foreach ($byEng as $e => $a) { $versions[$e] = $a['version']; } }
$nr = [];
foreach ($runs as $fx => $byEng) { if ($fx !== 'table-20k') { foreach ($byEng as $list) { $nr[] = count($list); } } }
$nrTxt = $nr ? (min($nr) === max($nr) ? (string) max($nr) : min($nr) . '-' . max($nr)) : '?';

/** "failed: out of memory (4g cap) after 318 s" for a run that produced no PDF, "ok" otherwise. */
function statusText(array $a, array $env): string
{
    if ($a['status'] === 'ok') { return 'ok'; }
    $what = str_replace(
        ['oom', 'timeout', 'error'],
        ['out of memory (' . ($env['memory_cap'] ?? '4g') . ' cap)', 'timeout (' . ($env['timeout'] ?? '900') . ' s limit)', 'no PDF produced'],
        preg_replace('/^FAILED: /', '', $a['status'])
    );
    return 'failed: ' . $what . ($a['fail_wall'] !== null ? ' after ' . number_format($a['fail_wall'], $a['fail_wall'] < 100 ? 1 : 0) . ' s' : '');
}

$md = "# Benchmark results\n\n";
$md .= "- **Measured:** " . ($env['date'] ?? '-') . "\n- **htmlpdf:** " . ($versions['htmlpdf'] ?? '-') . "\n\n";
$md .= "Five HTML-to-PDF engines render the same fixtures in the same container: dompdf (PHP), headless Chrome, wkhtmltopdf, "
    . "fulgur-cli (the upstream fulgur 0.41 command-line tool) and htmlpdf (the binary behind laravel-rustpdf, `rust/`, which uses fulgur 0.41 as a library). "
    . "For every (fixture, engine) the tables report wall time, peak memory, page count and output size, the result of automated checks on the PDF, "
    . "and the pixel difference of page 1 against Chrome. A companion benchmark that drives the Laravel packages through their own APIs is in `laravel-packages/RESULTS.md`.\n\n";

$md .= "## Scope and caveats\n\n";
$md .= "- Single machine: " . ($env['host_cpu'] ?? '?') . " (arm64) running Docker with a " . ($env['docker_cpus'] ?? '?') . "-CPU / " . ($env['docker_mem'] ?? '?') . " VM; every engine runs inside one Debian container limited with `--memory " . ($env['memory_cap'] ?? '4g') . "`. Absolute times will differ on other hardware, operating systems and documents; compare engines with each other, not with numbers measured elsewhere.\n";
$md .= "- Each fixture is one document. Results on other documents (different CSS, fonts, images, sizes) can differ in either direction.\n";
$md .= "- Chrome is used as the fidelity reference. The checks (`benchmarks/checks/<fixture>.json`) were written for this benchmark; they inspect the PDF text and layout (text present, page count, page breaks, elements on one line, repeated headers, fonts, images, colours) and are not an exhaustive conformance suite. The diff against Chrome is a layout distance on page 1, not a quality score.\n";
$md .= "- Timings include process start-up. Each engine is invoked once per document as a fresh process; a long-lived renderer (a warm PHP worker, a persistent browser) is not measured here.\n";
$md .= "- A run that fails (out of memory, timeout, no PDF) is reported as failed with the time and memory reached; it is not retried.\n\n";

$md .= "## Environment\n\n";
$md .= "| | |\n|---|---|\n";
$md .= '| Host | ' . ($env['host_cpu'] ?? '-') . ', ' . ($env['host_os'] ?? '-') . " |\n";
$md .= '| Docker | ' . ($env['docker'] ?? '-') . ' (VM: ' . ($env['docker_cpus'] ?? '?') . ' CPUs, ' . ($env['docker_mem'] ?? '?') . " RAM), image `" . ($env['image'] ?? '-') . "`, base `debian:trixie`, arm64 |\n";
$md .= '| Container limits | `--memory ' . ($env['memory_cap'] ?? '4g') . '`, per-run timeout ' . ($env['timeout'] ?? '900') . " s |\n";
$md .= '| dompdf | ' . ($versions['dompdf'] ?? '-') . ", `memory_limit=-1`, `chroot` = fixtures dir, `isRemoteEnabled=false`, A4 |\n";
$md .= '| Chrome | ' . ($versions['chrome'] ?? '-') . ", `--headless --no-sandbox --disable-gpu --no-pdf-header-footer --print-to-pdf` |\n";
$md .= '| wkhtmltopdf | ' . ($versions['wkhtmltopdf'] ?? '-') . " (official patched-Qt 0.12.6.1-3 build from github.com/wkhtmltopdf/packaging; `--quiet --enable-local-file-access -s A4`, everything else default: smart shrinking on, 10 mm margins, no `--print-media-type`) |\n";
$md .= '| fulgur-cli | ' . ($versions['fulgur'] ?? '-') . " (prebuilt upstream CLI, `fulgur render`; the runner scans the HTML and passes `-i` / `-f`) |\n";
$md .= '| htmlpdf | ' . ($versions['htmlpdf'] ?? '-') . " (static musl binary from `scripts/rust.sh build`, `render --options {base_path: <fixtures dir>}`: no fonts configured, the embedded DejaVu set is used; paper from each fixture's `@page`) |\n\n";

$md .= "## Method\n\n";
$md .= "- $nrTxt run(s) per (fixture, engine), median reported; `table-20k` is 1 run per engine. Runs are sequential, never concurrent.\n";
$md .= "- Wall time and max RSS come from GNU `time` around the whole process, the same way for every engine. Chrome's RSS is approximate: it is multi-process and GNU `time` reports the largest single process it waited for, not the sum.\n";
$md .= "- The notes under the summary table list a fixture only where an engine finished faster than htmlpdf by more than 20% and more than 0.05 s; smaller differences are within run-to-run noise.\n";
$md .= "- `PHP peak` is `memory_get_peak_usage(true)` inside the dompdf process.\n";
$md .= "- Checks: each PDF is converted to text/layout and evaluated against `benchmarks/checks/<fixture>.json`. Checks marked `chrome_exempt` cover cases Chrome cannot render or renders differently (see below); an engine without a PDF fails all its checks.\n";
$md .= "- Diff vs Chrome: normalized RMSE of page 1 rasterised at 72 dpi (0 = identical).\n\n";

// ---- summary ------------------------------------------------------------------------------------------
$md .= "## Summary\n\n";
$md .= "Median wall time in seconds and checks passed per fixture. `failed` = the run did not produce a PDF (reason and time in the tables below).\n\n";
$md .= "| Fixture | " . implode(' | ', array_map(fn ($l) => "$l wall (s)", $engines)) . " | " . implode(' | ', array_map(fn ($l) => "$l checks", array_filter($engines, fn ($k) => $k !== 'chrome', ARRAY_FILTER_USE_KEY))) . " |\n";
$md .= "|---|" . str_repeat('---:|', count($engines) + count($engines) - 1) . "\n";
foreach ($fixtures as $fx => $title) {
    $walls = [];
    foreach ($engines as $eng => $label) { $walls[$eng] = $agg[$fx][$eng]['wall'] ?? null; }
    $best = array_filter($walls, fn ($w) => $w !== null) ? min(array_filter($walls, fn ($w) => $w !== null)) : null;
    $cells = [];
    foreach ($engines as $eng => $label) {
        $w = $walls[$eng];
        $cells[] = $w === null ? (isset($agg[$fx][$eng]) ? 'failed' : '-') : fmt($w);
    }
    foreach ($engines as $eng => $label) {
        if ($eng === 'chrome') { continue; }
        $ch = $checks[$fx][$eng] ?? null;
        $cells[] = $ch ? "{$ch['passed']}/{$ch['total']}" : '-';
    }
    $md .= "| $fx | " . implode(' | ', $cells) . " |\n";
}
$md .= "\n";

$notes = [];
foreach ($fixtures as $fx => $title) {
    $h = $agg[$fx]['htmlpdf'] ?? null;
    if (!$h) { continue; }
    if ($h['wall'] === null) { $notes[] = "`$fx`: htmlpdf " . statusText($h, $env) . '.'; continue; }
    $faster = [];
    foreach ($engines as $eng => $label) {
        if ($eng === 'htmlpdf') { continue; }
        $w = $agg[$fx][$eng]['wall'] ?? null;
        // Only a clear loss is worth a note: more than 20% slower and more than 0.05 s (smaller gaps are run-to-run noise).
        if ($w !== null && $h['wall'] - $w > 0.05 && $h['wall'] > $w * 1.2) { $faster[] = preg_replace('/ \d+(\.\d+)*$/', '', $label) . ' ' . fmt($w) . ' s'; }
    }
    if ($faster) { $notes[] = "`$fx`: " . implode(', ', $faster) . ', htmlpdf ' . fmt($h['wall']) . ' s.'; }
    $ch = $checks[$fx]['htmlpdf'] ?? null;
    if ($ch && $ch['passed'] < $ch['total']) { $notes[] = "`$fx`: htmlpdf passed {$ch['passed']}/{$ch['total']} checks (see the failed checks list below)."; }
}
foreach ($fixtures as $fx => $title) {
    foreach ($engines as $eng => $label) {
        if ($eng !== 'htmlpdf' && isset($agg[$fx][$eng]) && $agg[$fx][$eng]['status'] !== 'ok') { $notes[] = "`$fx`: $label " . statusText($agg[$fx][$eng], $env) . '.'; }
    }
}
$md .= "Notes on the table:\n\n" . implode("\n", array_map(fn ($n) => "- $n", $notes)) . "\n\n";

$md .= "## Checks and diff per fixture\n\n";
$md .= "Checks: `benchmarks/checks/<fixture>.json`; diff = page-1 RMSE against Chrome (0 is identical); time and RSS are medians of the runs; status is the suite status.\n\n";
$md .= "| Fixture | Engine | Checks passed | Diff vs Chrome | Wall (s) | Max RSS (MB) | Status |\n|---|---|---:|---:|---:|---:|---|\n";
foreach ($fixtures as $fx => $title) {
    foreach ($engines as $eng => $label) {
        $a = $agg[$fx][$eng] ?? null;
        if (!$a) { continue; }
        $ch = $checks[$fx][$eng] ?? null;
        $cs = $ch ? "{$ch['passed']}/{$ch['total']}" : '-';
        $rm = $compare[$fx][$eng]['rmse'] ?? null;
        $diff = $eng === 'chrome' ? ($a['wall'] !== null ? 'reference' : '-') : ($rm === null ? '-' : fmt((float) $rm, 3));
        $md .= sprintf("| %s | %s | %s | %s | %s | %s | %s |\n", $fx, $label, $cs, $diff, fmt($a['wall']), $a['rss_mb'] !== null ? fmt($a['rss_mb'], 0) : '-', statusText($a, $env));
    }
}
$exempt = [];
foreach ($checks as $fx => $byEng) { foreach ($byEng['chrome']['items'] ?? [] as $i) { if ($i['chrome_exempt']) { $exempt[$fx] = ($exempt[$fx] ?? 0) + 1; } } }
$md .= "\nChrome is the reference: every check it is evaluated on passes. "
    . ($exempt ? 'Checks marked `chrome_exempt` (' . implode(', ', array_map(fn ($k, $v) => "$k: $v", array_keys($exempt), $exempt)) . ') cover cases Chrome cannot render or renders wrongly (`table-20k` has no Chrome PDF; the dompdf `position: fixed` idiom in `report-50-fixed`), so Chrome is shown as failing them; they still count for the other engines. ' : '')
    . "An engine without a PDF fails all its checks.\n\n";
$md .= "### Failed checks, per engine\n\n";
foreach ($engines as $eng => $label) {
    if ($eng === 'chrome') { continue; }
    $lines = [];
    foreach ($checks as $fx => $byEng) {
        foreach ($byEng[$eng]['items'] ?? [] as $i) {
            if (!$i['pass']) { $lines[] = "- `$fx` / {$i['label']} (`{$i['criterion']}`): {$i['detail']}"; }
        }
    }
    $md .= "**$label** (" . count($lines) . " failed)\n\n" . ($lines ? implode("\n", $lines) : '- none') . "\n\n";
}

$md .= "## Results\n\n";
$md .= "| Fixture | Engine | Status | Wall (s) | Max RSS (MB) | PHP peak (MB) | PDF (KB) | Pages | Diff vs Chrome (RMSE) |\n|---|---|---|---:|---:|---:|---:|---:|---:|\n";
foreach ($fixtures as $fx => $title) {
    foreach ($engines as $eng => $label) {
        $a = $agg[$fx][$eng] ?? null;
        if (!$a) { continue; }
        $wall = $a['wall'] !== null ? fmt($a['wall']) : '-';
        $rss = $a['rss_mb'] !== null ? fmt($a['rss_mb'], 0) : ($a['fail_rss_mb'] !== null ? '(peak ' . fmt($a['fail_rss_mb'], 0) . ')' : '-');
        $rm = $compare[$fx][$eng]['rmse'] ?? null;
        $diff = $eng === 'chrome' ? ($a['wall'] !== null ? 'reference' : '-') : ($rm === null ? '-' : fmt((float) $rm, 3));
        $md .= sprintf("| %s | %s | %s | %s | %s | %s | %s | %s | %s |\n", $fx, $label, statusText($a, $env), $wall, $rss, $eng === 'dompdf' ? fmt($a['php_mb'], 0) : '-', fmt($a['size_kb'], 0), $a['pages'] ?? '-', $diff);
    }
}
$md .= "\nThe diff score is the normalized RMSE of page 1 (72 dpi) against Chrome (0 = identical, higher = further). It measures layout distance, not quality: Chrome does not render the `report-50-fixed` idiom as intended (see the `chrome_exempt` note), so that row's score is not meaningful.\n\n";

// ---- htmlpdf vs fulgur-cli ------------------------------------------------------------------------
$md .= "## htmlpdf vs fulgur-cli\n\n";
$md .= "Both use fulgur 0.41. fulgur-cli is the upstream CLI driven by a shell runner that scans the HTML for assets and passes them with `-i` / `-f`; "
    . "htmlpdf is a separate binary that uses fulgur as a library, parses options as JSON, scans the HTML for assets itself (skipped when the document has no `<img>`, `url(` or `<link`) and writes the PDF atomically.\n\n";
$md .= "| Fixture | fulgur-cli wall (s) | htmlpdf wall (s) | Delta | fulgur-cli RSS (MB) | htmlpdf RSS (MB) | Pages (cli / htmlpdf) | PDF KB (cli / htmlpdf) |\n|---|---:|---:|---:|---:|---:|---:|---:|\n";
foreach ($fixtures as $fx => $title) {
    $f = $agg[$fx]['fulgur'] ?? null; $h = $agg[$fx]['htmlpdf'] ?? null;
    if (!$f || !$h || $f['wall'] === null || $h['wall'] === null) { continue; }
    $delta = $h['wall'] - $f['wall'];
    $md .= sprintf("| %s | %s | %s | %s%s s (%s%s%%) | %s | %s | %s / %s | %s / %s |\n", $fx, fmt($f['wall']), fmt($h['wall']),
        $delta >= 0 ? '+' : '-', fmt(abs($delta)), $delta >= 0 ? '+' : '-', fmt(abs($delta) / max($f['wall'], 0.001) * 100, 0),
        fmt($f['rss_mb'], 0), fmt($h['rss_mb'], 0), $f['pages'] ?? '-', $h['pages'] ?? '-', fmt($f['size_kb'], 0), fmt($h['size_kb'], 0));
}
$md .= "\nWall times of a few tens of milliseconds are dominated by process start-up and noise (median of the runs).\n\n";

// ---- montages ---------------------------------------------------------------------------------------
$md .= "## Visual comparison (page 1, 72 dpi: Chrome | dompdf | wkhtmltopdf | htmlpdf; fulgur-cli is in the tables but not drawn)\n\n";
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
$md .= "## Reproduce\n\n";
$md .= "Prerequisites: Docker, and the htmlpdf binary for the container architecture at `bin/htmlpdf-linux-<arch>` (`scripts/rust.sh build`, or the release binary). Everything else is built into the benchmark image. "
    . "Do not run other heavy containers or builds during a run: timings are wall-clock.\n\n";
$md .= "```bash\nbash benchmarks/run.sh                      # all fixtures, all engines, 3 runs (1 for table-20k), --memory 4g, 900 s timeout\nbash benchmarks/run.sh --fixture invoice,breaks --engine htmlpdf,fulgur --runs 1   # filtered: other results are kept\n```\n\n";
$md .= "Options: `--fixture`, `--engine`, `--runs`, `--runs-big`, `--timeout`, `--memory`, `--skip-build`. `report.php` regenerates this page from `results/*.json`.\n\n";
$md .= "## Known limitations\n\n";
$md .= "- Eight fixtures, one machine, one architecture (arm64 in a Docker VM), 3 runs per cell: small differences (a few milliseconds) are noise.\n";
$md .= "- Process start-up dominates the one-page fixtures; those rows say little about throughput. See the Laravel packages benchmark for warm and bulk figures.\n";
$md .= "- Chrome's memory figure is the largest single process, not the process tree.\n";
$md .= "- The checks are specific to these fixtures. An engine can pass every check and still differ visually from Chrome (see the diff column and the montages).\n";
$md .= "- `table-20k` is one run per engine; Chrome produced no PDF for it in this configuration and so has no page count or diff.\n";
$md .= "- Fonts: htmlpdf uses its embedded DejaVu set unless fonts are configured, which affects output size (see `tailwind`) and text metrics.\n\n";

file_put_contents("$root/RESULTS.md", $md);
echo "RESULTS.md written (" . strlen($md) . " bytes)\n";
