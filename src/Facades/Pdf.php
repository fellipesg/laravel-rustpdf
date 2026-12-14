<?php

namespace RustPdf\Facades;

use Illuminate\Support\Facades\Facade;

/**
 * @method static \RustPdf\PDF loadView(string $view, array $data = [], array $mergeData = [], ?string $encoding = null)
 * @method static \RustPdf\PDF loadHTML(string $string, ?string $encoding = null)
 * @method static \RustPdf\PDF loadFile(string $file)
 * @method static \RustPdf\PDF setPaper(string|array $paper, string $orientation = 'portrait')
 * @method static \RustPdf\PDF setOption(array|string $attribute, mixed $value = null)
 * @method static \RustPdf\PDF setOptions(array $options, bool $mergeWithDefaults = false)
 * @method static \RustPdf\PDF setWarnings(bool $warnings)
 * @method static \RustPdf\PDF setStrict(bool $strict = true)
 * @method static \RustPdf\PDF setBasePath(string $path)
 * @method static \RustPdf\PDF addInfo(array $info)
 * @method static \RustPdf\Batch batch(array $items = [])
 *
 * @see \RustPdf\PDF
 */
class Pdf extends Facade
{
    protected static function getFacadeAccessor(): string
    {
        return 'rustpdf';
    }

    /**
     * Every call starts a new document, as with laravel-dompdf's facade.
     */
    public static function __callStatic($method, $args)
    {
        return static::$app->make('rustpdf')->$method(...$args);
    }
}
