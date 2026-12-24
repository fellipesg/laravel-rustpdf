<?php

namespace RustPdf\Tests\Unit\Snapshot;

use PHPUnit\Framework\TestCase;
use RustPdf\Exceptions\SnapshotException;
use RustPdf\Snapshot\Raster;

class RasterTest extends TestCase
{
    /**
     * @return array{width: int, height: int, rgb: string}
     */
    private function image(int $width, int $height, callable $pixel): array
    {
        $rgb = '';
        for ($y = 0; $y < $height; $y++) {
            for ($x = 0; $x < $width; $x++) {
                $rgb .= implode('', array_map('chr', $pixel($x, $y)));
            }
        }

        return ['width' => $width, 'height' => $height, 'rgb' => $rgb];
    }

    public function test_png_write_and_read_round_trip(): void
    {
        $image = $this->image(7, 5, fn ($x, $y) => [$x * 30, $y * 50, ($x + $y) * 10]);

        $png = Raster::writePng($image);

        $this->assertStringStartsWith("\x89PNG\r\n\x1a\n", $png);
        $this->assertSame($image, Raster::readPng($png));
    }

    public function test_a_corrupt_png_is_refused(): void
    {
        $png = Raster::writePng($this->image(2, 2, fn () => [1, 2, 3]));

        $this->expectException(SnapshotException::class);

        Raster::readPng(substr($png, 0, -20).str_repeat('x', 20));
    }

    public function test_ppm_is_read(): void
    {
        $ppm = "P6\n# comment\n2 1\n255\n".chr(1).chr(2).chr(3).chr(4).chr(5).chr(6);

        $this->assertSame(['width' => 2, 'height' => 1, 'rgb' => "\x01\x02\x03\x04\x05\x06"], Raster::readPpm($ppm));
    }

    public function test_a_truncated_ppm_is_refused(): void
    {
        $this->expectException(SnapshotException::class);

        Raster::readPpm("P6\n2 2\n255\nabc");
    }

    public function test_identical_images_do_not_differ(): void
    {
        $image = $this->image(4, 4, fn ($x, $y) => [$x, $y, 9]);

        $this->assertSame(['pixel_share' => 0.0, 'rmse' => 0.0], Raster::compare($image, $image));
    }

    public function test_pixel_share_counts_pixels_where_any_channel_differs_by_more_than_16(): void
    {
        $white = $this->image(4, 4, fn () => [255, 255, 255]);
        // One pixel off by 17 in one channel (counts), one off by 16 (does not).
        $changed = $this->image(4, 4, fn ($x, $y) => match (true) {
            $x === 0 && $y === 0 => [255, 238, 255],
            $x === 1 && $y === 0 => [239, 255, 255],
            default => [255, 255, 255],
        });

        $this->assertSame(1 / 16, Raster::compare($white, $changed)['pixel_share']);
    }

    public function test_rmse_is_over_all_channels_scaled_to_0_1(): void
    {
        $black = $this->image(2, 2, fn () => [0, 0, 0]);
        $white = $this->image(2, 2, fn () => [255, 255, 255]);
        $half = $this->image(2, 2, fn ($x) => $x === 0 ? [255, 255, 255] : [0, 0, 0]);

        $this->assertEqualsWithDelta(1.0, Raster::compare($black, $white)['rmse'], 1e-12);
        $this->assertEqualsWithDelta(sqrt(0.5), Raster::compare($black, $half)['rmse'], 1e-12);
        $this->assertSame(1.0, Raster::compare($black, $white)['pixel_share']);
    }

    public function test_images_of_different_sizes_cannot_be_compared(): void
    {
        $this->expectException(\InvalidArgumentException::class);

        Raster::compare($this->image(2, 2, fn () => [0, 0, 0]), $this->image(3, 2, fn () => [0, 0, 0]));
    }

    public function test_the_diff_image_marks_differing_pixels_red(): void
    {
        $a = $this->image(2, 1, fn () => [255, 255, 255]);
        $b = $this->image(2, 1, fn ($x) => $x === 0 ? [0, 0, 0] : [255, 255, 255]);

        $diff = Raster::diffImage($a, $b);

        $this->assertSame("\xFF\x00\x00", substr($diff['rgb'], 0, 3));
        $this->assertSame("\xFF\xFF\xFF", substr($diff['rgb'], 3, 3));
    }
}
