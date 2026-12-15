<?php

namespace App\Bench;

use Barryvdh\DomPDF\Facade\Pdf as DompdfPdf;
use Barryvdh\Snappy\Facades\SnappyPdf;
use Composer\InstalledVersions;
use RustPdf\Facades\Pdf as RustPdf;
use Spatie\Browsershot\Browsershot;
use Spatie\LaravelPdf\Facades\Pdf as SpatiePdf;

/**
 * One adapter per package: the code a Laravel developer would write, through the package's facade or builder.
 *
 * Paper is A4 everywhere. Margins: a document that declares `@page { margin }` (all the public fixtures do) keeps it where the package honours @page (dompdf, rustpdf, Chrome via preferCSSPageSize);
 * wkhtmltopdf cannot, so it receives the same margin through its own options. A document without @page margin gets
 * 10 mm on every package, through each package's own mechanism.
 */
final class Renderers
{
    public const LABELS = [
        'dompdf' => 'barryvdh/laravel-dompdf',
        'snappy' => 'barryvdh/laravel-snappy (wkhtmltopdf)',
        'browsershot' => 'spatie/browsershot (Chromium)',
        'spatie' => 'spatie/laravel-pdf (Browsershot driver)',
        'rustpdf' => 'rustpdf/laravel-rustpdf',
    ];

    /** The exact calls, as recorded in the results (kept next to the code that runs them). */
    public const OPTIONS = [
        'dompdf' => "Pdf::loadHTML(\$html)->setBasePath(\$dir)->setOption(['chroot' => \$dir])->setPaper('a4')->output()   [margins: the document's @page; a document without one gets '@page { margin: 10mm }' prepended]. Defaults otherwise (enable_remote=false, font subsetting on, html5 parser on).",
        'snappy' => "SnappyPdf::loadFile(\$path)->setPaper('a4')->setOption('enable-local-file-access', true)->setOption('encoding', 'UTF-8')->setOption('margin-top|right|bottom|left', '<mm>mm')->output()   [margin: the document's @page margin, else 10mm; wkhtmltopdf has no @page margin support]. Snappy defaults otherwise (config/snappy.php: binary /usr/local/bin/wkhtmltopdf, no timeout).",
        'browsershot' => "Browsershot::html(\$htmlWithBaseHref)->setChromePath('/usr/bin/chromium')->noSandbox()->allowLocalFileAccess()->addChromiumArguments(['disable-dev-shm-usage'])->timeout(900)->format('A4')->showBackground() + (document has @page margin ? setOption('preferCSSPageSize', true) : margins(10,10,10,10,'mm'))->pdf()   [html(): relative assets need a <base href=\"file://dir/\"> injected, file:// URLs are refused by Browsershot]. Node 20, puppeteer 24, one Node+Chromium launch per call.",
        'spatie' => "SpatiePdf::html(\$htmlWithBaseHref)->format('a4') + (no @page margin ? margins(10,10,10,10) : nothing)->withBrowsershot(fn (\$b) => \$b->setChromePath('/usr/bin/chromium')->noSandbox()->allowLocalFileAccess()->addChromiumArguments(['disable-dev-shm-usage'])->timeout(900) + (@page margin ? setOption('preferCSSPageSize', true) : ()))->base64()   [default 'browsershot' driver, which adds showBackground()].",
        'rustpdf-batch' => "Pdf::batch()->setPaper('a4')->jobs(4)->addFile(\$path, \$out, [], \$i) x100 ->run()   [bulk scenario only: one htmlpdf batch process, 4 workers].",
        'rustpdf' => "Pdf::loadHTML(\$html)->setBasePath(\$dir)->setPaper('a4') + (no @page margin ? setOption('margin', 10) : nothing)->output()   [margins: the document's @page; RUSTPDF_TIMEOUT=900, binary htmlpdf static musl].",
    ];

    public static function render(string $pkg, string $path): string
    {
        $html = file_get_contents($path);
        $dir = dirname($path);
        $margin = Doc::pageMargin($html, $dir);
        $mm = Doc::DEFAULT_MARGIN_MM;

        switch ($pkg) {
            case 'dompdf':
                if ($margin === null) {
                    $html = '<style>@page { margin: ' . $mm . 'mm }</style>' . $html;
                }
                return DompdfPdf::loadHTML($html)
                    ->setBasePath($dir)
                    ->setOption(['chroot' => $dir])
                    ->setPaper('a4')
                    ->output();

            case 'snappy':
                [$t, $r, $b, $l] = $margin ?? [$mm, $mm, $mm, $mm];
                return SnappyPdf::loadFile($path)
                    ->setPaper('a4')
                    ->setOption('enable-local-file-access', true)
                    ->setOption('encoding', 'UTF-8')
                    ->setOption('margin-top', $t . 'mm')
                    ->setOption('margin-right', $r . 'mm')
                    ->setOption('margin-bottom', $b . 'mm')
                    ->setOption('margin-left', $l . 'mm')
                    ->output();

            case 'browsershot':
                $shot = Browsershot::html(self::withBase($html, $dir))
                    ->setChromePath('/usr/bin/chromium')
                    ->noSandbox()
                    ->allowLocalFileAccess()
                    ->addChromiumArguments(['disable-dev-shm-usage'])
                    ->timeout(900)
                    ->format('A4')
                    ->showBackground();
                $margin === null ? $shot->margins($mm, $mm, $mm, $mm, 'mm') : $shot->setOption('preferCSSPageSize', true);
                return $shot->pdf();

            case 'spatie':
                $pdf = SpatiePdf::html(self::withBase($html, $dir))->format('a4');
                if ($margin === null) {
                    $pdf->margins($mm, $mm, $mm, $mm);   // laravel-pdf margins are mm by default
                }
                $pdf->withBrowsershot(function (Browsershot $b) use ($margin) {
                    $b->setChromePath('/usr/bin/chromium')->noSandbox()->allowLocalFileAccess()->addChromiumArguments(['disable-dev-shm-usage'])->timeout(900);
                    if ($margin !== null) {
                        $b->setOption('preferCSSPageSize', true);
                    }
                });
                return base64_decode($pdf->base64());

            case 'rustpdf':
                $pdf = RustPdf::loadHTML($html)->setBasePath($dir)->setPaper('a4');
                if ($margin === null) {
                    $pdf->setOption('margin', $mm);
                }
                return $pdf->output();
        }
        throw new \InvalidArgumentException("unknown package $pkg");
    }

    /**
     * laravel-rustpdf's batch API: $n copies of one document, one `htmlpdf batch` process, $jobs worker processes.
     *
     * @param  array<int, string>  $outputs
     */
    public static function renderBatch(string $path, array $outputs, int $jobs): int
    {
        $batch = RustPdf::batch()->setPaper('a4')->jobs($jobs);
        foreach ($outputs as $i => $out) {
            $batch->addFile($path, $out, [], $i);
        }
        $result = $batch->run();
        $result->throwIfFailed();
        return count($result->successful());
    }

    private static function withBase(string $html, string $dir): string
    {
        $base = '<base href="file://' . rtrim($dir, '/') . '/">';
        $n = 0;
        $out = preg_replace('/<head[^>]*>/i', '$0' . $base, $html, 1, $n);
        return $n ? $out : $base . $html;
    }

    /** @return array<string, mixed> */
    public static function environment(): array
    {
        $v = fn (string $p) => InstalledVersions::isInstalled($p) ? InstalledVersions::getPrettyVersion($p) : null;
        $sh = fn (string $c) => trim((string) shell_exec($c . ' 2>/dev/null'));
        return [
            'packages' => [
                'laravel/framework' => $v('laravel/framework'),
                'barryvdh/laravel-dompdf' => $v('barryvdh/laravel-dompdf') . ' (dompdf/dompdf ' . $v('dompdf/dompdf') . ')',
                'barryvdh/laravel-snappy' => $v('barryvdh/laravel-snappy') . ' (knplabs/knp-snappy ' . $v('knplabs/knp-snappy') . ')',
                'spatie/browsershot' => $v('spatie/browsershot'),
                'spatie/laravel-pdf' => $v('spatie/laravel-pdf'),
                'rustpdf/laravel-rustpdf' => 'path repository @ ' . ($v('rustpdf/laravel-rustpdf') ?? '?'),
            ],
            'runtime' => [
                'php' => PHP_VERSION . ' (memory_limit=' . ini_get('memory_limit') . ', opcache.cli off)',
                'node' => $sh('node -v'),
                'puppeteer' => $sh('npm ls -g puppeteer --depth=0 | grep puppeteer'),
                'chromium' => $sh('chromium --version'),
                'wkhtmltopdf' => $sh('wkhtmltopdf --version'),
                'htmlpdf' => str_replace("\n", ' / ', $sh('/opt/htmlpdf/htmlpdf-linux-$(uname -m) --version')),
                'kernel' => $sh('uname -sr') . ' ' . $sh('uname -m'),
            ],
            'options' => self::OPTIONS,
            'labels' => self::LABELS,
        ];
    }
}
