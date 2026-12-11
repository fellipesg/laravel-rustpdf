<?php

namespace RustPdf;

final class RenderResult
{
    /**
     * @param  string|null  $pdf  the PDF bytes, or null when htmlpdf wrote it to a file
     * @param  list<Diagnostic>  $diagnostics  warnings htmlpdf reported (a successful run has no errors)
     */
    public function __construct(
        public readonly ?string $pdf,
        public readonly array $diagnostics,
    ) {}
}
