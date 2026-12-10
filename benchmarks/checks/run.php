<?php
/**
 * Evaluates checks/<fixture>.json against every engine's PDF (runs inside the container).
 *
 *   php checks/run.php
 *
 * Inputs : checks/<fixture>.json, results/pdf/<fixture>.<engine>.pdf
 * Output : results/checks.json  { fixture: { engine: { passed, total, items: [ {id, criterion, label, pass, detail} ] } } }
 *
 * Each PDF is read through poppler only: `pdftotext -layout` per page, `pdfinfo`, `pdffonts`, `pdfimages -list`.
 * Chrome is the reference: a check Chrome fails is a broken check, unless it is marked "chrome_exempt"
 * (Chrome cannot render that fixture at all, or renders it wrongly: see NOTES.md); run.php says which.
 *
 * Check types (all take "id", "label", "criterion" = styles | breaks | content, optional "chrome_exempt": true):
 *   pages          {min, max}                       page count between min and max
 *   text           {text, page?}                    the text is on the page (an int or "last"), or anywhere
 *   texts          {texts: [...]}                   every text is somewhere in the document
 *   same_line      {a, b}                           one line of the -layout text holds both strings
 *   same_page      {a, b}                           both markers are first found on the same page
 *   not_same_page  {a, b}                           ... on different pages
 *   all_same_page  {pairs: [[a, b], ...]}           same_page for every pair
 *   page_is        {marker, page}                   marker's page is N ("last" allowed)
 *   first_on_page  {marker}                         the marker is on the first non-empty line of its page
 *   on_pages       {marker, from, to}               marker on every page in from..to ("last", "last-1" allowed)
 *   lines_on_page  {regex, with, min}               at least min matches of regex on the page where marker `with` is
 *   font           {pattern}                        a font whose name matches the regex is embedded
 *   images         {min}                            at least min image objects (pdfimages -list, soft masks excluded)
 */
declare(strict_types=1);

$root = dirname(__DIR__);
$engines = ['chrome', 'dompdf', 'wkhtmltopdf', 'fulgur', 'htmlpdf'];
$out = [];

function pages(string $pdf): array
{
    $info = (string) shell_exec('pdfinfo ' . escapeshellarg($pdf) . ' 2>/dev/null');
    $n = preg_match('/^Pages:\s+(\d+)/m', $info, $m) ? (int) $m[1] : 0;
    $texts = [];
    for ($p = 1; $p <= $n; $p++) {
        $texts[$p] = (string) shell_exec(sprintf('pdftotext -layout -f %d -l %d %s - 2>/dev/null', $p, $p, escapeshellarg($pdf)));
    }
    return $texts;
}

function resolvePage(mixed $v, int $n): int
{
    if (is_int($v)) { return $v; }
    if ($v === 'last') { return $n; }
    if (preg_match('/^last-(\d+)$/', (string) $v, $m)) { return $n - (int) $m[1]; }
    return (int) $v;
}

function firstPage(array $texts, string $marker): ?int
{
    foreach ($texts as $p => $t) {
        if (str_contains($t, $marker)) { return $p; }
    }
    return null;
}

/** @return array{0: bool, 1: string} */
function evaluate(array $c, string $pdf, array $texts): array
{
    $n = count($texts);
    switch ($c['type']) {
        case 'pages':
            return [$n >= $c['min'] && $n <= $c['max'], "$n pages (want {$c['min']}-{$c['max']})"];
        case 'text':
            if (isset($c['page'])) {
                $p = resolvePage($c['page'], $n);
                $ok = isset($texts[$p]) && str_contains($texts[$p], $c['text']);
                return [$ok, $ok ? "on page $p" : "not on page $p"];
            }
            foreach ($texts as $p => $t) {
                if (str_contains($t, $c['text'])) { return [true, "on page $p"]; }
            }
            return [false, 'not found'];
        case 'texts':
            $all = implode("\n", $texts);
            $missing = array_values(array_filter($c['texts'], fn ($t) => !str_contains($all, $t)));
            return [!$missing, $missing ? 'missing: ' . implode(' | ', $missing) : 'all present'];
        case 'same_line':
            foreach ($texts as $p => $t) {
                foreach (explode("\n", $t) as $line) {
                    if (str_contains($line, $c['a']) && str_contains($line, $c['b'])) { return [true, "page $p"]; }
                }
            }
            return [false, 'never on one line'];
        case 'same_page':
        case 'not_same_page':
            $a = firstPage($texts, $c['a']); $b = firstPage($texts, $c['b']);
            if ($a === null || $b === null) { return [false, 'marker missing: ' . ($a === null ? $c['a'] : $c['b'])]; }
            $same = $a === $b;
            return [$c['type'] === 'same_page' ? $same : !$same, "{$c['a']} p$a, {$c['b']} p$b"];
        case 'all_same_page':
            $bad = [];
            foreach ($c['pairs'] as [$x, $y]) {
                $a = firstPage($texts, $x); $b = firstPage($texts, $y);
                if ($a === null || $b === null || $a !== $b) { $bad[] = "$x p" . ($a ?? '-') . " / $y p" . ($b ?? '-'); }
            }
            return [!$bad, $bad ? count($bad) . ' split: ' . implode('; ', array_slice($bad, 0, 3)) : count($c['pairs']) . ' pairs together'];
        case 'page_is':
            $p = firstPage($texts, $c['marker']);
            $want = resolvePage($c['page'], $n);
            return [$p === $want, $c['marker'] . ' on page ' . ($p ?? '-') . " (want $want)"];
        case 'first_on_page':
            $p = firstPage($texts, $c['marker']);
            if ($p === null) { return [false, 'marker missing']; }
            $lines = array_values(array_filter(array_map('trim', explode("\n", $texts[$p])), fn ($l) => $l !== ''));
            $ok = isset($lines[0]) && str_contains($lines[0], $c['marker']);
            return [$ok, $ok ? "first line of page $p" : "page $p starts with: " . mb_substr($lines[0] ?? '(empty)', 0, 50)];
        case 'on_pages':
            $from = resolvePage($c['from'], $n); $to = resolvePage($c['to'], $n);
            $missing = [];
            for ($p = $from; $p <= $to; $p++) {
                if (!isset($texts[$p]) || !str_contains($texts[$p], $c['marker'])) { $missing[] = $p; }
            }
            return [!$missing, $missing ? 'missing on pages ' . implode(',', $missing) : "on pages $from-$to"];
        case 'lines_on_page':
            $p = firstPage($texts, $c['with']);
            if ($p === null) { return [false, "{$c['with']} missing"]; }
            $count = preg_match_all($c['regex'], $texts[$p]);
            return [$count >= $c['min'], "$count match(es) on page $p (want >= {$c['min']})"];
        case 'font':
            $fonts = (string) shell_exec('pdffonts ' . escapeshellarg($pdf) . ' 2>/dev/null');
            $names = [];
            foreach (array_slice(explode("\n", trim($fonts)), 2) as $row) {
                if (preg_match('/^(\S+)\s+.*?\s(yes|no)\s+(yes|no)\s+(yes|no)\s+\d+\s+\d+\s*$/', $row, $m) && $m[2] === 'yes') { $names[] = $m[1]; }
            }
            foreach ($names as $name) {
                if (preg_match($c['pattern'], $name)) { return [true, $name]; }
            }
            return [false, 'embedded: ' . ($names ? implode(', ', array_slice($names, 0, 4)) : 'none')];
        case 'images':
            $rows = array_slice(explode("\n", trim((string) shell_exec('pdfimages -list ' . escapeshellarg($pdf) . ' 2>/dev/null'))), 2);
            $count = 0;
            foreach ($rows as $r) {
                $cols = preg_split('/\s+/', trim($r));
                if (($cols[2] ?? '') === 'image') { $count++; }
            }
            return [$count >= $c['min'], "$count image(s) (want >= {$c['min']})"];
    }
    return [false, 'unknown check type ' . $c['type']];
}

foreach (glob("$root/checks/*.json") ?: [] as $file) {
    $spec = json_decode((string) file_get_contents($file), true);
    $fx = $spec['fixture'];
    foreach ($engines as $eng) {
        $pdf = "$root/results/pdf/$fx.$eng.pdf";
        $has = is_file($pdf);
        $texts = $has ? pages($pdf) : [];
        $items = [];
        foreach ($spec['checks'] as $c) {
            [$ok, $detail] = $has ? evaluate($c, $pdf, $texts) : [false, 'no PDF produced'];
            $items[] = ['id' => $c['id'], 'criterion' => $c['criterion'], 'label' => $c['label'], 'pass' => $ok, 'detail' => $detail, 'chrome_exempt' => !empty($c['chrome_exempt'])];
        }
        $out[$fx][$eng] = [
            'passed' => count(array_filter($items, fn ($i) => $i['pass'])),
            'total' => count($items),
            'has_pdf' => $has,
            'items' => $items,
        ];
    }
    // Chrome is the reference: a check it fails is broken, unless the fixture exempts it.
    foreach ($out[$fx]['chrome']['items'] as $i) {
        if (!$i['pass'] && !$i['chrome_exempt'] && $out[$fx]['chrome']['has_pdf']) {
            fwrite(STDERR, "BROKEN CHECK (Chrome fails it): $fx / {$i['id']}: {$i['detail']}\n");
        }
    }
    $line = [];
    foreach ($out[$fx] as $eng => $r) { $line[] = "$eng {$r['passed']}/{$r['total']}"; }
    echo "$fx: " . implode(', ', $line) . "\n";
}
file_put_contents("$root/results/checks.json", json_encode($out, JSON_PRETTY_PRINT | JSON_UNESCAPED_UNICODE | JSON_UNESCAPED_SLASHES) . "\n");
