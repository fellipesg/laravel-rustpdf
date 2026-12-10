<?php
/**
 * Visual comparison (runs inside the container).
 *
 * For each fixture: rasterize page 1 of each engine's PDF at 72 dpi (pdftoppm), score it against Chrome
 * (ImageMagick RMSE, normalized 0..1, and the share of pixels that differ by more than a 10% fuzz),
 * and build a labelled side-by-side montage  Chrome | dompdf | wkhtmltopdf | htmlpdf.
 *
 * Inputs : results/pdf/<fixture>.<engine>.pdf   (written by runners/suite.php)
 * Outputs: results/png/<fixture>.<engine>.png, results/montage/<fixture>.png, results/compare.json
 */
declare(strict_types=1);

$root = dirname(__DIR__);
$font = '/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf';
$fixtures = ['invoice', 'report-50-fixed', 'report-50-gcpm', 'table-20k', 'dashboard', 'fonts-images', 'tailwind', 'breaks'];
$engines = ['chrome' => 'Chrome', 'dompdf' => 'dompdf', 'wkhtmltopdf' => 'wkhtmltopdf', 'fulgur' => 'fulgur-cli 0.41', 'htmlpdf' => 'htmlpdf'];
// fulgur-cli is scored (and in the results table) but not drawn: a fifth tile makes the montage too wide, and htmlpdf is the same engine.
$montageEngines = ['chrome', 'dompdf', 'wkhtmltopdf', 'htmlpdf'];
@mkdir("$root/results/png", 0777, true);
@mkdir("$root/results/montage", 0777, true);

function statusOf(string $root, string $fx, string $eng): string
{
    $f = "$root/results/$fx.$eng.run1.json";
    return is_file($f) ? (string) json_decode(file_get_contents($f), true)['status'] : 'not run';
}

$out = [];
foreach ($fixtures as $fx) {
    $png = [];
    foreach ($engines as $eng => $label) {
        $pdf = "$root/results/pdf/$fx.$eng.pdf";
        $dest = "$root/results/png/$fx.$eng.png";
        @unlink($dest);
        if (is_file($pdf)) {
            exec(sprintf('pdftoppm -r 72 -png -f 1 -l 1 -singlefile %s %s', escapeshellarg($pdf), escapeshellarg(substr($dest, 0, -4))));
        }
        $png[$eng] = is_file($dest) ? $dest : null;
    }
    $haveRef = $png['chrome'] !== null;   // without a Chrome page 1 there is nothing to score against; tiles are still built
    [$w, $h] = $haveRef
        ? array_map('intval', explode('x', trim((string) shell_exec('identify -format "%wx%h" ' . escapeshellarg($png['chrome'])))))
        : [595, 842];

    $scores = [];
    $tiles = [];
    foreach ($engines as $eng => $label) {
        $caption = $label;
        $draw = in_array($eng, $montageEngines, true);
        if ($png[$eng] === null) {
            $ph = "$root/results/png/$fx.$eng.missing.png";   // placeholder tile for a failed engine
            $st = statusOf($root, $fx, $eng);
            exec(sprintf('convert -size %dx%d xc:"#eeeeee" -gravity center -font %s -pointsize 26 -fill "#b00020" -annotate 0 %s %s', $w, $h, $font, escapeshellarg("$label\nFAILED: $st\n(no PDF produced)"), escapeshellarg($ph)));
            if ($draw) { $tiles[] = ['file' => $ph, 'caption' => "$label - $st"]; }
            $scores[$eng] = null;
            continue;
        }
        if (!$haveRef) {
            $scores[$eng] = ['rmse' => null, 'diff_pixels_pct' => null, 'page1_size' => trim((string) shell_exec('identify -format "%wx%h" ' . escapeshellarg($png[$eng])))];
            if ($draw) { $tiles[] = ['file' => $png[$eng], 'caption' => "$label (no Chrome reference)"]; }
            continue;
        }
        if ($eng === 'chrome') {
            $scores[$eng] = ['rmse' => 0.0, 'diff_pixels_pct' => 0.0, 'page1_size' => "{$w}x{$h}"];
            if ($draw) { $tiles[] = ['file' => $png[$eng], 'caption' => 'Chrome (reference)']; }
            continue;
        }
        $norm = "$root/results/png/$fx.$eng.norm.tmp.png";   // same canvas as Chrome so compare accepts it
        exec(sprintf('convert %s -background white -gravity northwest -extent %dx%d %s', escapeshellarg($png[$eng]), $w, $h, escapeshellarg($norm)));
        $r = trim((string) shell_exec(sprintf('compare -metric RMSE %s %s null: 2>&1', escapeshellarg($png['chrome']), escapeshellarg($norm))));
        $rmse = preg_match('/\(([\d.e+-]+)\)/', $r, $m) ? (float) $m[1] : null;
        $ae = (float) trim((string) shell_exec(sprintf('compare -metric AE -fuzz 10%% %s %s null: 2>&1', escapeshellarg($png['chrome']), escapeshellarg($norm))));
        @unlink($norm);
        $scores[$eng] = [
            'rmse' => $rmse,
            'diff_pixels_pct' => round(100 * $ae / ($w * $h), 2),
            'page1_size' => trim((string) shell_exec('identify -format "%wx%h" ' . escapeshellarg($png[$eng]))),
        ];
        if ($draw) { $tiles[] = ['file' => $png[$eng], 'caption' => sprintf('%s - diff vs Chrome: RMSE %.3f, %.1f%% px', $label, $rmse ?? NAN, $scores[$eng]['diff_pixels_pct'])]; }
    }
    $args = '';
    foreach ($tiles as $t) {
        $args .= sprintf(' -label %s %s', escapeshellarg($t['caption']), escapeshellarg($t['file']));
    }
    $montage = "$root/results/montage/$fx.png";
    exec(sprintf('montage -font %s -pointsize 16 %s -tile %dx1 -geometry +8+8 -background "#cfcfcf" %s', $font, $args, count($tiles), escapeshellarg($montage)));
    foreach (glob("$root/results/png/$fx.*.missing.png") ?: [] as $f) { @unlink($f); }
    $out[$fx] = $scores;
    echo "$fx: " . json_encode($scores) . "\n";
}
file_put_contents("$root/results/compare.json", json_encode($out, JSON_PRETTY_PRINT) . "\n");
