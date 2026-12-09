<?php
/**
 * dompdf runner: plain dompdf/dompdf, configured the way barryvdh/laravel-dompdf does it.
 *
 *   php -d memory_limit=-1 dompdf.php <input.html> <output.pdf> <metrics.json>
 *
 * Writes in-process metrics (php peak memory, wall time around load+render+output) to <metrics.json>
 * only when it finishes; a crash or OOM kill leaves no metrics file, and the suite records that as a failure.
 */
declare(strict_types=1);

require '/opt/bench/vendor/autoload.php';

use Dompdf\Dompdf;
use Dompdf\Options;

[, $input, $output, $metricsFile] = $argv + [null, null, null, null];
if (!$input || !$output || !$metricsFile) {
    fwrite(STDERR, "usage: dompdf.php <input.html> <output.pdf> <metrics.json>\n");
    exit(2);
}

$dir = realpath(dirname($input));
$fontDir = sys_get_temp_dir() . '/dompdf-fonts';
@mkdir($fontDir, 0777, true);

$options = new Options();
$options->setChroot($dir);
$options->setIsRemoteEnabled(false);
$options->setFontDir($fontDir);
$options->setFontCache($fontDir);
$options->setTempDir(sys_get_temp_dir());
$options->setIsHtml5ParserEnabled(true);

$t0 = hrtime(true);
$dompdf = new Dompdf($options);
$dompdf->setBasePath($dir);
$dompdf->setPaper('A4', 'portrait');
$dompdf->loadHtml(file_get_contents($input));
$dompdf->render();
file_put_contents($output, $dompdf->output());
$seconds = (hrtime(true) - $t0) / 1e9;

file_put_contents($metricsFile, json_encode([
    'php_peak_bytes' => memory_get_peak_usage(true),
    'inprocess_seconds' => round($seconds, 4),
]));
