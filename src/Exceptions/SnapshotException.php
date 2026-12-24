<?php

namespace RustPdf\Exceptions;

use RuntimeException;

class SnapshotException extends RuntimeException
{
    public static function missingProgram(string $program): self
    {
        return new self(
            "{$program} (poppler) was not found. PDF snapshots need poppler: install it with "
            .'`apt-get install poppler-utils` (Debian, Ubuntu) or `brew install poppler` (macOS), '
            .'or set RUSTPDF_POPPLER_PATH to the directory that holds it. Snapshot tests are never skipped silently.'
        );
    }

    public static function programFailed(string $program, string $stderr): self
    {
        return new self("{$program} failed: ".(trim($stderr) ?: 'no output'));
    }

    public static function unreadable(string $what): self
    {
        return new self("Cannot read the PDF snapshot data: {$what}");
    }
}
