<?php

namespace RustPdf\Tests\Unit\Snapshot;

use PHPUnit\Framework\TestCase;
use RustPdf\Exceptions\SnapshotException;
use RustPdf\Snapshot\Snapshot;

class SnapshotTest extends TestCase
{
    private function snapshot(): Snapshot
    {
        return new Snapshot('rustpdf', [
            ['width' => 595.5, 'height' => 842.0, 'lines' => [
                ['text' => 'Fatura 7 & <co>', 'x' => 56.5, 'y' => 80.0],
                ['text' => 'João Ávila', 'x' => 56.5, 'y' => 96.5],
            ]],
            ['width' => 595.5, 'height' => 842.0, 'lines' => []],
        ], '0.7.2', 'htmlpdf 0.7.2', null, ['paper' => 'a4', 'line_height' => 'dompdf']);
    }

    public function test_json_round_trip(): void
    {
        $snapshot = $this->snapshot();

        $this->assertEquals($snapshot, Snapshot::fromJson($snapshot->toJson()));
    }

    public function test_json_is_pretty_printed_with_a_stable_key_order_and_no_timestamp(): void
    {
        $json = $this->snapshot()->toJson();

        $this->assertStringEndsWith("}\n", $json);
        $this->assertStringContainsString("\n    \"format\": 1,\n    \"source\": \"rustpdf\",\n    \"package\": \"0.7.2\",\n    \"htmlpdf\": \"htmlpdf 0.7.2\",\n    \"layout\": {\n        \"line_height\": \"dompdf\",\n        \"paper\": \"a4\"\n", "\n".$json);
        $this->assertStringContainsString('"first": "Fatura 7 & <co>"', $json);
        $this->assertStringContainsString('"last": null', $json);
        $this->assertStringContainsString('João Ávila', $json);
        $this->assertStringNotContainsString('date', strtolower($json));
        $this->assertSame($json, Snapshot::fromJson($json)->toJson());
    }

    public function test_coordinates_are_rounded_to_half_a_point(): void
    {
        $this->assertSame(10.5, Snapshot::round(10.26));
        $this->assertSame(10.0, Snapshot::round(10.24));
        $this->assertSame(11.0, Snapshot::round(10.75));
    }

    public function test_it_rejects_anything_that_is_not_a_snapshot(): void
    {
        $this->expectException(SnapshotException::class);

        Snapshot::fromJson('{"format": 99}');
    }

    public function test_first_difference_names_the_page_and_line(): void
    {
        $a = $this->snapshot();
        $b = new Snapshot('rustpdf', [
            ['width' => 595.5, 'height' => 842.0, 'lines' => [
                ['text' => 'Fatura 7 & <co>', 'x' => 56.5, 'y' => 80.0],
                ['text' => 'João Ávila', 'x' => 56.5, 'y' => 97.0],
            ]],
            ['width' => 595.5, 'height' => 842.0, 'lines' => []],
        ]);

        $this->assertNull($a->firstDifference($a));
        $this->assertSame('page 1 line 2 differs', $a->firstDifference($b));
    }
}
