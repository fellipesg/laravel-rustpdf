<?php

namespace RustPdf\Snapshot;

use DOMDocument;
use DOMElement;
use RustPdf\Exceptions\SnapshotException;

/**
 * Reads the text lines of a PDF with poppler: `pdfinfo` for the page count, `pdftotext -bbox-layout` for the
 * lines and where they sit. The output is XHTML: <page><flow><block><line><word>, text HTML-escaped.
 */
class Extractor
{
    public function __construct(private readonly Poppler $poppler = new Poppler) {}

    /**
     * @return list<array{width: float, height: float, lines: list<array{text: string, x: float, y: float}>}>
     */
    public function pages(string $pdfPath): array
    {
        $info = $this->poppler->run('pdfinfo', [$pdfPath]);
        if (! preg_match('/^Pages:\s+(\d+)/m', $info, $match)) {
            throw SnapshotException::unreadable("pdfinfo did not report the page count of {$pdfPath}");
        }

        $pages = $this->parse($this->poppler->run('pdftotext', ['-bbox-layout', $pdfPath, '-']));

        if (count($pages) !== (int) $match[1]) {
            throw SnapshotException::unreadable("pdfinfo reports {$match[1]} pages, pdftotext gave ".count($pages));
        }

        return $pages;
    }

    /**
     * @return list<array{width: float, height: float, lines: list<array{text: string, x: float, y: float}>}>
     */
    public function parse(string $xhtml): array
    {
        // pdftotext can emit control characters, which are not valid XML.
        $xhtml = preg_replace('/[\x00-\x08\x0B\x0C\x0E-\x1F]/', '', $xhtml) ?? $xhtml;

        $previous = libxml_use_internal_errors(true);
        $document = new DOMDocument;
        $loaded = $document->loadXML($xhtml, LIBXML_NONET | LIBXML_COMPACT);
        libxml_clear_errors();
        libxml_use_internal_errors($previous);

        if (! $loaded) {
            throw SnapshotException::unreadable('pdftotext -bbox-layout did not produce XML');
        }

        $pages = [];
        foreach ($document->getElementsByTagName('page') as $page) {
            $lines = [];
            foreach ($page->getElementsByTagName('line') as $line) {
                $words = [];
                foreach ($line->getElementsByTagName('word') as $word) {
                    $words[] = trim($word->textContent);
                }
                $text = trim(implode(' ', array_filter($words, fn (string $w) => $w !== '')));
                if ($text === '') {
                    continue;
                }

                $lines[] = [
                    'text' => $text,
                    'x' => Snapshot::round($this->number($line, 'xMin')),
                    'y' => Snapshot::round($this->number($line, 'yMax')),
                ];
            }

            $pages[] = [
                'width' => Snapshot::round($this->number($page, 'width')),
                'height' => Snapshot::round($this->number($page, 'height')),
                'lines' => $lines,
            ];
        }

        return $pages;
    }

    private function number(DOMElement $element, string $attribute): float
    {
        return (float) $element->getAttribute($attribute);
    }
}
