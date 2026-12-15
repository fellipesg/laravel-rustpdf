<?php
/**
 * Suite driver (runs inside the container). One JSON per (fixture, engine, run) in results/.
 *
 *   php runners/suite.php [--fixture=a,b] [--engine=dompdf,chrome,wkhtmltopdf,fulgur,htmlpdf] [--runs=3] [--runs-big=1] [--timeout=900]
 *
 * Runner contract: a runner takes <input.html> <output.pdf>, exits 0 and writes the PDF on success.
 * This driver wraps every runner identically in `timeout` and GNU time, so wall time and max RSS are
 * measured the same way for every engine.
 */
declare(strict_types=1);

$root = dirname(__DIR__);
$opts = getopt('', ['fixture::', 'engine::', 'runs::', 'runs-big::', 'timeout::']);
$allFixtures = ['invoice', 'report-50-fixed', 'report-50-gcpm', 'table-20k', 'dashboard', 'fonts-images', 'tailwind', 'breaks'];
$allEngines = ['dompdf', 'chrome', 'wkhtmltopdf', 'fulgur', 'htmlpdf'];
$fixtures = !empty($opts['fixture']) ? explode(',', $opts['fixture']) : $allFixtures;
$engines = !empty($opts['engine']) ? explode(',', $opts['engine']) : $allEngines;
$runs = (int) ($opts['runs'] ?? 3);
$runsBig = (int) ($opts['runs-big'] ?? 1);   // table-20k: 1 run by default
$timeout = (int) ($opts['timeout'] ?? 900);

$versions = [
    'dompdf' => 'dompdf ' . trim((string) shell_exec("composer --working-dir=/opt/bench show dompdf/dompdf 2>/dev/null | awk '/^versions/{print \$4}'")) . ' (PHP ' . PHP_VERSION . ')',
    'chrome' => trim((string) shell_exec('chromium --version 2>/dev/null')),
    'wkhtmltopdf' => trim((string) shell_exec('wkhtmltopdf --version 2>/dev/null')),
    'fulgur' => trim((string) shell_exec('fulgur --version 2>/dev/null')),
    'htmlpdf' => trim(str_replace("\n", ' / ', trim((string) shell_exec('/opt/htmlpdf/htmlpdf-linux-$(uname -m) --version 2>/dev/null')))),
];
$labels = [
    'dompdf' => 'dompdf',
    'chrome' => 'Chrome (headless)',
    'wkhtmltopdf' => 'wkhtmltopdf',
    'fulgur' => 'fulgur-cli 0.41 (raw engine)',
    'htmlpdf' => 'htmlpdf (fulgur 0.41 as a library)',
];

@mkdir("$root/results/pdf", 0777, true);
$tmp = sys_get_temp_dir() . '/bench-run';
@mkdir($tmp, 0777, true);

foreach ($fixtures as $fx) {
    $html = "$root/fixtures/$fx.html";
    if (!is_file($html)) {
        fwrite(STDERR, "missing fixture $html\n");
        continue;
    }
    foreach ($engines as $eng) {
        $n = $fx === 'table-20k' ? $runsBig : $runs;
        // A filtered run replaces this pair's results: drop stale run files (e.g. run2/run3 of an earlier 3-run measurement).
        foreach (glob("$root/results/$fx.$eng.run*.json") ?: [] as $old) {
            @unlink($old);
        }
        for ($i = 1; $i <= $n; $i++) {
            $pdf = "$tmp/$fx.$eng.pdf";
            $timeFile = "$tmp/time.txt";
            $errFile = "$tmp/stderr.txt";
            $metrics = "$tmp/metrics.json";
            foreach ([$pdf, $timeFile, $errFile, $metrics] as $f) {
                @unlink($f);
            }

            $cmd = match ($eng) {
                'dompdf' => sprintf('php -d memory_limit=-1 %s %s %s %s', escapeshellarg("$root/runners/dompdf.php"), escapeshellarg($html), escapeshellarg($pdf), escapeshellarg($metrics)),
                'chrome' => sprintf('bash %s %s %s', escapeshellarg("$root/runners/chrome.sh"), escapeshellarg($html), escapeshellarg($pdf)),
                'wkhtmltopdf' => sprintf('bash %s %s %s', escapeshellarg("$root/runners/wkhtmltopdf.sh"), escapeshellarg($html), escapeshellarg($pdf)),
                'fulgur' => sprintf('bash %s %s %s', escapeshellarg("$root/runners/fulgur.sh"), escapeshellarg($html), escapeshellarg($pdf)),
                'htmlpdf' => sprintf('bash %s %s %s', escapeshellarg("$root/runners/htmlpdf.sh"), escapeshellarg($html), escapeshellarg($pdf)),
            };
            // GNU time wraps timeout, so wall/RSS survive a timeout kill.
            $full = sprintf(
                '/usr/bin/time -o %s -f "wall=%%e rss=%%M" timeout -k 10 %d %s >/dev/null 2>%s',
                escapeshellarg($timeFile), $timeout, $cmd, escapeshellarg($errFile)
            );
            echo sprintf('[%s] %-16s run %d/%d ... ', $eng, $fx, $i, $n);
            $rc = 0;
            system($full, $rc);

            $timeTxt = is_file($timeFile) ? (string) file_get_contents($timeFile) : '';
            preg_match('/wall=([\d.]+) rss=(\d+)/', $timeTxt, $m);
            $wall = isset($m[1]) ? (float) $m[1] : null;
            $rss = isset($m[2]) ? (int) $m[2] : null;
            $stderr = is_file($errFile) ? (string) file_get_contents($errFile) : '';
            $hasPdf = is_file($pdf) && filesize($pdf) > 0;

            if ($rc === 124) {
                $status = 'timeout';
            } elseif ($rc === 137 || $rc === 9 || str_contains($timeTxt, 'signal 9')) {
                $status = 'oom';   // SIGKILL we did not send: the container memory cap
            } elseif ($rc === 0 && $hasPdf) {
                $status = 'ok';
            } else {
                $status = 'error';
            }
            $note = ($status === 'error' && $rc === 0 && !$hasPdf) ? 'runner exited 0 but wrote no PDF' : null;
            // A partial file from a killed run is not a result.
            if ($status !== 'ok' && $hasPdf) {
                $hasPdf = false;
                @unlink($pdf);
            }

            $php = is_file($metrics) ? json_decode((string) file_get_contents($metrics), true) : null;
            $pages = null;
            if ($hasPdf) {
                $info = (string) shell_exec('pdfinfo ' . escapeshellarg($pdf) . ' 2>/dev/null');
                if (preg_match('/^Pages:\s+(\d+)/m', $info, $pm)) {
                    $pages = (int) $pm[1];
                }
            }
            // Chromium in a container prints dbus/UPower noise on every run; drop it, keep everything else.
            $errLines = array_values(array_filter(explode("\n", trim($stderr)), fn ($l) => $l !== '' && !str_contains($l, 'dbus/') && !str_contains($l, 'UPower')));
            $result = [
                'fixture' => $fx,
                'engine' => $eng,
                'engine_label' => $labels[$eng],
                'engine_version' => $versions[$eng],
                'measured_at' => gmdate('Y-m-d H:i') . ' UTC',
                'run' => $i,
                'status' => $status,
                'exit_code' => $rc,
                'wall_seconds' => $wall,
                'inprocess_seconds' => $php['inprocess_seconds'] ?? null,
                'rss_kb' => $rss,
                'php_peak_bytes' => $php['php_peak_bytes'] ?? null,
                'pdf_bytes' => $hasPdf ? filesize($pdf) : null,
                'pages' => $pages,
                'note' => $note,
                'stderr_lines' => count($errLines),
                'stderr_tail' => implode("\n", array_slice($errLines, -8)),
                'timeout_seconds' => $timeout,
                'time_output' => trim($timeTxt),
            ];
            file_put_contents("$root/results/$fx.$eng.run$i.json", json_encode($result, JSON_PRETTY_PRINT | JSON_UNESCAPED_UNICODE | JSON_UNESCAPED_SLASHES) . "\n");
            // Keep run 1's PDF for the visual comparison (PDFs are gitignored).
            if ($i === 1) {
                if ($hasPdf) {
                    copy($pdf, "$root/results/pdf/$fx.$eng.pdf");
                } else {
                    @unlink("$root/results/pdf/$fx.$eng.pdf");
                }
            }
            echo sprintf("%s wall=%ss rss=%sMB pages=%s\n", $status, $wall ?? '-', $rss !== null ? round($rss / 1024) : '-', $pages ?? '-');
        }
    }
}
