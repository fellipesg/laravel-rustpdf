<?php
/**
 * Fidelity column (runs inside the container, after bench:run).
 *
 *   php fidelity.php --out=/out [--bench=/bench-src]
 *
 * Reuses ../checks/run.php and ../compare/compare.php unmodified. They are hard-wired to
 *          results/pdf/<fixture>.<engine>.pdf, so the five packages' PDFs are copied into a scratch tree under the
 *          existing engine names: browsershot -> chrome (the reference), dompdf -> dompdf, snappy -> wkhtmltopdf,
 *          rustpdf -> htmlpdf, spatie -> fulgur (an unused slot).
 *
 * Writes <out>/fidelity.json: { doc: { package: { checks_passed, checks_total, rmse, diff_pixels_pct, pages, chrome_pages } } }
 */
declare(strict_types=1);

$o = getopt('', ['out:', 'bench::']);
$out = rtrim($o['out'], '/');
$bench = rtrim($o['bench'] ?? '/bench-src', '/');
$map = ['browsershot' => 'chrome', 'dompdf' => 'dompdf', 'snappy' => 'wkhtmltopdf', 'rustpdf' => 'htmlpdf', 'spatie' => 'fulgur'];

$results = json_decode((string) file_get_contents("$out/results.json"), true);
$docs = array_keys($results);
$fid = [];
foreach ($docs as $d) {
    foreach ($map as $pkg => $_) {
        $fid[$d][$pkg] = ['checks_passed' => null, 'checks_total' => null, 'rmse' => null, 'diff_pixels_pct' => null];
    }
}

function pdfPages(string $pdf): ?int
{
    return is_file($pdf) && preg_match('/^Pages:\s+(\d+)/m', (string) shell_exec('pdfinfo ' . escapeshellarg($pdf) . ' 2>/dev/null'), $m) ? (int) $m[1] : null;
}

{
    $root = sys_get_temp_dir() . '/fidelity-root';
    exec('rm -rf ' . escapeshellarg($root));
    mkdir("$root/results/pdf", 0777, true);
    exec(sprintf('cp -r %s %s && cp -r %s %s', escapeshellarg("$bench/checks"), escapeshellarg("$root/checks"), escapeshellarg("$bench/compare"), escapeshellarg("$root/compare")));
    foreach ($docs as $d) {
        foreach ($map as $pkg => $eng) {
            $src = "$out/pdf/$d.$pkg.pdf";
            if (is_file($src)) {
                copy($src, "$root/results/pdf/$d.$eng.pdf");
            }
            // compare.php names a failed engine's status from this file
            file_put_contents("$root/results/$d.$eng.run1.json", json_encode(['status' => $results[$d][$pkg]['status'] ?? 'not run']));
        }
    }
    passthru('php ' . escapeshellarg("$root/checks/run.php") . ' > ' . escapeshellarg("$out/checks.log") . ' 2>&1');
    passthru('php ' . escapeshellarg("$root/compare/compare.php") . ' > ' . escapeshellarg("$out/compare.log") . ' 2>&1');
    $checks = json_decode((string) @file_get_contents("$root/results/checks.json"), true) ?: [];
    $compare = json_decode((string) @file_get_contents("$root/results/compare.json"), true) ?: [];
    foreach ($docs as $d) {
        foreach ($map as $pkg => $eng) {
            $c = $checks[$d][$eng] ?? null;
            $fid[$d][$pkg]['checks_passed'] = $c['passed'] ?? null;
            $fid[$d][$pkg]['checks_total'] = $c['total'] ?? null;
            $fid[$d][$pkg]['failed_checks'] = $c ? array_values(array_map(fn ($i) => $i['label'] . ' (' . $i['detail'] . ')', array_filter($c['items'] ?? [], fn ($i) => !$i['pass']))) : [];
            $fid[$d][$pkg]['rmse'] = $compare[$d][$eng]['rmse'] ?? null;
            $fid[$d][$pkg]['diff_pixels_pct'] = $compare[$d][$eng]['diff_pixels_pct'] ?? null;
        }
    }
    @mkdir("$out/montage", 0777, true);
    foreach (glob("$root/results/montage/*.png") ?: [] as $m) {
        copy($m, "$out/montage/" . basename($m));
    }
}

foreach ($docs as $d) {
    $chromePages = pdfPages("$out/pdf/$d.browsershot.pdf");
    foreach ($map as $pkg => $_) {
        $fid[$d][$pkg]['pages'] = pdfPages("$out/pdf/$d.$pkg.pdf");
        $fid[$d][$pkg]['chrome_pages'] = $chromePages;
    }
}
file_put_contents("$out/fidelity.json", json_encode($fid, JSON_PRETTY_PRINT | JSON_UNESCAPED_UNICODE));
echo "fidelity.json written\n";
