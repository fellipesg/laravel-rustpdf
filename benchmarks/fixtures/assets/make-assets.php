<?php
// Deterministic generator for the two small raster assets (run inside the benchmark image).
// php fixtures/assets/make-assets.php
$dir = __DIR__;

// logo.png: 480x160 transparent-free PNG, flat shapes + text.
$im = imagecreatetruecolor(480, 160);
$bg = imagecolorallocate($im, 255, 255, 255);
$navy = imagecolorallocate($im, 20, 52, 98);
$orange = imagecolorallocate($im, 240, 120, 30);
$white = imagecolorallocate($im, 255, 255, 255);
imagefill($im, 0, 0, $bg);
imagefilledrectangle($im, 0, 0, 160, 160, $navy);
imagefilledellipse($im, 80, 80, 100, 100, $orange);
imagefilledrectangle($im, 60, 60, 100, 100, $white);
imagefilledrectangle($im, 180, 30, 460, 60, $navy);
imagefilledrectangle($im, 180, 80, 400, 100, $orange);
imagefilledrectangle($im, 180, 118, 340, 132, $navy);
imagepng($im, "$dir/logo.png", 9);

// photo.jpg: 640x400 smooth gradient with shapes (JPEG-friendly).
$im = imagecreatetruecolor(640, 400);
for ($y = 0; $y < 400; $y++) {
    $c = imagecolorallocate($im, 30 + (int) ($y * 0.2), 90 + (int) ($y * 0.3), 200 - (int) ($y * 0.35));
    imageline($im, 0, $y, 639, $y, $c);
}
$sun = imagecolorallocate($im, 255, 214, 80);
$hill = imagecolorallocate($im, 34, 120, 70);
$hill2 = imagecolorallocate($im, 20, 84, 50);
imagefilledellipse($im, 500, 90, 90, 90, $sun);
imagefilledellipse($im, 180, 470, 700, 330, $hill);
imagefilledellipse($im, 520, 500, 600, 330, $hill2);
imagejpeg($im, "$dir/photo.jpg", 85);
echo "ok\n";
