<?php

namespace RustPdf\Tests\Unit\Snapshot;

use PHPUnit\Framework\TestCase;
use RustPdf\Exceptions\SnapshotException;
use RustPdf\Snapshot\Extractor;
use RustPdf\Snapshot\Poppler;

class ExtractorTest extends TestCase
{
    public function test_parses_pdftotext_bbox_layout(): void
    {
        $xhtml = <<<'XML'
<!DOCTYPE html PUBLIC "-//W3C//DTD XHTML 1.0 Strict//EN" "http://www.w3.org/TR/xhtml1/DTD/xhtml1-strict.dtd">
<html xmlns="http://www.w3.org/1999/xhtml">
<head><title></title><meta name="Producer" content="x"/></head>
<body>
<doc>
  <page width="595.276000" height="841.890000">
    <flow><block xMin="56.7" yMin="60" xMax="200" yMax="90">
      <line xMin="56.690000" yMin="60.000000" xMax="120" yMax="72.260000">
        <word xMin="56.69" yMin="60" xMax="80" yMax="72.26">Fatura</word>
        <word xMin="85" yMin="60" xMax="90" yMax="72.26">7</word>
      </line>
      <line xMin="56.69" yMin="76" xMax="120" yMax="88.49">
        <word xMin="56.69" yMin="76" xMax="80" yMax="88.49">A&amp;B</word>
        <word xMin="85" yMin="76" xMax="90" yMax="88.49">&lt;João&gt;</word>
      </line>
    </block></flow>
  </page>
  <page width="595.276000" height="841.890000"></page>
</doc>
</body></html>
XML;

        $pages = (new Extractor)->parse($xhtml);

        $this->assertSame([
            ['width' => 595.5, 'height' => 842.0, 'lines' => [
                ['text' => 'Fatura 7', 'x' => 56.5, 'y' => 72.5],
                ['text' => 'A&B <João>', 'x' => 56.5, 'y' => 88.5],
            ]],
            ['width' => 595.5, 'height' => 842.0, 'lines' => []],
        ], $pages);
    }

    public function test_output_that_is_not_xml_is_refused(): void
    {
        $this->expectException(SnapshotException::class);

        (new Extractor)->parse('not xml');
    }

    public function test_a_missing_poppler_names_the_program_and_how_to_install_it(): void
    {
        $extractor = new Extractor(new Poppler('/nonexistent/poppler'));

        try {
            $extractor->pages(__FILE__);
            $this->fail('A missing poppler must throw.');
        } catch (SnapshotException $e) {
            $this->assertStringContainsString('pdfinfo', $e->getMessage());
            $this->assertStringContainsString('apt-get install poppler-utils', $e->getMessage());
            $this->assertStringContainsString('brew install poppler', $e->getMessage());
        }
    }
}
