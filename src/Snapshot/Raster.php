<?php

namespace RustPdf\Snapshot;

use RustPdf\Exceptions\SnapshotException;

/**
 * Pages as pixels, for visual snapshots. `pdftoppm -r 72` writes a PPM, which is read here in pure PHP; baselines
 * are stored as PNG written and read by the small codec below (zlib only, 8-bit RGB, non-interlaced, filter 0),
 * so neither GD nor Imagick is needed. Images are `array{width: int, height: int, rgb: string}`.
 */
class Raster
{
    /** A channel must differ by more than this (of 255) for a pixel to count as different. */
    public const CHANNEL_THRESHOLD = 16;

    private const PNG_SIGNATURE = "\x89PNG\r\n\x1a\n";

    public function __construct(private readonly Poppler $poppler = new Poppler) {}

    /**
     * @return array{width: int, height: int, rgb: string}
     */
    public function render(string $pdfPath, int $page): array
    {
        $prefix = tempnam(sys_get_temp_dir(), 'rustpdf-ppm-');
        $file = $prefix.'.ppm';

        try {
            $this->poppler->run('pdftoppm', ['-r', '72', '-f', (string) $page, '-l', (string) $page, '-singlefile', $pdfPath, $prefix]);

            return self::readPpm((string) file_get_contents($file));
        } finally {
            @unlink($prefix);
            @unlink($file);
        }
    }

    /**
     * @return array{width: int, height: int, rgb: string}
     */
    public static function readPpm(string $bytes): array
    {
        if (! preg_match('/\AP6\s+(?:#[^\n]*\n\s*)*(\d+)\s+(?:#[^\n]*\n\s*)*(\d+)\s+(?:#[^\n]*\n\s*)*255\s/', $bytes, $m)) {
            throw SnapshotException::unreadable('not an 8-bit binary PPM');
        }

        [$width, $height] = [(int) $m[1], (int) $m[2]];
        $rgb = substr($bytes, strlen($m[0]), $width * $height * 3);
        if (strlen($rgb) !== $width * $height * 3) {
            throw SnapshotException::unreadable('the PPM is truncated');
        }

        return ['width' => $width, 'height' => $height, 'rgb' => $rgb];
    }

    /**
     * @param  array{width: int, height: int, rgb: string}  $image
     */
    public static function writePng(array $image): string
    {
        $stride = $image['width'] * 3;
        $raw = '';
        for ($y = 0; $y < $image['height']; $y++) {
            $raw .= "\0".substr($image['rgb'], $y * $stride, $stride);
        }

        return self::PNG_SIGNATURE
            .self::chunk('IHDR', pack('NNCCCCC', $image['width'], $image['height'], 8, 2, 0, 0, 0))
            .self::chunk('IDAT', (string) gzcompress($raw, 9))
            .self::chunk('IEND', '');
    }

    /**
     * @return array{width: int, height: int, rgb: string}
     */
    public static function readPng(string $bytes): array
    {
        if (! str_starts_with($bytes, self::PNG_SIGNATURE)) {
            throw SnapshotException::unreadable('not a PNG');
        }

        $header = null;
        $data = '';
        for ($offset = 8; $offset + 12 <= strlen($bytes);) {
            $length = unpack('N', $bytes, $offset)[1];
            $type = substr($bytes, $offset + 4, 4);
            $body = substr($bytes, $offset + 8, $length);
            if (strlen($body) !== $length || unpack('N', $bytes, $offset + 8 + $length)[1] !== crc32($type.$body)) {
                throw SnapshotException::unreadable('the PNG is corrupt');
            }
            $offset += 12 + $length;

            if ($type === 'IHDR') {
                $header = unpack('Nwidth/Nheight/Cdepth/Ccolor/Ccompression/Cfilter/Cinterlace', $body);
            } elseif ($type === 'IDAT') {
                $data .= $body;
            } elseif ($type === 'IEND') {
                break;
            }
        }

        if ($header === null || $header['depth'] !== 8 || $header['color'] !== 2 || $header['interlace'] !== 0) {
            throw SnapshotException::unreadable('only 8-bit RGB non-interlaced PNGs are supported');
        }

        $raw = @gzuncompress($data);
        $stride = $header['width'] * 3;
        if ($raw === false || strlen($raw) !== ($stride + 1) * $header['height']) {
            throw SnapshotException::unreadable('the PNG pixel data is corrupt');
        }

        $rgb = '';
        for ($y = 0; $y < $header['height']; $y++) {
            if ($raw[$y * ($stride + 1)] !== "\0") {
                throw SnapshotException::unreadable('only PNGs written by this package (filter 0) are supported');
            }
            $rgb .= substr($raw, $y * ($stride + 1) + 1, $stride);
        }

        return ['width' => $header['width'], 'height' => $header['height'], 'rgb' => $rgb];
    }

    /**
     * How much two images of the same size differ: the share of pixels where any channel differs by more than
     * CHANNEL_THRESHOLD, and the RMSE over all channels (0..1).
     *
     * @param  array{width: int, height: int, rgb: string}  $a
     * @param  array{width: int, height: int, rgb: string}  $b
     * @return array{pixel_share: float, rmse: float}
     */
    public static function compare(array $a, array $b): array
    {
        if ($a['width'] !== $b['width'] || $a['height'] !== $b['height']) {
            throw new \InvalidArgumentException('Images of different sizes cannot be compared.');
        }

        $stride = $a['width'] * 3;
        $differing = 0.0;
        $squares = 0.0;

        for ($y = 0; $y < $a['height']; $y++) {
            $rowA = substr($a['rgb'], $y * $stride, $stride);
            $rowB = substr($b['rgb'], $y * $stride, $stride);
            if ($rowA === $rowB) {
                continue;
            }

            $va = unpack('C*', $rowA);
            $vb = unpack('C*', $rowB);
            for ($i = 1; $i <= $stride; $i += 3) {
                $dr = abs($va[$i] - $vb[$i]);
                $dg = abs($va[$i + 1] - $vb[$i + 1]);
                $db = abs($va[$i + 2] - $vb[$i + 2]);
                $squares += $dr * $dr + $dg * $dg + $db * $db;
                if (max($dr, $dg, $db) > self::CHANNEL_THRESHOLD) {
                    $differing++;
                }
            }
        }

        $pixels = max(1, $a['width'] * $a['height']);

        return ['pixel_share' => $differing / $pixels, 'rmse' => sqrt($squares / ($pixels * 3)) / 255.0];
    }

    /**
     * The current page with the differing pixels in red, the rest faded.
     *
     * @param  array{width: int, height: int, rgb: string}  $baseline
     * @param  array{width: int, height: int, rgb: string}  $current
     * @return array{width: int, height: int, rgb: string}
     */
    public static function diffImage(array $baseline, array $current): array
    {
        $out = '';
        for ($p = 0, $n = $current['width'] * $current['height']; $p < $n; $p++) {
            $o = $p * 3;
            $r = ord($current['rgb'][$o]);
            $g = ord($current['rgb'][$o + 1]);
            $b = ord($current['rgb'][$o + 2]);

            $differs = abs($r - ord($baseline['rgb'][$o])) > self::CHANNEL_THRESHOLD
                || abs($g - ord($baseline['rgb'][$o + 1])) > self::CHANNEL_THRESHOLD
                || abs($b - ord($baseline['rgb'][$o + 2])) > self::CHANNEL_THRESHOLD;

            if ($differs) {
                $out .= "\xFF\x00\x00";
            } else {
                $gray = (int) (255 - (255 - ($r + $g + $b) / 3) * 0.3);
                $out .= chr($gray).chr($gray).chr($gray);
            }
        }

        return ['width' => $current['width'], 'height' => $current['height'], 'rgb' => $out];
    }

    private static function chunk(string $type, string $body): string
    {
        return pack('N', strlen($body)).$type.$body.pack('N', crc32($type.$body));
    }
}
