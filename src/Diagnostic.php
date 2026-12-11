<?php

namespace RustPdf;

/**
 * One line of htmlpdf's stderr (JSON Lines). See rust/README.md, "Diagnostics".
 */
final class Diagnostic
{
    /**
     * @param  array<string, mixed>  $fields  everything besides level, code and message (url, path, option...)
     */
    public function __construct(
        public readonly string $level,
        public readonly string $code,
        public readonly string $message,
        public readonly array $fields = [],
    ) {}

    /**
     * A stderr line that is not JSON (it should not happen) is kept as an
     * `unparsed` warning rather than dropped.
     */
    public static function fromLine(string $line): self
    {
        $data = json_decode($line, true);

        if (! is_array($data) || ! isset($data['code'], $data['message'])) {
            return new self('warn', 'unparsed', $line);
        }

        $fields = $data;
        unset($fields['level'], $fields['code'], $fields['message']);

        return new self(
            (string) ($data['level'] ?? 'warn'),
            (string) $data['code'],
            (string) $data['message'],
            $fields,
        );
    }

    /**
     * @return list<self>
     */
    public static function parse(string $stderr): array
    {
        $lines = preg_split('/\R/', trim($stderr)) ?: [];

        return array_values(array_map(
            self::fromLine(...),
            array_filter($lines, fn (string $line) => trim($line) !== ''),
        ));
    }

    public function isError(): bool
    {
        return $this->level === 'error';
    }

    /**
     * Engine output (HTML parse errors, font discovery notes) that does not
     * mean anything went wrong with the PDF.
     */
    public function isEngineNoise(): bool
    {
        return $this->code === 'engine';
    }

    public function __toString(): string
    {
        return "[{$this->code}] {$this->message}";
    }
}
