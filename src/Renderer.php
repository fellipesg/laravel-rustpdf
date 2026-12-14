<?php

namespace RustPdf;

use RustPdf\Exceptions\BinaryNotFoundException;
use RustPdf\Exceptions\RenderException;
use Symfony\Component\Process\Exception\ProcessTimedOutException;
use Symfony\Component\Process\ExecutableFinder;
use Symfony\Component\Process\Process;

/**
 * Runs the htmlpdf binary. The contract (arguments, exit codes, JSON Lines
 * on stderr) is rust/README.md.
 */
class Renderer
{
    public function __construct(
        private readonly ?string $binary = null,
        private readonly ?float $timeout = 120,
    ) {}

    /**
     * Render HTML (given as a string, or as a file with $inputFile) to PDF.
     * With $outputFile the PDF goes straight to disk (htmlpdf writes it
     * atomically) and the result holds no bytes, so PHP memory stays flat.
     *
     * @param  array<string, mixed>  $options  htmlpdf options JSON keys
     *
     * @throws RenderException when htmlpdf exits non-zero or times out
     */
    public function render(?string $html, array $options = [], ?string $inputFile = null, ?string $outputFile = null, bool $strict = false): RenderResult
    {
        $command = [$this->binaryPath(), 'render'];
        if ($inputFile !== null) {
            array_push($command, '--input', $inputFile);
        }
        if ($outputFile !== null) {
            array_push($command, '--output', $outputFile);
        }
        $options = Options::compact($options);
        if ($options !== []) {
            array_push($command, '--options', json_encode($options, JSON_THROW_ON_ERROR | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE));
        }
        if ($strict) {
            $command[] = '--strict';
        }

        $process = new Process($command, null, null, $inputFile === null ? (string) $html : null, $this->timeout);

        try {
            $process->run();
        } catch (ProcessTimedOutException) {
            throw new RenderException(
                "htmlpdf did not finish within {$this->timeout} seconds (rustpdf.timeout).",
                'timeout',
                null,
                Diagnostic::parse($process->getErrorOutput()),
            );
        }

        $diagnostics = Diagnostic::parse($process->getErrorOutput());

        if (! $process->isSuccessful()) {
            throw RenderException::fromFailedRun((int) $process->getExitCode(), $diagnostics, $process->getErrorOutput());
        }

        return new RenderResult($outputFile === null ? $process->getOutput() : null, $diagnostics);
    }

    /**
     * Run `htmlpdf batch`: one process, many documents. Returns the decoded result lines in completion order.
     * Per-document failures are in the lines; only a failure of the process itself throws.
     *
     * @param  list<array<string, mixed>>  $jobs  `id`, `output`, `input` or `html`, `options`, `strict`
     * @return list<array<string, mixed>>
     *
     * @throws RenderException when htmlpdf cannot run the batch (exit other than 0 or 6) or times out
     */
    public function batch(array $jobs, ?int $workers = null, ?float $timeout = null): array
    {
        $command = [$this->binaryPath(), 'batch'];
        if ($workers !== null) {
            array_push($command, '--jobs', (string) $workers);
        }

        $input = '';
        foreach ($jobs as $job) {
            if (isset($job['options'])) {
                $job['options'] = Options::compact($job['options']);
                if ($job['options'] === []) {
                    unset($job['options']);
                }
            }
            $input .= json_encode($job, JSON_THROW_ON_ERROR | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE)."\n";
        }

        $process = new Process($command, null, null, $input, $timeout);

        try {
            $process->run();
        } catch (ProcessTimedOutException) {
            throw new RenderException("htmlpdf batch did not finish within {$timeout} seconds.", 'timeout');
        }

        // Exit 6: some documents failed (their lines say which). Any other non-zero exit is a failure of the run.
        if (! in_array($process->getExitCode(), [0, 6], true)) {
            throw RenderException::fromFailedRun((int) $process->getExitCode(), Diagnostic::parse($process->getErrorOutput()), $process->getErrorOutput());
        }

        $lines = [];
        foreach (preg_split('/\R/', $process->getOutput()) ?: [] as $line) {
            $decoded = trim($line) === '' ? null : json_decode($line, true);
            if (is_array($decoded)) {
                $lines[] = $decoded;
            }
        }

        return $lines;
    }

    public function version(): string
    {
        $process = new Process([$this->binaryPath(), '--version']);
        $process->mustRun();

        return trim($process->getOutput());
    }

    public function binaryPath(): string
    {
        if ($this->binary) {
            if (! is_file($this->binary) || ! is_executable($this->binary)) {
                throw BinaryNotFoundException::at($this->binary);
            }

            return $this->binary;
        }

        return (new ExecutableFinder)->find('htmlpdf') ?? throw BinaryNotFoundException::notOnPath();
    }
}
