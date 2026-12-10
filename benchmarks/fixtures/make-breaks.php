<?php
/**
 * Writes fixtures/breaks.html (committed): a document whose only job is page-break behaviour.
 * Every block is a fixed pixel height, so where a break falls does not depend on font metrics.
 * Markers like [[CARD-A-TOP]] are what checks/breaks.json looks for in each page's text.
 *
 *   php fixtures/make-breaks.php
 *
 * Page budget (A4, 15mm margins = 267mm = ~1009px of content height per page):
 *   p1  intro                      p2  break-before: page          p3  page-break-before: always + break-after: page
 *   p4  after break-after          p5  dompdf idiom, then a card that would straddle   p6  card (break-inside: avoid) + heading (break-after: avoid) at the bottom
 *   p7  the heading's body         p8-10 70-row table, thead repeats                     p11-13 tall rows (5 per page) (tr break-inside: avoid)
 *   p14 orphans spacer             p15 orphans paragraph           p16 widows spacer + paragraph start    p17 widows rest + end
 */
declare(strict_types=1);

$line = static fn (string $m, string $text = '') => "<div class=\"line\">$m $text</div>\n";
$h = '';
$h .= <<<'HTML'
<!DOCTYPE html>
<html lang="pt-BR">
<head>
<meta charset="utf-8">
<title>Quebras de página</title>
<style>
  @page { size: A4; margin: 15mm; }
  body { font-family: "DejaVu Sans", sans-serif; font-size: 14px; line-height: 20px; color: #222; margin: 0; }
  h1, h2 { margin: 0; line-height: 40px; height: 40px; font-size: 20px; }
  .line { height: 20px; }
  .box { background: #eef3fa; border: 1px solid #b9c7dd; box-sizing: border-box; }
  .card { background: #fff6e6; border: 2px solid #f0781e; box-sizing: border-box; height: 400px; padding: 10px; }
  .card > div { height: 76px; }
  .spacer { background: repeating-linear-gradient(45deg, #f4f4f4, #f4f4f4 10px, #e8e8e8 10px, #e8e8e8 20px); box-sizing: border-box; }
  table { width: 100%; border-collapse: separate; border-spacing: 0; }
  thead th { background: #143462; color: #fff; text-align: left; height: 40px; padding: 0 8px; }
  .long td { height: 34px; padding: 0 8px; background: #fff; }
  .long tr.alt td { background: #f3f6fa; }
  .tall td { height: 190px; padding: 10px; vertical-align: top; background: #fff; box-sizing: border-box; }
  .tall tr.alt td { background: #f3f6fa; }
  .tall tr { break-inside: avoid; page-break-inside: avoid; }
  .orph { orphans: 3; widows: 3; }
</style>
</head>
<body>

HTML;

// p1
$h .= "<h1>[[P1-TOP]] Quebras de página</h1>\n<div class=\"box\" style=\"height:120px\">{$line('[[P1-INTRO]]', 'Documento de teste: cada bloco tem altura fixa.')}</div>\n";
// p2: break-before: page
$h .= "<div style=\"break-before: page\"><h2>[[BEFORE-PAGE]] break-before: page</h2><div class=\"box\" style=\"height:80px\">{$line('[[BEFORE-PAGE-BODY]]')}</div></div>\n";
// p3: page-break-before: always, then a block with break-after: page
$h .= "<div style=\"page-break-before: always\"><h2>[[BEFORE-ALWAYS]] page-break-before: always</h2></div>\n";
$h .= "<div style=\"break-after: page\"><h2>[[AFTER-PAGE]] break-after: page</h2><div class=\"box\" style=\"height:80px\"></div></div>\n";
// p4: first thing after break-after, then the dompdf idiom
$h .= "<div><h2>[[AFTER-NEXT]] first block after break-after</h2></div>\n";
$h .= "<div style=\"page-break-after: always\"></div>\n";
// p5: after the idiom; a spacer leaves ~350px, too little for the card
$h .= "<h2>[[IDIOM-NEXT]] first block after the dompdf idiom</h2>\n";
$h .= "<div class=\"spacer\" style=\"height:600px\">{$line('[[CARD-SPACER]]', 'enchimento')}</div>\n";
// p6: the card does not fit on p5 and must move whole
$h .= "<div class=\"card\" style=\"break-inside: avoid; page-break-inside: avoid\">\n";
$h .= "<div>{$line('[[CARD-A-TOP]]', 'cartão que não pode ser cortado')}</div>\n<div></div>\n<div>{$line('[[CARD-A-MID]]')}</div>\n<div></div>\n<div>{$line('[[CARD-A-END]]')}</div>\n</div>\n";
// heading at the bottom of p6 (break-after: avoid), only 39px remain, too little for the first 3 lines of its paragraph
$h .= "<div class=\"spacer\" style=\"height:530px\">{$line('[[HEAD-SPACER]]', 'enchimento')}</div>\n";
$h .= "<h2 style=\"break-after: avoid; page-break-after: avoid\">[[HEAD-AVOID]] título que não fica sozinho</h2>\n";
// p7: the body of the heading
$h .= "<p class=\"orph\" style=\"margin:0\">\n[[HEAD-AVOID-BODY]] texto que acompanha o título<br>\n";
for ($i = 2; $i <= 8; $i++) {
    $h .= "linha $i do texto<br>\n";
}
$h .= "</p>\n";

// p8-10: long table with a repeating header (Chrome repeats thead on every page)
$h .= "<div style=\"break-before: page\"></div>\n<table class=\"long\">\n<thead><tr><th>[[THEAD]] Item</th><th>Descrição</th><th>Valor</th></tr></thead>\n<tbody>\n";
for ($i = 1; $i <= 70; $i++) {
    $n = str_pad((string) $i, 3, '0', STR_PAD_LEFT);
    $h .= sprintf("<tr%s><td>[[LROW-%s]]</td><td>Peça número %s</td><td>R\$ %s,00</td></tr>\n", $i % 2 ? '' : ' class="alt"', $n, $n, 10 + $i);
}
$h .= "</tbody>\n</table>\n";

// p11-13: tall rows that must not be split
$h .= "<div style=\"break-before: page\"></div>\n<table class=\"tall\">\n<tbody>\n";
for ($i = 1; $i <= 14; $i++) {
    $n = str_pad((string) $i, 2, '0', STR_PAD_LEFT);
    $h .= sprintf("<tr%s><td>[[TROW-%s-L1]] linha 1<br><br><br>[[TROW-%s-L2]] linha 2<br><br><br>[[TROW-%s-L3]] linha 3</td></tr>\n", $i % 2 ? '' : ' class="alt"', $n, $n, $n);
}
$h .= "</tbody>\n</table>\n";

// p14-15: orphans. 49px remain after the spacer: two lines fit, orphans: 3 forbids leaving two.
$h .= "<div style=\"break-before: page\"></div>\n<div class=\"spacer\" style=\"height:960px\">{$line('[[ORPH-SPACER]]', 'enchimento')}</div>\n";
$h .= "<p class=\"orph\" style=\"margin:0\">\n";
for ($i = 1; $i <= 12; $i++) {
    $h .= sprintf("[[ORPH-L%02d]] linha do parágrafo<br>\n", $i);
}
$h .= "</p>\n";

// p16-17: widows. 225px remain: eleven lines fit, widows: 3 forbids leaving one.
$h .= "<div style=\"break-before: page\"></div>\n<div class=\"spacer\" style=\"height:784px\">{$line('[[WID-SPACER]]', 'enchimento')}</div>\n";
$h .= "<p class=\"orph\" style=\"margin:0\">\n";
for ($i = 1; $i <= 12; $i++) {
    $h .= sprintf("[[WID-L%02d]] linha do parágrafo<br>\n", $i);
}
$h .= "</p>\n<div class=\"box\" style=\"height:60px\">{$line('[[END]]', 'fim do documento')}</div>\n</body>\n</html>\n";

file_put_contents(__DIR__ . '/breaks.html', $h);
echo 'breaks.html written (' . strlen($h) . " bytes)\n";
