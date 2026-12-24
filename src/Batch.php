<?php

namespace RustPdf;

use InvalidArgumentException;
use RustPdf\Exceptions\RenderException;

/**
 * Many documents, one `htmlpdf batch` process. Each document renders exactly as it would alone (same bytes),
 * but the process start, the stylesheet and the fonts are paid once, and `jobs()` documents render in parallel.
 *
 *     $result = Pdf::batch()
 *         ->setPaper('a4')
 *         ->addView('invoice', ['invoice' => $a], storage_path('app/a.pdf'), id: 'a')
 *         ->addHtml($html, storage_path('app/b.pdf'), ['margin' => 10], id: 'b')
 *         ->jobs(4)
 *         ->run();
 *
 * The options set on the batch (setPaper, setOptions...) apply to every document; options given to an
 * `add*` call override them for that document. Documents always go to files: `htmlpdf batch` has no stdout PDFs.
 */
class Batch
{
    /** @var list<array<string, mixed>> */
    private array $jobs = [];

    private ?int $parallel = null;

    private ?float $timeout = null;

    public function __construct(
        private readonly Renderer $renderer,
        private readonly PDF $template,
    ) {}

    /**
     * Add several documents at once. Each item has `output` and one of `view` (with optional `data`), `html` or
     * `file`, plus optional `options`, `strict` and `id`.
     *
     * @param  list<array<string, mixed>>  $items
     */
    public function addMany(array $items): static
    {
        foreach ($items as $item) {
            $output = $item['output'] ?? throw new InvalidArgumentException('A batch item needs an `output` path.');
            $options = $item['options'] ?? [];
            $id = $item['id'] ?? null;
            $strict = $item['strict'] ?? null;

            match (true) {
                isset($item['view']) => $this->addView($item['view'], $item['data'] ?? [], $output, $options, $id, $strict),
                isset($item['html']) => $this->addHtml($item['html'], $output, $options, $id, $strict),
                isset($item['file']) => $this->addFile($item['file'], $output, $options, $id, $strict),
                default => throw new InvalidArgumentException('A batch item needs `view`, `html` or `file`.'),
            };
        }

        return $this;
    }

    /**
     * @param  array<string, mixed>  $data
     * @param  array<string, mixed>  $options
     */
    public function addView(string $view, array $data, string $output, array $options = [], string|int|null $id = null, ?bool $strict = null): static
    {
        return $this->push($this->document($options, $strict)->loadView($view, $data), $output, $id);
    }

    /**
     * @param  array<string, mixed>  $options
     */
    public function addHtml(string $html, string $output, array $options = [], string|int|null $id = null, ?bool $strict = null): static
    {
        return $this->push($this->document($options, $strict)->loadHTML($html), $output, $id);
    }

    /**
     * Relative URLs resolve against the file's directory, as with `Pdf::loadFile()`.
     *
     * @param  array<string, mixed>  $options
     */
    public function addFile(string $file, string $output, array $options = [], string|int|null $id = null, ?bool $strict = null): static
    {
        return $this->push($this->document($options, $strict)->loadFile($file), $output, $id);
    }

    /**
     * Worker processes (default: the CPU count, at most the number of documents).
     */
    public function jobs(?int $workers): static
    {
        if ($workers !== null && $workers < 1) {
            throw new InvalidArgumentException('jobs() needs a positive number.');
        }
        $this->parallel = $workers;

        return $this;
    }

    /**
     * Seconds the whole batch may take before the process is killed. Default: no limit.
     */
    public function timeout(?float $seconds): static
    {
        $this->timeout = $seconds;

        return $this;
    }

    /**
     * @param  string|array{0: float|int, 1: float|int}  $paper
     */
    public function setPaper(string|array $paper, string $orientation = 'portrait'): static
    {
        $this->template->setPaper($paper, $orientation);

        return $this;
    }

    /**
     * Options for every document (same keys as `Pdf::setOptions()`).
     *
     * @param  array<string, mixed>  $options
     */
    public function setOptions(array $options): static
    {
        $this->template->setOptions($options);

        return $this;
    }

    /**
     * @param  array<string, mixed>|string  $attribute
     */
    public function setOption(array|string $attribute, mixed $value = null): static
    {
        $this->template->setOption($attribute, $value);

        return $this;
    }

    public function setStrict(bool $strict = true): static
    {
        $this->template->setStrict($strict);

        return $this;
    }

    public function setBasePath(string $path): static
    {
        $this->template->setBasePath($path);

        return $this;
    }

    public function collapseAdjacentBreaks(bool $collapse = true): static
    {
        $this->template->collapseAdjacentBreaks($collapse);

        return $this;
    }

    public function lineHeight(string $mode = 'dompdf'): static
    {
        $this->template->lineHeight($mode);

        return $this;
    }

    public function boxSizing(string $mode = 'dompdf'): static
    {
        $this->template->boxSizing($mode);

        return $this;
    }

    public function defaultMargin(string|int|float|null $margin): static
    {
        $this->template->defaultMargin($margin);

        return $this;
    }

    /**
     * @param  array<string, string>  $info
     */
    public function addInfo(array $info): static
    {
        $this->template->addInfo($info);

        return $this;
    }

    public function count(): int
    {
        return count($this->jobs);
    }

    /**
     * Render everything. A document that fails does not stop the others: look at `failed()` or call
     * `throwIfFailed()` on the result.
     *
     * @throws RenderException when the process itself fails (missing binary, timeout, usage error)
     */
    public function run(): BatchResult
    {
        if ($this->jobs === []) {
            return new BatchResult([]);
        }

        $lines = $this->renderer->batch($this->jobs, $this->parallel, $this->timeout);

        $byId = [];
        foreach ($lines as $line) {
            $byId[$line['id'] ?? ''] = $line;
        }

        $items = [];
        foreach ($this->jobs as $job) {
            $line = $byId[$job['id']] ?? [
                'id' => $job['id'],
                'ok' => false,
                'error' => ['code' => 'missing_result', 'message' => 'htmlpdf batch ended without a result for this document'],
            ];
            $items[] = BatchItemResult::fromLine($line);
        }

        return new BatchResult($items);
    }

    /**
     * @param  array<string, mixed>  $options
     */
    private function document(array $options, ?bool $strict): PDF
    {
        $doc = clone $this->template;
        $doc->setOptions($options);
        if ($strict !== null) {
            $doc->setStrict($strict);
        }

        return $doc;
    }

    private function push(PDF $doc, string $output, string|int|null $id): static
    {
        $id ??= count($this->jobs);
        foreach ($this->jobs as $job) {
            if ($job['id'] === $id) {
                throw new InvalidArgumentException("Duplicate batch id [{$id}].");
            }
        }

        $this->jobs[] = ['id' => $id, 'output' => $output] + $doc->toJob();

        return $this;
    }
}
