<?php

namespace RustPdf;

/**
 * The outcome of one document of a batch. See rust/README.md, "Batch mode".
 */
final class BatchItemResult
{
    /**
     * @param  string|int|null  $id  the id the item was added with
     * @param  list<Diagnostic>  $diagnostics  warnings for this document
     * @param  array<string, mixed>|null  $error  `code`, `message`, `exit` when the document failed
     */
    public function __construct(
        public readonly string|int|null $id,
        public readonly bool $ok,
        public readonly ?string $output,
        public readonly ?int $bytes,
        public readonly int $milliseconds,
        public readonly array $diagnostics = [],
        public readonly ?array $error = null,
    ) {}

    public function failed(): bool
    {
        return ! $this->ok;
    }

    public function errorCode(): ?string
    {
        return $this->error['code'] ?? null;
    }

    public function errorMessage(): ?string
    {
        return $this->error['message'] ?? null;
    }

    /**
     * @param  array<string, mixed>  $line  one decoded result line of `htmlpdf batch`
     */
    public static function fromLine(array $line): self
    {
        $ok = ($line['ok'] ?? false) === true;

        return new self(
            $line['id'] ?? null,
            $ok,
            $ok ? ($line['output'] ?? null) : null,
            $ok ? ($line['bytes'] ?? null) : null,
            (int) ($line['ms'] ?? 0),
            array_map(
                fn (array $w) => new Diagnostic(
                    (string) ($w['level'] ?? 'warn'),
                    (string) ($w['code'] ?? 'unknown'),
                    (string) ($w['message'] ?? ''),
                    array_diff_key($w, ['level' => 1, 'code' => 1, 'message' => 1]),
                ),
                array_values(array_filter($line['warnings'] ?? [], 'is_array')),
            ),
            $ok ? null : (is_array($line['error'] ?? null) ? $line['error'] : ['code' => 'unknown', 'message' => 'no error given']),
        );
    }
}
