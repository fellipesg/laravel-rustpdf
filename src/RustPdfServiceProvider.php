<?php

namespace RustPdf;

use Illuminate\Contracts\Foundation\Application;
use Illuminate\Support\ServiceProvider;
use RustPdf\Console\InstallBinaryCommand;
use RustPdf\Console\SnapshotCommand;
use RustPdf\Console\TryCommand;

class RustPdfServiceProvider extends ServiceProvider
{
    public function register(): void
    {
        $this->mergeConfigFrom(__DIR__.'/../config/rustpdf.php', 'rustpdf');

        $this->app->singleton(Renderer::class, function (Application $app) {
            $config = $app['config']['rustpdf'];
            $timeout = $config['timeout'] ?? null;

            return new Renderer(
                $config['binary'] ?? null,
                $timeout === null || $timeout === '' ? null : (float) $timeout,
            );
        });

        // A new document per resolution, like laravel-dompdf's 'dompdf.wrapper'.
        $this->app->bind(PDF::class, function (Application $app) {
            $config = $app['config']['rustpdf'];

            return new PDF(
                $app->make(Renderer::class),
                $app['view'],
                $app['files'],
                $app->bound('filesystem') ? $app['filesystem'] : null,
                $config['options'] ?? [],
                $config['public_path'] ?? $app->publicPath(),
                (bool) ($config['show_warnings'] ?? false),
                (bool) ($config['strict'] ?? false),
                array_values(array_unique(array_filter([
                    (string) $app['config']->get('app.url'),
                    $app['url']->to('/'),
                    $app['url']->asset(''),
                ]))),
            );
        });
        $this->app->alias(PDF::class, 'rustpdf');
    }

    public function boot(): void
    {
        if ($this->app->runningInConsole()) {
            $this->publishes([
                __DIR__.'/../config/rustpdf.php' => $this->app->configPath('rustpdf.php'),
            ], 'rustpdf-config');

            $this->commands([
                InstallBinaryCommand::class,
                TryCommand::class,
                SnapshotCommand::class,
            ]);
        }
    }

    /**
     * @return list<string>
     */
    public function provides(): array
    {
        return [Renderer::class, PDF::class, 'rustpdf'];
    }
}
