<?php
/**
 * Deterministic generator for the large fixtures. Output is gitignored.
 *
 *   php generate.php [output-dir]     (default: the directory of this file)
 *
 * Produces: report-50-fixed.html, report-50-gcpm.html, table-20k.html
 */
declare(strict_types=1);

$out = $argv[1] ?? __DIR__;
const CHAPTERS = 25;
const TABLE_ROWS = 20000;

// ---- Deterministic Portuguese text -----------------------------------------------------------
$sentences = [
    'A manutenção preventiva reduz o tempo de parada e prolonga a vida útil dos equipamentos.',
    'Todos os veículos da frota passaram por inspeção completa de freios, suspensão e direção.',
    'O consumo médio de combustível caiu 4,3% em relação ao trimestre anterior, segundo a telemetria.',
    'Foram substituídos filtros de óleo, de ar e de combustível conforme o plano de revisão de 40.000 km.',
    'A equipe de São Paulo concluiu as ordens de serviço dentro do prazo acordado em contrato.',
    'Recomenda-se a troca imediata das pastilhas de freio nos veículos que ultrapassaram o limite de desgaste.',
    'O relatório de conformidade ambiental foi enviado à Companhia Ambiental do Estado sem pendências.',
    'Os indicadores de disponibilidade da frota permaneceram acima da meta de 95% durante todo o período.',
    'A programação de treinamentos inclui direção defensiva, primeiros socorros e manuseio de cargas perigosas.',
    'Houve atraso na entrega de peças importadas, o que impactou três ordens corretivas na regional Sul.',
    'A auditoria identificou oportunidades de melhoria no controle de estoque e na rastreabilidade de lotes.',
    'Conceição, Açucena e João acompanharam a instalação dos novos sensores de pressão dos pneus.',
];
function paragraph(int $seed, int $n = 5): string
{
    global $sentences;
    $s = [];
    for ($i = 0; $i < $n; $i++) {
        $s[] = $sentences[($seed * 7 + $i * 5 + intdiv($i, 3)) % count($sentences)];
    }
    return implode(' ', $s);
}

// ---- Report body shared by both report fixtures -----------------------------------------------
function reportBody(): string
{
    $html = '';
    for ($c = 1; $c <= CHAPTERS; $c++) {
        $html .= "<h1 class=\"chapter\">Capítulo {$c} – Indicadores operacionais</h1>\n";
        for ($s = 1; $s <= 3; $s++) {
            $html .= "<h2>{$c}.{$s} Resultados da regional " . ['Norte', 'Sul', 'Leste', 'Oeste', 'Centro'][($c + $s) % 5] . "</h2>\n";
            $html .= '<p>' . paragraph($c * 10 + $s, 7) . "</p>\n";
            $html .= '<p>' . paragraph($c * 10 + $s + 3, 6) . "</p>\n";
            if ($s === 2) {
                $html .= "<table class=\"data\"><thead><tr><th>Veículo</th><th>Serviço</th><th>Km</th><th>Custo (R\$)</th></tr></thead><tbody>\n";
                for ($r = 1; $r <= 8; $r++) {
                    $alt = $r % 2 === 0 ? ' class="alt"' : '';
                    $km = 10000 + ($c * 997 + $r * 1311) % 90000;
                    $cost = number_format(120 + ($c * 53 + $r * 71) % 2400 + ($r % 3) / 10, 2, ',', '.');
                    $html .= "<tr{$alt}><td>FRT-" . sprintf('%04d', $c * 100 + $r) . "</td><td>Revisão " . ['preventiva', 'corretiva', 'de freios', 'de suspensão'][$r % 4] . "</td><td>" . number_format($km, 0, ',', '.') . "</td><td>{$cost}</td></tr>\n";
                }
                $html .= "</tbody></table>\n";
            }
            $html .= '<p>' . paragraph($c * 10 + $s + 6, 5) . "</p>\n";
        }
    }
    return $html;
}

$baseStyle = <<<'CSS'
  body { font-family: DejaVu Sans, sans-serif; font-size: 10.5px; line-height: 1.45; color: #222; margin: 0; }
  h1.chapter { font-size: 20px; color: #143462; border-bottom: 2px solid #f0781e; padding-bottom: 4px; margin: 0 0 12px; page-break-before: always; }
  h1.chapter:first-of-type { page-break-before: auto; }
  h2 { font-size: 13px; color: #143462; margin: 16px 0 6px; }
  p { margin: 0 0 8px; text-align: justify; }
  table.data { width: 100%; border-collapse: collapse; margin: 8px 0 12px; }
  table.data th { background: #143462; color: #fff; text-align: left; padding: 4px 6px; font-size: 10px; }
  table.data td { padding: 3px 6px; border-bottom: 1px solid #ccd3dd; font-size: 10px; }
  table.data tr.alt td { background: #f3f6fa; }
CSS;

$body = reportBody();

// ---- 1. dompdf idiom: position:fixed header/footer + counter(page) / counter(pages) ----------
// This is the pattern from the dompdf docs/wiki: negative top/bottom offsets place the fixed
// blocks inside the @page margin, and :before { content: counter(page) } numbers the pages.
$fixed = <<<HTML
<!DOCTYPE html>
<html lang="pt-BR">
<head>
<meta charset="utf-8">
<title>Relatório operacional (idioma dompdf)</title>
<style>
  @page { size: A4; margin: 28mm 18mm 24mm 18mm; }
{$baseStyle}
  header { position: fixed; top: -20mm; left: 0; right: 0; height: 12mm; border-bottom: 1px solid #143462; font-size: 10px; color: #143462; }
  header .right { float: right; }
  footer { position: fixed; bottom: -16mm; left: 0; right: 0; height: 10mm; border-top: 1px solid #ccd3dd; font-size: 9px; color: #666; text-align: right; padding-top: 3px; }
  footer .pagenum:before { content: "Página " counter(page) " de " counter(pages); }
</style>
</head>
<body>
<header><span class="right">Oficina Aurora Serviços Técnicos</span><strong>Relatório operacional 2026</strong></header>
<footer><span class="pagenum"></span></footer>
{$body}
</body>
</html>
HTML;
file_put_contents("$out/report-50-fixed.html", $fixed);

// ---- 2. CSS Paged Media (GCPM) margin boxes -----------------------------------------------------
$gcpm = <<<HTML
<!DOCTYPE html>
<html lang="pt-BR">
<head>
<meta charset="utf-8">
<title>Relatório operacional (CSS Paged Media)</title>
<style>
  @page {
    size: A4;
    margin: 28mm 18mm 24mm 18mm;
    @top-center { content: "Relatório operacional 2026"; font-size: 10px; color: #143462; }
    @bottom-right { content: "Página " counter(page) " de " counter(pages); font-size: 9px; color: #666; }
  }
{$baseStyle}
</style>
</head>
<body>
{$body}
</body>
</html>
HTML;
file_put_contents("$out/report-50-gcpm.html", $gcpm);

// ---- 3. 20,000-row table ---------------------------------------------------------------------
$fh = fopen("$out/table-20k.html", 'wb');
fwrite($fh, <<<'HTML'
<!DOCTYPE html>
<html lang="pt-BR">
<head>
<meta charset="utf-8">
<title>Tabela com 20.000 linhas</title>
<style>
  @page { size: A4; margin: 15mm 12mm; }
  body { font-family: DejaVu Sans, sans-serif; font-size: 10px; color: #222; margin: 0; }
  h1 { font-size: 16px; color: #143462; }
  table { width: 100%; border-collapse: collapse; }
  thead { display: table-header-group; }
  th { background: #143462; color: #fff; text-align: left; padding: 4px 6px; }
  td { padding: 3px 6px; border-bottom: 1px solid #ccd3dd; }
  tr { page-break-inside: avoid; }
  tr.alt td { background: #f3f6fa; }
  td.num, th.num { text-align: right; }
</style>
</head>
<body>
<h1>Ordens de serviço – exportação completa</h1>
<table>
<thead><tr><th>#</th><th>Descrição</th><th class="num">Qtd.</th><th class="num">Valor (R$)</th></tr></thead>
<tbody>

HTML);
for ($i = 1; $i <= TABLE_ROWS; $i++) {
    $alt = $i % 2 === 0 ? ' class="alt"' : '';
    $val = number_format($i * 3.5, 2, ',', '.');
    fwrite($fh, "<tr{$alt}><td>{$i}</td><td>Serviço de manutenção nº {$i}</td><td class=\"num\">" . ($i % 7 + 1) . "</td><td class=\"num\">{$val}</td></tr>\n");
}
fwrite($fh, "</tbody>\n</table>\n</body>\n</html>\n");
fclose($fh);

echo "generated report-50-fixed.html, report-50-gcpm.html, table-20k.html in $out\n";
