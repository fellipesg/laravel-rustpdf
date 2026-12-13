<?php

namespace RustPdf\Exceptions;

use RuntimeException;

class BinaryNotFoundException extends RuntimeException
{
    public static function at(string $path): self
    {
        return new self("htmlpdf binary not found or not executable: {$path}. Check RUSTPDF_BINARY / rustpdf.binary.");
    }

    public static function notOnPath(): self
    {
        return new self(
            'htmlpdf is not on the PATH. Add it to your image with '
            .'`COPY --from=ghcr.io/fellipesg/htmlpdf:0.2 /htmlpdf /usr/local/bin/htmlpdf`, or set RUSTPDF_BINARY.'
        );
    }
}
