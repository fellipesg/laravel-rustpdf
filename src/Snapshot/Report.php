<?php

namespace RustPdf\Snapshot;

/**
 * The text of a failed snapshot check: a short message for the assertion and the full report for the
 * `<name>.<source>.diff.txt` file next to the snapshot.
 */
final class Report
{
    private const SHORT_LIMIT = 12;

    /**
     * @param  list<Difference>  $differences
     * @param  list<string>  $notes
     */
    public static function short(string $name, string $source, array $differences, array $notes, ?string $reportPath): string
    {
        $count = count($differences);
        $lines = ["The PDF no longer matches the {$source} snapshot '{$name}' ({$count} ".($count === 1 ? 'difference' : 'differences').'):'];

        foreach (array_slice($differences, 0, self::SHORT_LIMIT) as $difference) {
            $lines[] = '  - '.$difference->message;
        }
        if ($count > self::SHORT_LIMIT) {
            $lines[] = '  ... and '.($count - self::SHORT_LIMIT).' more';
        }
        foreach ($notes as $note) {
            $lines[] = $note;
        }
        if ($reportPath !== null) {
            $lines[] = "Full report: {$reportPath}";
        }

        return implode("\n", $lines);
    }

    /**
     * @param  list<Difference>  $differences
     * @param  list<string>  $notes
     * @param  list<array<string, mixed>>  $stale  accepted entries that matched nothing
     */
    public static function full(string $name, Snapshot $baseline, array $differences, array $notes, array $stale = []): string
    {
        $lines = [
            "PDF snapshot '{$name}', baseline source: {$baseline->source}",
            'baseline: '.(implode(', ', array_filter([
                $baseline->package !== null ? "package {$baseline->package}" : null,
                $baseline->htmlpdf !== null ? $baseline->htmlpdf : null,
                $baseline->dompdf !== null ? "dompdf {$baseline->dompdf}" : null,
            ])) ?: 'no version data'),
            '',
        ];

        foreach ($differences as $difference) {
            $lines[] = '- '.$difference->message;
        }
        if ($notes !== []) {
            $lines[] = '';
            array_push($lines, ...$notes);
        }
        foreach ($stale as $entry) {
            $lines[] = 'stale accepted difference (matched nothing): '.json_encode($entry, JSON_UNESCAPED_UNICODE | JSON_UNESCAPED_SLASHES);
        }

        return implode("\n", $lines)."\n";
    }
}
