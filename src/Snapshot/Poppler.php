<?php

namespace RustPdf\Snapshot;

use RustPdf\Exceptions\SnapshotException;
use Symfony\Component\Process\ExecutableFinder;
use Symfony\Component\Process\Process;

/**
 * Runs the poppler programs (pdftotext, pdfinfo, pdftoppm). They are found on the PATH, or in the directory
 * given here or in RUSTPDF_POPPLER_PATH. A missing program throws; nothing is skipped silently.
 */
class Poppler
{
    private ?string $directory;

    public function __construct(?string $directory = null)
    {
        $directory ??= getenv('RUSTPDF_POPPLER_PATH') ?: null;
        $this->directory = $directory !== null ? rtrim($directory, '/\\') : null;
    }

    /**
     * @param  list<string>  $arguments
     */
    public function run(string $program, array $arguments): string
    {
        $process = new Process([$this->find($program), ...$arguments]);
        $process->setTimeout(120);
        $process->run();

        if (! $process->isSuccessful()) {
            throw SnapshotException::programFailed($program, $process->getErrorOutput());
        }

        return $process->getOutput();
    }

    private function find(string $program): string
    {
        $path = $this->directory !== null
            ? $this->directory.'/'.$program
            : (new ExecutableFinder)->find($program);

        if ($path === null || ! is_file($path) || ! is_executable($path)) {
            throw SnapshotException::missingProgram($program);
        }

        return $path;
    }
}
