<?php

namespace RustPdf\Exceptions;

use RuntimeException;
use RustPdf\Diagnostic;

class RenderException extends RuntimeException
{
    /**
     * @param  list<Diagnostic>  $diagnostics  every line htmlpdf wrote to stderr
     */
    public function __construct(
        string $message,
        public readonly ?string $diagnosticCode = null,
        public readonly ?int $exitCode = null,
        public readonly array $diagnostics = [],
    ) {
        parent::__construct($message, $exitCode ?? 0);
    }

    /**
     * @param  list<Diagnostic>  $diagnostics
     */
    public static function fromFailedRun(int $exitCode, array $diagnostics, string $rawStderr): self
    {
        $errors = array_values(array_filter($diagnostics, fn (Diagnostic $d) => $d->isError()));
        $error = end($errors) ?: null;

        $message = $error
            ? "htmlpdf failed with exit code {$exitCode}: {$error}"
            : "htmlpdf failed with exit code {$exitCode}: ".(trim($rawStderr) ?: 'no output');

        $details = array_filter($diagnostics, fn (Diagnostic $d) => $d !== $error && ! $d->isEngineNoise());
        if ($details !== []) {
            $message .= "\n".implode("\n", array_map(fn (Diagnostic $d) => "  {$d}", $details));
        }

        return new self($message, $error?->code, $exitCode, $diagnostics);
    }

    /**
     * @param  list<Diagnostic>  $warnings
     */
    public static function fromWarnings(array $warnings): self
    {
        return new self(
            "htmlpdf reported warnings:\n".implode("\n", array_map(fn (Diagnostic $d) => "  {$d}", $warnings)),
            $warnings[0]->code ?? null,
            0,
            $warnings,
        );
    }
}
