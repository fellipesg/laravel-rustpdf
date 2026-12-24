<?php

namespace RustPdf;

use Illuminate\Contracts\Filesystem\Factory as FilesystemFactory;
use Illuminate\Contracts\View\Factory as ViewFactory;
use Illuminate\Filesystem\Filesystem;
use Illuminate\Http\Response;
use Illuminate\Support\Str;
use RustPdf\Exceptions\RenderException;
use Symfony\Component\HttpFoundation\HeaderUtils;

/**
 * One PDF document. The method names and behaviour follow laravel-dompdf's
 * Barryvdh\DomPDF\PDF, so `Pdf::loadView('invoice', $data)->setPaper('a4')
 * ->download('invoice.pdf')` works unchanged.
 */
class PDF
{
    private ?string $html = null;

    private ?string $file = null;

    private ?string $basePath = null;

    /** @var array<string, mixed> */
    private array $options;

    private bool $showWarnings;

    private bool $strict;

    /** @var list<Diagnostic> */
    private array $warnings = [];

    private ?string $rendered = null;

    /**
     * @param  array<string, mixed>  $options  htmlpdf options (dompdf names accepted)
     */
    public function __construct(
        private readonly Renderer $renderer,
        private readonly ViewFactory $view,
        private readonly Filesystem $files,
        private readonly ?FilesystemFactory $storage,
        array $options = [],
        private readonly ?string $publicPath = null,
        bool $showWarnings = false,
        bool $strict = false,
        /** @var list<string> application URLs (config('app.url'), url('/'), asset('')) served from public_path() */
        private readonly array $appUrls = [],
    ) {
        $this->options = Options::normalize($options);
        $this->showWarnings = $showWarnings;
        $this->strict = $strict;
    }

    /**
     * @param  string|array{0: float|int, 1: float|int}  $paper  a paper keyword (a4, letter...) or [width_pt, height_pt]
     */
    public function setPaper(string|array $paper, string $orientation = 'portrait'): static
    {
        return $this->setOptions(['paper' => $paper, 'orientation' => $orientation]);
    }

    /**
     * Throw a RenderException when htmlpdf reports a warning (engine output excluded).
     */
    public function setWarnings(bool $warnings): static
    {
        $this->showWarnings = $warnings;

        return $this;
    }

    /**
     * Fail the render on any missing or refused asset (htmlpdf --strict).
     */
    public function setStrict(bool $strict = true): static
    {
        $this->strict = $strict;
        $this->rendered = null;

        return $this;
    }

    /**
     * wkhtmltopdf-compatible page breaks: adjacent forced breaks with nothing placed between them
     * collapse into one (an empty div with page-break-before and page-break-after: always no
     * longer leaves a blank page). Off by default.
     */
    public function collapseAdjacentBreaks(bool $collapse = true): static
    {
        return $this->setOptions(['collapse_adjacent_breaks' => $collapse]);
    }

    /**
     * 'dompdf' (the package default, see config/rustpdf.php) sizes and places text lines like
     * dompdf 3.1.4; 'css' is the browser's model.
     */
    public function lineHeight(string $mode = 'dompdf'): static
    {
        return $this->setOptions(['line_height' => $mode]);
    }

    /**
     * 'dompdf' (the package default, see config/rustpdf.php) ignores `box-sizing` like dompdf
     * 3.1.4, which has none: every box is content-box. 'css' honours it.
     */
    public function boxSizing(string $mode = 'dompdf'): static
    {
        return $this->setOptions(['box_sizing' => $mode]);
    }

    /**
     * The page margin of a document with no `@page { margin }`, side by side (number = mm, or
     * CSS lengths such as '1.2cm' or '10mm 15mm'). The package default is dompdf's 1.2cm, see
     * config/rustpdf.php. Null goes back to htmlpdf's 20mm.
     */
    public function defaultMargin(string|int|float|null $margin): static
    {
        return $this->setOptions(['default_margin' => $margin]);
    }

    public function loadHTML(string $string, ?string $encoding = null): static
    {
        if ($encoding !== null && strcasecmp($encoding, 'UTF-8') !== 0) {
            $string = mb_convert_encoding($string, 'UTF-8', $encoding);
        }

        $this->html = $string;
        $this->file = null;
        $this->rendered = null;

        return $this;
    }

    /**
     * Relative URLs resolve against the file's directory (unless setBasePath() is used).
     */
    public function loadFile(string $file): static
    {
        $this->file = $file;
        $this->html = null;
        $this->rendered = null;

        return $this;
    }

    /**
     * @param  array<string, mixed>  $data
     * @param  array<string, mixed>  $mergeData
     */
    public function loadView(string $view, array $data = [], array $mergeData = [], ?string $encoding = null): static
    {
        return $this->loadHTML($this->view->make($view, $data, $mergeData)->render(), $encoding);
    }

    /**
     * PDF metadata, dompdf style keys: Title, Author. Others are ignored
     * because htmlpdf does not write them.
     *
     * @param  array<string, string>  $info
     */
    public function addInfo(array $info): static
    {
        $map = ['title' => 'title', 'author' => 'author', 'lang' => 'lang'];

        foreach ($info as $key => $value) {
            if (isset($map[strtolower($key)])) {
                $this->options[$map[strtolower($key)]] = $value;
            }
        }
        $this->rendered = null;

        return $this;
    }

    /**
     * Directory relative URLs resolve against; it is also the first chroot directory.
     */
    public function setBasePath(string $path): static
    {
        $this->basePath = $path;
        $this->rendered = null;

        return $this;
    }

    /**
     * @param  array<string, mixed>|string  $attribute
     */
    public function setOption(array|string $attribute, mixed $value = null): static
    {
        return $this->setOptions(is_array($attribute) ? $attribute : [$attribute => $value]);
    }

    /**
     * @param  array<string, mixed>  $options
     * @param  bool  $mergeWithDefaults  false (laravel-dompdf's default) still merges: there is
     *                                   no separate defaults object to reset to here
     */
    public function setOptions(array $options, bool $mergeWithDefaults = false): static
    {
        $this->options = array_merge($this->options, Options::normalize($options));
        $this->rendered = null;

        return $this;
    }

    /**
     * @return array<string, mixed> the htmlpdf options this document will be rendered with
     */
    public function getOptions(): array
    {
        $options = $this->options;

        if ($this->basePath !== null) {
            $options['base_path'] = $this->basePath;
        } elseif ($this->file === null && ! isset($options['base_path'])) {
            $options['base_path'] = $this->publicPath;
        }

        // Not an htmlpdf option: it only controls the rewrite done here.
        unset($options['local_app_urls']);

        return Options::compact($options);
    }

    /**
     * The HTML as htmlpdf receives it: URLs of this application replaced by the files in public_path()
     * (`local_app_urls`, on by default), so they need no network.
     */
    private function documentHtml(): ?string
    {
        if ($this->html === null || ! ($this->options['local_app_urls'] ?? true) || $this->appUrls === []) {
            return $this->html;
        }

        return LocalAppUrls::rewrite($this->html, $this->appUrls, $this->basePath ?? $this->publicPath ?? public_path());
    }

    /**
     * The PDF as a string.
     *
     * @param  array<string, mixed>  $options  extra htmlpdf options for this call only
     */
    public function output(array $options = []): string
    {
        if ($options !== []) {
            return (clone $this)->setOptions($options)->output();
        }

        if ($this->rendered === null) {
            $result = $this->run(null);
            $this->rendered = (string) $result->pdf;
        }

        return $this->rendered;
    }

    /**
     * Write the PDF to a path, or to a Storage disk. Without a disk the binary
     * writes the file itself (atomically), and the PDF never enters PHP memory.
     */
    public function save(string $filename, ?string $disk = null): static
    {
        if ($disk !== null) {
            if ($this->storage === null) {
                throw new RenderException('Saving to a disk needs the filesystem manager (illuminate/filesystem).');
            }
            $this->storage->disk($disk)->put($filename, $this->output());

            return $this;
        }

        if ($this->rendered !== null) {
            $this->files->put($filename, $this->rendered);

            return $this;
        }

        $this->run($filename);

        return $this;
    }

    public function download(string $filename = 'document.pdf'): Response
    {
        return $this->response($filename, 'attachment');
    }

    public function stream(string $filename = 'document.pdf'): Response
    {
        return $this->response($filename, 'inline');
    }

    /**
     * Warnings from the last render. `engine` diagnostics are included.
     *
     * @return list<Diagnostic>
     */
    public function getWarnings(): array
    {
        return $this->warnings;
    }

    public function getRenderer(): Renderer
    {
        return $this->renderer;
    }

    /**
     * Start a batch of documents rendered by one htmlpdf process. This document's options (config defaults plus
     * anything set on it) are the defaults of every item; its own HTML, if any, is not rendered.
     *
     * @param  list<array<string, mixed>>  $items  see Batch::addMany()
     */
    public function batch(array $items = []): Batch
    {
        $template = clone $this;
        $template->html = null;
        $template->file = null;
        $batch = new Batch($this->renderer, $template);

        return $items === [] ? $batch : $batch->addMany($items);
    }

    /**
     * This document as one job of `htmlpdf batch` (everything but `id` and `output`).
     *
     * @return array<string, mixed>
     */
    public function toJob(): array
    {
        if ($this->html === null && $this->file === null) {
            throw new RenderException('Nothing to render: call loadView(), loadHTML() or loadFile() first.');
        }

        $job = $this->file !== null ? ['input' => $this->file] : ['html' => $this->documentHtml()];
        $options = $this->getOptions();
        if ($options !== []) {
            $job['options'] = $options;
        }
        if ($this->strict) {
            $job['strict'] = true;
        }

        return $job;
    }

    private function run(?string $outputFile): RenderResult
    {
        if ($this->html === null && $this->file === null) {
            throw new RenderException('Nothing to render: call loadView(), loadHTML() or loadFile() first.');
        }

        $result = $this->renderer->render($this->documentHtml(), $this->getOptions(), $this->file, $outputFile, $this->strict);
        $this->warnings = $result->diagnostics;

        if ($this->showWarnings) {
            $actionable = array_values(array_filter($this->warnings, fn (Diagnostic $d) => ! $d->isEngineNoise()));
            if ($actionable !== []) {
                throw RenderException::fromWarnings($actionable);
            }
        }

        return $result;
    }

    private function response(string $filename, string $disposition): Response
    {
        $filename = str_replace(['/', '\\'], '-', $filename);
        $fallback = str_replace('%', '-', Str::ascii($filename));

        return new Response($this->output(), 200, [
            'Content-Type' => 'application/pdf',
            'Content-Disposition' => HeaderUtils::makeDisposition($disposition, $filename, $fallback),
        ]);
    }
}
