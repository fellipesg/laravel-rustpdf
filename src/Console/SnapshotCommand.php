<?php

namespace RustPdf\Console;

use Illuminate\Console\Command;
use InvalidArgumentException;
use RustPdf\Exceptions\BinaryNotFoundException;
use RustPdf\Exceptions\RenderException;
use RustPdf\Exceptions\SnapshotException;
use RustPdf\PDF;
use RustPdf\Snapshot\Matcher;
use Throwable;

/**
 * `php artisan rustpdf:snapshot {view}`: create, compare or update the PDF snapshot of one of your own Blade views
 * (or, with --all, of every document in config('rustpdf.snapshots.documents')). The comparison is the one
 * assertPdfMatchesSnapshot() makes: this command only renders and reports.
 */
class SnapshotCommand extends Command
{
    protected $signature = 'rustpdf:snapshot
        {view? : A Blade view name}
        {--data= : A JSON file, or a PHP file that returns an array: the data passed to the view}
        {--name= : The snapshot name (default: the view name with its dots replaced by dashes)}
        {--from=rustpdf : The renderer that makes the PDF and the baseline source: rustpdf or dompdf}
        {--visual : Also write and compare page images}
        {--update : Rewrite the --from baseline}
        {--check : Compare only: never write, a missing baseline fails, exit non-zero on any difference}
        {--all : Every document of config rustpdf.snapshots.documents (give no view)}
        {--strict : With --check, a stale accepted difference fails too}';

    protected $description = 'Create, compare or update PDF snapshots of Blade views (default name: the view name with dots as dashes)';

    public function handle(): int
    {
        $all = (bool) $this->option('all');
        $view = $this->argument('view');
        $from = (string) $this->option('from');

        if ($all === ($view !== null)) {
            return $this->invalid($all ? 'Give either a view or --all, not both.' : 'Give a view name, or --all.');
        }
        if (! in_array($from, Matcher::SOURCES, true)) {
            return $this->invalid('--from must be rustpdf or dompdf.');
        }
        if ($this->option('check') && $this->option('update')) {
            return $this->invalid('--check never writes and --update always writes: use one of them.');
        }
        if ($this->option('strict') && ! $this->option('check')) {
            return $this->invalid('--strict only applies with --check.');
        }
        if ($all && ($this->option('data') || $this->option('name'))) {
            return $this->invalid('--data and --name belong to one view: with --all, set them per document in the config.');
        }

        try {
            $documents = $all
                ? $this->configuredDocuments()
                : [['view' => (string) $view, 'data' => $this->option('data') ?: null, 'name' => $this->option('name') ?: null, 'options' => []]];
        } catch (InvalidArgumentException $e) {
            return $this->invalid($e->getMessage());
        }

        if ($all && $documents === []) {
            $this->components->warn('No documents: set rustpdf.snapshots.documents in config/rustpdf.php.');

            return self::SUCCESS;
        }

        $failed = 0;
        $counts = [];
        foreach ($documents as $document) {
            try {
                $result = $this->process($document);
            } catch (InvalidArgumentException $e) {
                if (! $all) {
                    return $this->invalid($e->getMessage());
                }
                $result = ['label' => $document['name'] ?? $document['view'], 'status' => 'failed', 'message' => $e->getMessage(), 'warnings' => []];
            } catch (SnapshotException|RenderException|BinaryNotFoundException $e) {
                $result = ['label' => $document['name'] ?? $document['view'], 'status' => 'failed', 'message' => $e->getMessage(), 'warnings' => []];
            }

            $counts[$result['status']] = ($counts[$result['status']] ?? 0) + 1;
            $failed += $result['status'] === 'failed' ? 1 : 0;
            $this->printResult($result);
        }

        if ($all) {
            $this->line('');
            $this->line(sprintf(
                '%d document(s): %s.',
                count($documents),
                implode(', ', array_map(fn ($status, $n) => "{$n} ".self::LABELS[$status], array_keys($counts), $counts)),
            ));
        }

        return $failed > 0 ? self::FAILURE : self::SUCCESS;
    }

    private const LABELS = ['passed' => 'OK', 'created' => 'created', 'updated' => 'updated', 'failed' => 'FAILED'];

    /**
     * @param  array{view: string, data: mixed, name: ?string, options: array<string, mixed>}  $document
     * @return array{label: string, status: string, message: string, warnings: list<string>}
     */
    private function process(array $document): array
    {
        $view = $document['view'];
        $options = $document['options'];
        $name = $document['name'] ?: str_replace('.', '-', $view);

        $from = $options['from'] ?? $options['source'] ?? (string) $this->option('from');
        unset($options['from']);
        if (! in_array($from, Matcher::SOURCES, true)) {
            throw new InvalidArgumentException("The 'from' option of '{$name}' must be rustpdf or dompdf.");
        }
        $options['source'] = $from;
        if ($this->option('visual')) {
            $options['visual'] = true;
        }
        if ($this->option('update')) {
            // Rewrite the --from baseline whatever the other baselines say.
            $options['checks'] = [$from];
        }

        if (! view()->exists($view)) {
            throw new InvalidArgumentException("`{$view}` is not a Blade view.");
        }
        $data = $this->data($document['data']);

        $matcher = new Matcher(
            Matcher::defaultDirectory(),
            ci: false,
            update: (bool) $this->option('update'),
            check: (bool) $this->option('check'),
            strict: (bool) $this->option('strict'),
        );

        if ($from === 'rustpdf') {
            $outcome = $matcher->assert(app(PDF::class)->loadView($view, $data), $name, $options);
        } else {
            $path = $this->renderWithDompdf($view, $data);
            try {
                $outcome = $matcher->assert($path, $name, $options);
            } finally {
                @unlink($path);
            }
        }

        return ['label' => $name, 'status' => $outcome['status'], 'message' => $outcome['message'], 'warnings' => $outcome['warnings']];
    }

    /**
     * Render with laravel-dompdf on the paper and orientation of config('rustpdf.options'), so the page size
     * matches the rustpdf render. Returns the path of a temporary PDF.
     *
     * @param  array<string, mixed>  $data
     */
    private function renderWithDompdf(string $view, array $data): string
    {
        if (! $this->dompdfInstalled()) {
            throw new InvalidArgumentException('--from=dompdf needs laravel-dompdf: composer require --dev barryvdh/laravel-dompdf');
        }

        $paper = config('rustpdf.options.paper') ?: 'a4';
        $orientation = config('rustpdf.options.orientation') ?: 'portrait';

        try {
            $pdf = app('dompdf.wrapper');
            $pdf->loadView($view, $data)->setPaper($paper, $orientation);
            $path = tempnam(sys_get_temp_dir(), 'rustpdf-dompdf-').'.pdf';
            file_put_contents($path, $pdf->output());
        } catch (Throwable $e) {
            throw new SnapshotException("dompdf could not render `{$view}`: ".$e->getMessage(), 0, $e);
        }

        return $path;
    }

    /**
     * Whether barryvdh/laravel-dompdf is available (a soft dependency).
     */
    protected function dompdfInstalled(): bool
    {
        return class_exists(\Barryvdh\DomPDF\PDF::class) && app()->bound('dompdf.wrapper');
    }

    /**
     * @return array<string, mixed>
     */
    private function data(mixed $data): array
    {
        if ($data === null || $data === '') {
            return [];
        }
        if (is_array($data)) {
            return $data;
        }
        if (! is_string($data)) {
            throw new InvalidArgumentException('The data of a document must be a path, an array or null.');
        }

        $file = is_file($data) ? $data : (is_file(base_path($data)) ? base_path($data) : null);
        if ($file === null) {
            throw new InvalidArgumentException("The data file {$data} does not exist.");
        }

        $extension = strtolower(pathinfo($file, PATHINFO_EXTENSION));
        $result = match ($extension) {
            'json' => json_decode((string) file_get_contents($file), true),
            'php' => (static fn (string $__file) => require $__file)($file),
            default => throw new InvalidArgumentException("The data file {$data} must be a .json or a .php file."),
        };

        if (! is_array($result)) {
            throw new InvalidArgumentException("The data file {$data} must ".($extension === 'json' ? 'hold a JSON object or list.' : 'return an array.'));
        }

        return $result;
    }

    /**
     * @return list<array{view: string, data: mixed, name: ?string, options: array<string, mixed>}>
     */
    private function configuredDocuments(): array
    {
        $entries = config('rustpdf.snapshots.documents', []);
        if (! is_array($entries)) {
            throw new InvalidArgumentException('rustpdf.snapshots.documents must be a list.');
        }

        $documents = [];
        foreach (array_values($entries) as $i => $entry) {
            if (! is_array($entry) || ! is_string($entry['view'] ?? null) || $entry['view'] === '') {
                throw new InvalidArgumentException("Entry {$i} of rustpdf.snapshots.documents needs a 'view'.");
            }
            if (isset($entry['options']) && ! is_array($entry['options'])) {
                throw new InvalidArgumentException("The 'options' of entry {$i} of rustpdf.snapshots.documents must be an array.");
            }
            $documents[] = [
                'view' => $entry['view'],
                'data' => $entry['data'] ?? null,
                'name' => isset($entry['name']) && is_string($entry['name']) && $entry['name'] !== '' ? $entry['name'] : null,
                'options' => $entry['options'] ?? [],
            ];
        }

        return $documents;
    }

    /**
     * @param  array{label: string, status: string, message: string, warnings: list<string>}  $result
     */
    private function printResult(array $result): void
    {
        $lines = $result['message'] === '' ? [] : explode("\n", rtrim($result['message']));
        $first = array_shift($lines);
        $this->line(self::LABELS[$result['status']].' '.$result['label'].($first !== null ? ': '.$first : ''));
        foreach ($lines as $line) {
            $this->line($line === '' ? '' : '    '.$line);
        }
        foreach ($result['warnings'] as $warning) {
            $this->components->warn($warning);
        }
    }

    private function invalid(string $message): int
    {
        $this->components->error($message);

        return self::INVALID;
    }
}
