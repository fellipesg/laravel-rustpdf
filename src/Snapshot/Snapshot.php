<?php

namespace RustPdf\Snapshot;

use RustPdf\Exceptions\SnapshotException;

/**
 * What is pinned about one PDF: per page its size and its text lines with their positions, in reading order.
 * Coordinates are poppler's (pt, origin top-left), rounded to 0.5 pt: x is the line's xMin, y its yMax
 * (the bottom of the line box, not a baseline). Stored as JSON, without a timestamp so a rewrite does not churn.
 */
final class Snapshot
{
    public const FORMAT = 1;

    /**
     * @param  'rustpdf'|'dompdf'  $source  the producer the baseline stands for
     * @param  list<array{width: float, height: float, lines: list<array{text: string, x: float, y: float}>}>  $pages
     * @param  array<string, mixed>|null  $layout  the render options that affect layout, when known
     */
    public function __construct(
        public readonly string $source,
        public readonly array $pages,
        public readonly ?string $package = null,
        public readonly ?string $htmlpdf = null,
        public readonly ?string $dompdf = null,
        public readonly ?array $layout = null,
    ) {}

    public static function round(float $value): float
    {
        return round($value * 2) / 2;
    }

    public function pageCount(): int
    {
        return count($this->pages);
    }

    public function withSource(string $source): self
    {
        return new self($source, $this->pages, $this->package, $this->htmlpdf, $this->dompdf, $this->layout);
    }

    /**
     * @param  array<string, mixed>|null  $layout
     */
    public function withMeta(?string $package, ?string $htmlpdf, ?string $dompdf, ?array $layout): self
    {
        return new self($this->source, $this->pages, $package, $htmlpdf, $dompdf, $layout);
    }

    public function toJson(): string
    {
        $data = ['format' => self::FORMAT, 'source' => $this->source];
        foreach (['package' => $this->package, 'htmlpdf' => $this->htmlpdf, 'dompdf' => $this->dompdf] as $key => $value) {
            if ($value !== null) {
                $data[$key] = $value;
            }
        }
        if ($this->layout !== null) {
            $layout = $this->layout;
            ksort($layout);
            $data['layout'] = $layout;
        }

        $data['pages'] = array_map(fn (array $page) => [
            'width' => $page['width'],
            'height' => $page['height'],
            'first' => $page['lines'][0]['text'] ?? null,
            'last' => $page['lines'][count($page['lines']) - 1]['text'] ?? null,
            'lines' => array_map(fn (array $line) => ['text' => $line['text'], 'x' => $line['x'], 'y' => $line['y']], $page['lines']),
        ], $this->pages);

        return json_encode($data, JSON_PRETTY_PRINT | JSON_UNESCAPED_UNICODE | JSON_UNESCAPED_SLASHES | JSON_PRESERVE_ZERO_FRACTION | JSON_THROW_ON_ERROR)."\n";
    }

    public static function fromJson(string $json): self
    {
        try {
            $data = json_decode($json, true, 512, JSON_THROW_ON_ERROR);
        } catch (\JsonException $e) {
            throw SnapshotException::unreadable('invalid JSON ('.$e->getMessage().')');
        }

        if (! is_array($data) || ($data['format'] ?? null) !== self::FORMAT || ! is_array($data['pages'] ?? null)
            || ! in_array($data['source'] ?? null, ['rustpdf', 'dompdf'], true)) {
            throw SnapshotException::unreadable('not a snapshot of format '.self::FORMAT);
        }

        $pages = [];
        foreach ($data['pages'] as $page) {
            $lines = [];
            foreach ($page['lines'] ?? [] as $line) {
                $lines[] = ['text' => (string) $line['text'], 'x' => (float) $line['x'], 'y' => (float) $line['y']];
            }
            $pages[] = ['width' => (float) $page['width'], 'height' => (float) $page['height'], 'lines' => $lines];
        }

        return new self($data['source'], $pages, $data['package'] ?? null, $data['htmlpdf'] ?? null, $data['dompdf'] ?? null, $data['layout'] ?? null);
    }

    /**
     * Where this snapshot first differs from another, exactly (used to prove two renders are the same), or null.
     */
    public function firstDifference(self $other): ?string
    {
        if ($this->pageCount() !== $other->pageCount()) {
            return "page count {$this->pageCount()} against {$other->pageCount()}";
        }

        foreach ($this->pages as $p => $page) {
            $lines = $page['lines'];
            $otherLines = $other->pages[$p]['lines'];
            if ($page['width'] !== $other->pages[$p]['width'] || $page['height'] !== $other->pages[$p]['height']) {
                return 'page '.($p + 1).' size differs';
            }
            if (count($lines) !== count($otherLines)) {
                return 'page '.($p + 1).' has '.count($lines).' lines against '.count($otherLines);
            }
            foreach ($lines as $l => $line) {
                if ($line !== $otherLines[$l]) {
                    return 'page '.($p + 1).' line '.($l + 1).' differs';
                }
            }
        }

        return null;
    }
}
