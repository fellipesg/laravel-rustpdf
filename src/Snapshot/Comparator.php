<?php

namespace RustPdf\Snapshot;

/**
 * Compares a baseline with the current snapshot. Lines are matched by text with an LCS diff first, so one
 * inserted line is "inserted", not "everything below moved"; then the matched lines' positions are checked
 * against the tolerances of the baseline's source. Position drift is reported once per run of lines.
 *
 * rustpdf baselines are strict (same binary, same output). dompdf baselines are loose: a different layout engine
 * puts lines in other places and splits them differently, so the text is checked as the characters on each
 * page plus the share of lines that match, y as the step from the previous matched line, and page breaks exactly.
 *
 * An accepted difference (see Matcher) silences only the difference it describes, up to its own limit.
 *
 * @phpstan-type Accepted array{kind: string, page: int, text: string, reason: string, max_dx?: float|int, max_dy?: float|int, source?: string}
 */
class Comparator
{
    private const EPSILON = 1e-9;

    private const KIND_ORDER = ['layout', 'pages', 'page_size', 'page_break', 'text', 'removed', 'inserted', 'moved', 'visual'];

    /**
     * @return array<string, mixed>
     */
    public static function defaults(string $source): array
    {
        if ($source === 'dompdf') {
            return [
                'ignore_whitespace' => true,
                'max_dx' => 12.0,
                'max_step_dy' => 8.0,
                'min_line_match' => 0.9,
                'page_breaks' => true,
                'max_pixel_diff' => null,
                'max_rmse' => 0.10,
            ];
        }

        return [
            'ignore_whitespace' => false,
            'max_dx' => 1.5,
            'max_dy' => 1.5,
            'page_breaks' => true,
            'max_pixel_diff' => 0.005,
            'max_rmse' => null,
        ];
    }

    /**
     * @param  array<string, mixed>  $options  overrides of the defaults of the baseline's source (null values are ignored)
     * @param  list<Accepted>  $accepted
     * @return array{differences: list<Difference>, used: list<int>, notes: list<string>}
     */
    public function compare(Snapshot $baseline, Snapshot $current, array $options = [], array $accepted = []): array
    {
        $source = $baseline->source;
        $o = array_merge(self::defaults($source), array_filter($options, fn ($v) => $v !== null));
        $loose = $source === 'dompdf';

        $differences = [];
        $notes = [];
        $used = [];

        if ($baseline->htmlpdf !== null && $current->htmlpdf !== null && $baseline->htmlpdf !== $current->htmlpdf) {
            $notes[] = "The baseline was made with {$baseline->htmlpdf}; this render used {$current->htmlpdf}.";
        }

        if (! $loose && $baseline->layout !== null && $current->layout !== null) {
            foreach (array_unique([...array_keys($baseline->layout), ...array_keys($current->layout)]) as $key) {
                $was = $baseline->layout[$key] ?? null;
                $now = $current->layout[$key] ?? null;
                if ($was !== $now) {
                    $differences[] = new Difference('layout', null, "layout option '{$key}' is ".$this->value($now).', the baseline has '.$this->value($was));
                }
            }
        }

        if ($baseline->pageCount() !== $current->pageCount()) {
            $differences[] = new Difference('pages', null, "the document has {$current->pageCount()} pages, the baseline has {$baseline->pageCount()}");
        }

        $norm = fn (string $text): string => $o['ignore_whitespace'] ? (preg_replace('/\s+/u', '', $text) ?? $text) : $text;
        $matchedLines = 0;
        $baselineLines = 0;
        $currentLines = 0;

        $n = min($baseline->pageCount(), $current->pageCount());
        $pages = [];

        for ($p = 0; $p < $n; $p++) {
            $page = $p + 1;
            $b = $baseline->pages[$p];
            $c = $current->pages[$p];

            if (abs($b['width'] - $c['width']) > self::EPSILON || abs($b['height'] - $c['height']) > self::EPSILON) {
                $differences[] = new Difference('page_size', $page, "page {$page} is {$this->size($c)} pt, the baseline has {$this->size($b)} pt");
            }

            if ($o['page_breaks']) {
                foreach (['starts' => true, 'ends' => false] as $verb => $first) {
                    $was = $this->edge($b['lines'], $first);
                    $now = $this->edge($c['lines'], $first);
                    if ($was === null && $now === null || $norm((string) $was) === $norm((string) $now)) {
                        continue;
                    }
                    if ($this->accept($accepted, $used, 'page_break', $page, $source, [$norm((string) $was), $norm((string) $now)])) {
                        continue;
                    }
                    $differences[] = new Difference('page_break', $page, "page {$page} {$verb} with ".$this->quote($now).' instead of '.$this->quote($was));
                }
            }

            $keysB = array_map(fn (array $l) => $norm($l['text']), $b['lines']);
            $keysC = array_map(fn (array $l) => $norm($l['text']), $c['lines']);
            $matches = $this->lcs($keysB, $keysC);

            $matchedLines += count($matches);
            $baselineLines += count($keysB);
            $currentLines += count($keysC);

            $pages[$p] = ['b' => $b['lines'], 'c' => $c['lines'], 'keysB' => $keysB, 'keysC' => $keysC, 'matches' => $matches];
        }

        $spilled = $loose ? [[], []] : $this->spilledLines($pages);

        foreach ($pages as $p => $data) {
            $page = $p + 1;

            if ($loose) {
                array_push($differences, ...$this->compareCharacters($page, $data['b'], $data['c']));
            } else {
                array_push($differences, ...$this->textDifferences($page, $data['b'], $data['c'], $data['matches'], $spilled[0][$p] ?? [], $spilled[1][$p] ?? [], $accepted, $used, $source, $norm));
            }

            array_push($differences, ...$this->movedLines($page, $data['b'], $data['c'], $data['matches'], $o, $loose, $accepted, $used, $source, $norm));
        }

        if ($loose) {
            $share = $baselineLines === 0 && $currentLines === 0 ? 1.0 : min(
                $baselineLines > 0 ? $matchedLines / $baselineLines : 0.0,
                $currentLines > 0 ? $matchedLines / $currentLines : 0.0,
            );
            if ($share + self::EPSILON < $o['min_line_match']) {
                $differences[] = new Difference('text', null, sprintf(
                    'only %.1f%% of the lines match by text (at least %.1f%% needed): %d of %d lines in the baseline, %d of %d in this render',
                    $share * 100, $o['min_line_match'] * 100, $matchedLines, $baselineLines, $matchedLines, $currentLines,
                ));
            }
        }

        usort($differences, fn (Difference $x, Difference $y) => [array_search($x->kind, self::KIND_ORDER, true), $x->page ?? 0] <=> [array_search($y->kind, self::KIND_ORDER, true), $y->page ?? 0]);

        ksort($used);

        return ['differences' => $differences, 'used' => array_keys($used), 'notes' => $notes];
    }

    /**
     * Which accepted entries nothing consumed, given the indexes the comparisons used.
     *
     * @param  list<Accepted>  $accepted
     * @param  list<int>  $used
     * @return list<Accepted>
     */
    public static function stale(array $accepted, array $used): array
    {
        return array_values(array_filter($accepted, fn (int $i) => ! in_array($i, $used, true), ARRAY_FILTER_USE_KEY));
    }

    /**
     * Lines that only crossed a page break: unmatched on page p and the same text unmatched on page p+1 or p-1.
     * The page_break differences already say it, so these are not "removed" and "inserted" as well. Done per
     * page pair, never over the whole document, so memory stays small on long documents.
     *
     * @param  array<int, array{keysB: list<string>, keysC: list<string>, matches: list<array{0: int, 1: int}>}>  $pages
     * @return array{0: array<int, array<int, true>>, 1: array<int, array<int, true>>} baseline lines and current lines to leave out, by page index
     */
    private function spilledLines(array $pages): array
    {
        $unmatchedB = [];
        $unmatchedC = [];
        foreach ($pages as $p => $data) {
            $unmatchedB[$p] = array_values(array_diff(array_keys($data['keysB']), array_column($data['matches'], 0)));
            $unmatchedC[$p] = array_values(array_diff(array_keys($data['keysC']), array_column($data['matches'], 1)));
        }

        $skipB = [];
        $skipC = [];
        foreach ($pages as $p => $data) {
            foreach ($unmatchedB[$p] as $i) {
                foreach ([$p + 1, $p - 1] as $q) {
                    foreach ($unmatchedC[$q] ?? [] as $j) {
                        if (! isset($skipC[$q][$j]) && $pages[$q]['keysC'][$j] === $data['keysB'][$i]) {
                            $skipB[$p][$i] = true;
                            $skipC[$q][$j] = true;

                            continue 3;
                        }
                    }
                }
            }
        }

        return [$skipB, $skipC];
    }

    /**
     * Changed, removed and inserted lines: what sits between the matched lines of the two pages.
     *
     * @param  list<array{text: string, x: float, y: float}>  $b
     * @param  list<array{text: string, x: float, y: float}>  $c
     * @param  list<array{0: int, 1: int}>  $matches
     * @param  array<int, true>  $skipB  baseline lines that only crossed a page break
     * @param  array<int, true>  $skipC  current lines that only crossed a page break
     * @param  list<Accepted>  $accepted
     * @param  array<int, true>  $used
     * @return list<Difference>
     */
    private function textDifferences(int $page, array $b, array $c, array $matches, array $skipB, array $skipC, array $accepted, array &$used, string $source, \Closure $norm): array
    {
        $differences = [];
        $matches[] = [count($b), count($c)];
        $previousB = -1;
        $previousC = -1;

        foreach ($matches as [$i, $j]) {
            $removed = $i - $previousB > 1 ? array_values(array_filter(range($previousB + 1, $i - 1), fn (int $k) => ! isset($skipB[$k]))) : [];
            $inserted = $j - $previousC > 1 ? array_values(array_filter(range($previousC + 1, $j - 1), fn (int $k) => ! isset($skipC[$k]))) : [];

            while ($removed !== [] && $inserted !== []) {
                $was = $b[array_shift($removed)]['text'];
                $now = $c[array_shift($inserted)]['text'];
                if (! $this->accept($accepted, $used, 'text', $page, $source, [$norm($was), $norm($now)])) {
                    $differences[] = new Difference('text', $page, "page {$page}: line ".$this->quote($was).' became '.$this->quote($now));
                }
            }
            foreach ($removed as $k) {
                if (! $this->accept($accepted, $used, 'removed', $page, $source, [$norm($b[$k]['text'])])) {
                    $differences[] = new Difference('removed', $page, "page {$page}: line removed: ".$this->quote($b[$k]['text']));
                }
            }
            foreach ($inserted as $k) {
                if (! $this->accept($accepted, $used, 'inserted', $page, $source, [$norm($c[$k]['text'])])) {
                    $differences[] = new Difference('inserted', $page, "page {$page}: line inserted: ".$this->quote($c[$k]['text']));
                }
            }

            $previousB = $i;
            $previousC = $j;
        }

        return $differences;
    }

    /**
     * dompdf: the same characters on the page, in any order.
     *
     * @param  list<array{text: string, x: float, y: float}>  $b
     * @param  list<array{text: string, x: float, y: float}>  $c
     * @return list<Difference>
     */
    private function compareCharacters(int $page, array $b, array $c): array
    {
        $was = $this->characters($b);
        $now = $this->characters($c);
        if ($was === $now) {
            return [];
        }

        $missing = [];
        $extra = [];
        foreach (array_unique([...array_keys($was), ...array_keys($now)]) as $char) {
            $delta = ($now[$char] ?? 0) - ($was[$char] ?? 0);
            if ($delta < 0) {
                $missing[] = "'{$char}' x".(-$delta);
            } elseif ($delta > 0) {
                $extra[] = "'{$char}' x{$delta}";
            }
        }

        return [new Difference('text', $page, "page {$page}: the characters on the page differ"
            .($missing !== [] ? '; missing: '.implode(' ', array_slice($missing, 0, 12)) : '')
            .($extra !== [] ? '; extra: '.implode(' ', array_slice($extra, 0, 12)) : ''))];
    }

    /**
     * @param  list<array{text: string, x: float, y: float}>  $lines
     * @return array<string, int>
     */
    private function characters(array $lines): array
    {
        $text = preg_replace('/\s+/u', '', implode('', array_column($lines, 'text'))) ?? '';
        $counts = array_count_values(preg_split('//u', $text, -1, PREG_SPLIT_NO_EMPTY) ?: []);
        ksort($counts);

        return $counts;
    }

    /**
     * @param  list<array{text: string, x: float, y: float}>  $b
     * @param  list<array{text: string, x: float, y: float}>  $c
     * @param  list<array{0: int, 1: int}>  $matches
     * @param  array<string, mixed>  $o
     * @param  list<Accepted>  $accepted
     * @param  array<int, true>  $used
     * @return list<Difference>
     */
    private function movedLines(int $page, array $b, array $c, array $matches, array $o, bool $loose, array $accepted, array &$used, string $source, \Closure $norm): array
    {
        $differences = [];
        $run = null;
        $previous = null;

        $flush = function () use (&$run, &$differences, $page, $loose) {
            if ($run !== null) {
                $differences[] = new Difference('moved', $page, $this->movedMessage($page, $run, $loose));
                $run = null;
            }
        };

        foreach ($matches as $k => [$i, $j]) {
            $dx = $c[$j]['x'] - $b[$i]['x'];
            // A run tolerates 1 pt: both positions are rounded to 0.5 pt.
            // rustpdf: the absolute move. dompdf: how much the step from the previous matched line changed.
            $dy = $loose
                ? ($previous === null ? 0.0 : ($c[$j]['y'] - $c[$previous[1]]['y']) - ($b[$i]['y'] - $b[$previous[0]]['y']))
                : $c[$j]['y'] - $b[$i]['y'];
            $previous = [$i, $j];

            $limitY = $loose ? $o['max_step_dy'] : $o['max_dy'];
            if (abs($dx) <= $o['max_dx'] + self::EPSILON && abs($dy) <= $limitY + self::EPSILON) {
                $flush();

                continue;
            }
            if ($this->accept($accepted, $used, 'moved', $page, $source, [$norm($b[$i]['text'])], $dx, $dy, $o['max_dx'], $limitY)) {
                $flush();

                continue;
            }

            if ($run !== null && $run['last'] === $k - 1 && abs($dx - $run['dx']) <= 1.0 + self::EPSILON && abs($dy - $run['dy']) <= 1.0 + self::EPSILON) {
                $run['count']++;
                $run['last'] = $k;

                continue;
            }

            $flush();
            $run = ['text' => $b[$i]['text'], 'dx' => $dx, 'dy' => $dy, 'count' => 1, 'last' => $k];
        }
        $flush();

        return $differences;
    }

    /**
     * @param  array{text: string, dx: float, dy: float, count: int}  $run
     */
    private function movedMessage(int $page, array $run, bool $loose): string
    {
        $parts = [];
        if (abs($run['dx']) > self::EPSILON) {
            $parts[] = $this->pt(abs($run['dx'])).' pt'.($run['dx'] > 0 ? ' right' : ' left');
        }
        if (abs($run['dy']) > self::EPSILON) {
            $parts[] = $this->pt(abs($run['dy'])).' pt'.($run['dy'] > 0 ? ' down' : ' up');
        }

        $message = "page {$page}: line ".$this->quote($run['text']).' moved '.implode(' and ', $parts)
            .($loose && abs($run['dy']) > self::EPSILON ? ' relative to the line before it' : '');

        if ($run['count'] > 1) {
            $message .= ', and the '.($run['count'] - 1).' '.($run['count'] === 2 ? 'line' : 'lines').' after it by about the same amount';
        }

        return $message;
    }

    /**
     * Whether an accepted entry covers this difference, consuming it. Entries match by page and line text.
     * A moved entry accepts a move only on the axes it names, up to the value it names: an axis without max_dx or
     * max_dy keeps the default tolerance of the baseline's source. For dompdf the y axis is the step from the
     * previous matched line, and max_dy is compared against that step.
     *
     * @param  list<Accepted>  $accepted
     * @param  array<int, true>  $used
     * @param  list<string>  $texts  the normalised baseline and/or current text the entry may name
     */
    private function accept(array $accepted, array &$used, string $kind, int $page, string $source, array $texts, ?float $dx = null, ?float $dy = null, float $toleranceDx = 0.0, float $toleranceDy = 0.0): bool
    {
        foreach ($accepted as $index => $entry) {
            if ($entry['kind'] !== $kind || $entry['page'] !== $page || (isset($entry['source']) && $entry['source'] !== $source)) {
                continue;
            }
            $text = preg_replace('/\s+/u', '', $entry['text']) ?? $entry['text'];
            if (! in_array($entry['text'], $texts, true) && ! in_array($text, $texts, true)) {
                continue;
            }
            if ($kind === 'moved' && (
                abs((float) $dx) > ($entry['max_dx'] ?? $toleranceDx) + self::EPSILON
                || abs((float) $dy) > ($entry['max_dy'] ?? $toleranceDy) + self::EPSILON
            )) {
                continue;
            }

            $used[$index] = true;

            return true;
        }

        return false;
    }

    /**
     * Longest common subsequence of two lists, as matched index pairs.
     *
     * @param  list<string>  $a
     * @param  list<string>  $b
     * @return list<array{0: int, 1: int}>
     */
    private function lcs(array $a, array $b): array
    {
        $n = count($a);
        $m = count($b);

        $start = 0;
        while ($start < $n && $start < $m && $a[$start] === $b[$start]) {
            $start++;
        }
        $endA = $n;
        $endB = $m;
        while ($endA > $start && $endB > $start && $a[$endA - 1] === $b[$endB - 1]) {
            $endA--;
            $endB--;
        }

        $matches = [];
        for ($i = 0; $i < $start; $i++) {
            $matches[] = [$i, $i];
        }

        $rows = $endA - $start;
        $cols = $endB - $start;
        if ($rows > 0 && $cols > 0) {
            // $table[i][j]: LCS length of a[start+i..] and b[start+j..].
            $table = array_fill(0, $rows + 1, array_fill(0, $cols + 1, 0));
            for ($i = $rows - 1; $i >= 0; $i--) {
                for ($j = $cols - 1; $j >= 0; $j--) {
                    $table[$i][$j] = $a[$start + $i] === $b[$start + $j]
                        ? $table[$i + 1][$j + 1] + 1
                        : max($table[$i + 1][$j], $table[$i][$j + 1]);
                }
            }
            for ($i = 0, $j = 0; $i < $rows && $j < $cols;) {
                if ($a[$start + $i] === $b[$start + $j]) {
                    $matches[] = [$start + $i, $start + $j];
                    $i++;
                    $j++;
                } elseif ($table[$i + 1][$j] >= $table[$i][$j + 1]) {
                    $i++;
                } else {
                    $j++;
                }
            }
        }

        for ($k = 0; $endA + $k < $n; $k++) {
            $matches[] = [$endA + $k, $endB + $k];
        }

        return $matches;
    }

    /**
     * @param  list<array{text: string, x: float, y: float}>  $lines
     */
    private function edge(array $lines, bool $first): ?string
    {
        if ($lines === []) {
            return null;
        }

        return $lines[$first ? 0 : count($lines) - 1]['text'];
    }

    private function quote(?string $text): string
    {
        if ($text === null) {
            return 'no text';
        }

        return "'".mb_strimwidth($text, 0, 60, '...')."'";
    }

    /**
     * @param  array{width: float, height: float}  $page
     */
    private function size(array $page): string
    {
        return $this->pt($page['width']).' x '.$this->pt($page['height']);
    }

    private function pt(float $value): string
    {
        return rtrim(rtrim(number_format($value, 1, '.', ''), '0'), '.');
    }

    private function value(mixed $value): string
    {
        return $value === null ? 'unset' : json_encode($value, JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE);
    }
}
