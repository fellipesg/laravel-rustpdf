<?php

namespace RustPdf\Tests;

use Orchestra\Testbench\TestCase as Orchestra;
use RustPdf\RustPdfServiceProvider;

abstract class TestCase extends Orchestra
{
    protected string $fakeLog;

    protected function setUp(): void
    {
        $this->fakeLog = tempnam(sys_get_temp_dir(), 'rustpdf-fake-');
        // Symfony Process passes on only the getenv() entries that are also in $_SERVER.
        putenv("RUSTPDF_FAKE_LOG={$this->fakeLog}");
        $_SERVER['RUSTPDF_FAKE_LOG'] = $this->fakeLog;

        parent::setUp();
    }

    protected function tearDown(): void
    {
        @unlink($this->fakeLog);
        putenv('RUSTPDF_FAKE_LOG');
        unset($_SERVER['RUSTPDF_FAKE_LOG']);

        parent::tearDown();
    }

    protected function getPackageProviders($app): array
    {
        return array_values(array_filter([
            RustPdfServiceProvider::class,
            // A dev dependency: rustpdf:try and rustpdf:snapshot --from=dompdf use it.
            class_exists(\Barryvdh\DomPDF\ServiceProvider::class) ? \Barryvdh\DomPDF\ServiceProvider::class : null,
        ]));
    }

    protected function getPackageAliases($app): array
    {
        return ['Pdf' => \RustPdf\Facades\Pdf::class];
    }

    protected function defineEnvironment($app): void
    {
        $app['config']->set('rustpdf.binary', static::binary());
        $app['config']->set('view.paths', [__DIR__.'/fixtures/views']);
    }

    protected static function binary(): string
    {
        return __DIR__.'/fixtures/fake-htmlpdf';
    }

    /**
     * What the fake binary received on its last run.
     *
     * @return array{args: list<string>, html: string, options: array<string, mixed>}
     */
    protected function lastCall(): array
    {
        return json_decode(file_get_contents($this->fakeLog), true);
    }
}
