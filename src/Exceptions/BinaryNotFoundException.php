<?php

namespace RustPdf\Exceptions;

use RuntimeException;
use RustPdf\Binary\Release;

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
            .'`COPY --from=fellipesg/htmlpdf:'.Release::VERSION.' /htmlpdf /usr/local/bin/htmlpdf`, or set RUSTPDF_BINARY.'
        );
    }
}
