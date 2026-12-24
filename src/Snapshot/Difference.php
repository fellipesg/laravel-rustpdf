<?php

namespace RustPdf\Snapshot;

/**
 * One thing that differs between a baseline and the current PDF.
 */
final class Difference
{
    /**
     * @param  'layout'|'pages'|'page_size'|'page_break'|'text'|'removed'|'inserted'|'moved'|'visual'  $kind
     */
    public function __construct(
        public readonly string $kind,
        public readonly ?int $page,
        public readonly string $message,
    ) {}
}
