<?php

namespace RustPdf\Tests\Unit\Snapshot;

use PHPUnit\Framework\TestCase;
use RustPdf\Snapshot\Comparator;
use RustPdf\Snapshot\Difference;
use RustPdf\Snapshot\Snapshot;

class ComparatorTest extends TestCase
{
    /**
     * @param  list<list<array{0: string, 1: float|int, 2: float|int}>>  $pages  [text, x, y] per line, per page
     */
    private function snapshot(array $pages, string $source = 'rustpdf', ?array $layout = null, ?string $htmlpdf = null): Snapshot
    {
        return new Snapshot($source, array_map(fn (array $lines) => [
            'width' => 595.5,
            'height' => 842.0,
            'lines' => array_map(fn (array $l) => ['text' => $l[0], 'x' => (float) $l[1], 'y' => (float) $l[2]], $lines),
        ], $pages), null, $htmlpdf, null, $layout);
    }

    /**
     * @param  list<Difference>  $differences
     * @return list<string>
     */
    private function messages(array $differences): array
    {
        return array_map(fn (Difference $d) => $d->message, $differences);
    }

    /**
     * @return list<array{0: string, 1: float, 2: float}>
     */
    private function items(int $from, int $to, float $y = 100.0): array
    {
        $lines = [];
        for ($n = $from; $n <= $to; $n++) {
            $lines[] = ["Item {$n}", 50.0, $y + ($n - $from) * 12];
        }

        return $lines;
    }

    public function test_identical_snapshots_have_no_differences(): void
    {
        $a = $this->snapshot([$this->items(1, 20), $this->items(21, 30)]);

        $result = (new Comparator)->compare($a, $a);

        $this->assertSame([], $result['differences']);
        $this->assertSame([], $result['used']);
    }

    public function test_an_inserted_line_is_inserted_and_does_not_make_later_lines_moved_when_they_stay_put(): void
    {
        $base = $this->snapshot([[['A', 50, 100], ['B', 50, 112], ['C', 50, 124]]]);
        $now = $this->snapshot([[['A', 50, 100], ['New', 50, 112], ['B', 50, 112], ['C', 50, 124]]]);

        $result = (new Comparator)->compare($base, $now);

        $this->assertSame(["page 1: line inserted: 'New'"], $this->messages($result['differences']));
    }

    public function test_a_removed_line_and_a_changed_line(): void
    {
        $base = $this->snapshot([[['A', 50, 100], ['Total 10', 50, 112], ['B', 50, 124], ['Gone', 50, 136]]]);
        $now = $this->snapshot([[['A', 50, 100], ['Total 12', 50, 112], ['B', 50, 124]]]);

        $messages = $this->messages((new Comparator)->compare($base, $now)['differences']);

        $this->assertSame([
            "page 1 ends with 'B' instead of 'Gone'",
            "page 1: line 'Total 10' became 'Total 12'",
            "page 1: line removed: 'Gone'",
        ], $messages);
    }

    public function test_a_drifting_block_is_reported_once_for_the_whole_run(): void
    {
        $base = $this->snapshot([$this->items(1, 25)]);
        $moved = array_map(fn (array $l, int $i) => $i < 2 ? $l : [$l[0], $l[1], $l[2] + 15], $this->items(1, 25), array_keys($this->items(1, 25)));

        $messages = $this->messages((new Comparator)->compare($base, $this->snapshot([$moved]))['differences']);

        $this->assertSame(["page 1: line 'Item 3' moved 15 pt down, and the 22 lines after it by about the same amount"], $messages);
    }

    public function test_position_within_the_tolerance_passes_and_beyond_it_fails(): void
    {
        $base = $this->snapshot([[['A', 50, 100]]]);

        $this->assertSame([], (new Comparator)->compare($base, $this->snapshot([[['A', 51.5, 101.5]]]))['differences']);
        $this->assertSame(
            ["page 1: line 'A' moved 2 pt right"],
            $this->messages((new Comparator)->compare($base, $this->snapshot([[['A', 52, 100]]]))['differences']),
        );
        $this->assertSame([], (new Comparator)->compare($base, $this->snapshot([[['A', 52, 100]]]), ['max_dx' => 2])['differences']);
    }

    public function test_a_page_break_that_moved_names_the_first_line(): void
    {
        $base = $this->snapshot([$this->items(1, 14), $this->items(15, 30)]);
        $now = $this->snapshot([$this->items(1, 13), $this->items(14, 30)]);

        $messages = $this->messages((new Comparator)->compare($base, $now)['differences']);

        $this->assertSame("page 1 ends with 'Item 13' instead of 'Item 14'", $messages[0]);
        $this->assertSame("page 2 starts with 'Item 14' instead of 'Item 15'", $messages[1]);
    }

    public function test_page_breaks_can_be_switched_off(): void
    {
        $base = $this->snapshot([$this->items(1, 14), $this->items(15, 30)]);
        $now = $this->snapshot([$this->items(1, 13), $this->items(14, 30)]);

        $kinds = array_map(fn (Difference $d) => $d->kind, (new Comparator)->compare($base, $now, ['page_breaks' => false])['differences']);

        $this->assertNotContains('page_break', $kinds);
    }

    public function test_page_count_and_size_are_exact(): void
    {
        $base = $this->snapshot([[['A', 50, 100]], [['B', 50, 100]]]);
        $now = $this->snapshot([[['A', 50, 100]]]);
        $wide = new Snapshot('rustpdf', [['width' => 612.0, 'height' => 792.0, 'lines' => [['text' => 'A', 'x' => 50.0, 'y' => 100.0]]]]);

        $this->assertSame(['the document has 1 pages, the baseline has 2'], $this->messages((new Comparator)->compare($base, $now)['differences']));
        $this->assertSame(['page 1 is 612 x 792 pt, the baseline has 595.5 x 842 pt'], $this->messages((new Comparator)->compare($now, $wide)['differences']));
    }

    public function test_ignore_whitespace_compares_text_without_spaces(): void
    {
        $base = $this->snapshot([[['Total  10', 50, 100]]]);
        $now = $this->snapshot([[['Total 10', 50, 100]]]);

        $this->assertNotSame([], (new Comparator)->compare($base, $now)['differences']);
        $this->assertSame([], (new Comparator)->compare($base, $now, ['ignore_whitespace' => true])['differences']);
    }

    public function test_a_layout_option_that_changed_is_named(): void
    {
        $base = $this->snapshot([[['A', 50, 100]]], layout: ['line_height' => 'dompdf', 'paper' => 'a4']);
        $now = $this->snapshot([[['A', 50, 100]]], layout: ['line_height' => 'css', 'paper' => 'a4']);

        $this->assertSame(
            ["layout option 'line_height' is \"css\", the baseline has \"dompdf\""],
            $this->messages((new Comparator)->compare($base, $now)['differences']),
        );
    }

    public function test_a_different_htmlpdf_version_is_a_note_not_a_failure(): void
    {
        $result = (new Comparator)->compare(
            $this->snapshot([[['A', 50, 100]]], htmlpdf: 'htmlpdf 0.7.1'),
            $this->snapshot([[['A', 50, 100]]], htmlpdf: 'htmlpdf 0.7.2'),
        );

        $this->assertSame([], $result['differences']);
        $this->assertCount(1, $result['notes']);
        $this->assertStringContainsString('htmlpdf 0.7.1', $result['notes'][0]);
    }

    public function test_an_accepted_move_silences_only_that_line_up_to_its_limit(): void
    {
        $base = $this->snapshot([[['Total', 50, 100], ['Other', 50, 112]]]);
        $now = $this->snapshot([[['Total', 50, 102.5], ['Other', 50, 115]]]);
        $accepted = [['kind' => 'moved', 'page' => 1, 'text' => 'Total', 'max_dy' => 3.0, 'reason' => 'line pitch']];

        $result = (new Comparator)->compare($base, $now, [], $accepted);

        $this->assertSame(["page 1: line 'Other' moved 3 pt down"], $this->messages($result['differences']));
        $this->assertSame([0], $result['used']);

        $tooFar = $this->snapshot([[['Total', 50, 105], ['Other', 50, 112]]]);
        $this->assertNotSame([], (new Comparator)->compare($base, $tooFar, [], $accepted)['differences']);
    }

    public function test_accepted_text_inserted_and_page_break_differences(): void
    {
        $base = $this->snapshot([[['A', 50, 100], ['Old', 50, 112]], [['P', 50, 100]]]);
        $now = $this->snapshot([[['A', 50, 100], ['New', 50, 112], ['Extra', 50, 124]], [['Q', 50, 100]]]);
        $accepted = [
            ['kind' => 'text', 'page' => 1, 'text' => 'Old', 'reason' => 'renamed'],
            ['kind' => 'inserted', 'page' => 1, 'text' => 'Extra', 'reason' => 'new row'],
            ['kind' => 'page_break', 'page' => 2, 'text' => 'Q', 'reason' => 'shifted'],
            ['kind' => 'text', 'page' => 2, 'text' => 'P', 'reason' => 'renamed'],
        ];

        $result = (new Comparator)->compare($base, $now, [], $accepted);

        $this->assertSame(["page 1 ends with 'Extra' instead of 'Old'"], $this->messages($result['differences']));
        $this->assertSame([0, 1, 2, 3], $result['used']);
    }

    public function test_an_accepted_entry_for_another_source_or_page_does_not_apply_and_is_stale(): void
    {
        $base = $this->snapshot([[['A', 50, 100]]]);
        $now = $this->snapshot([[['A', 60, 100]]]);
        $accepted = [
            ['kind' => 'moved', 'page' => 2, 'text' => 'A', 'reason' => 'x'],
            ['kind' => 'moved', 'page' => 1, 'text' => 'A', 'source' => 'dompdf', 'reason' => 'x'],
        ];

        $result = (new Comparator)->compare($base, $now, [], $accepted);

        $this->assertCount(1, $result['differences']);
        $this->assertSame($accepted, Comparator::stale($accepted, $result['used']));
        $this->assertSame([$accepted[1]], Comparator::stale($accepted, [0]));
    }

    public function test_dompdf_ignores_reading_order_and_line_splits_but_checks_the_characters(): void
    {
        $base = $this->snapshot([[['Head', 50, 90], ['Name: Ana', 50, 100], ['Total 10', 300, 100], ['Footer', 50, 700]]], 'dompdf');
        $reordered = $this->snapshot([[['Head', 50, 90], ['Total 10', 300, 100], ['Name: Ana', 50, 100], ['Footer', 50, 700]]], 'dompdf');
        $changed = $this->snapshot([[['Head', 50, 90], ['Name: Ana', 50, 100], ['Total 12', 300, 100], ['Footer', 50, 700]]], 'dompdf');

        $this->assertSame([], (new Comparator)->compare($base, $reordered, ['min_line_match' => 0.7])['differences']);

        $messages = $this->messages((new Comparator)->compare($base, $changed, ['min_line_match' => 0.7])['differences']);
        $this->assertSame(["page 1: the characters on the page differ; missing: '0' x1; extra: '2' x1"], $messages);
    }

    public function test_dompdf_needs_at_least_the_line_match_share(): void
    {
        $lines = [];
        $split = [];
        for ($i = 1; $i <= 10; $i++) {
            $lines[] = ["Line {$i}", 50, 100 + $i * 12];
            // Lines 1 and 2 are one line in the baseline and two in the current PDF.
            $split[] = $i <= 2 ? ["Line", 50, 100 + $i * 12] : ["Line {$i}", 50, 100 + $i * 12];
        }
        $base = $this->snapshot([$lines], 'dompdf');

        $messages = $this->messages((new Comparator)->compare($base, $this->snapshot([$split], 'dompdf'))['differences']);

        $this->assertNotEmpty(array_filter($messages, fn ($m) => str_contains($m, '80.0% of the lines match by text (at least 90.0% needed)')));
    }

    public function test_dompdf_x_is_loose_and_y_is_the_step_from_the_previous_matched_line(): void
    {
        // The current PDF drifts up by 1 pt per line (22 pt over the page), a step of 1 pt each: fine.
        $base = $this->snapshot([array_map(fn ($n) => ["Row {$n}", 50, 100 + $n * 14], range(1, 24))], 'dompdf');
        $drift = $this->snapshot([array_map(fn ($n) => ["Row {$n}", 58, 100 + $n * 13], range(1, 24))], 'dompdf');

        $this->assertSame([], (new Comparator)->compare($base, $drift)['differences']);

        // One block jumps 20 pt: a step of 20 pt, once.
        $jump = $this->snapshot([array_map(fn ($n) => ["Row {$n}", 50, 100 + $n * 14 + ($n >= 10 ? 20 : 0)], range(1, 24))], 'dompdf');
        $messages = $this->messages((new Comparator)->compare($base, $jump)['differences']);
        $this->assertSame(["page 1: line 'Row 10' moved 20 pt down relative to the line before it"], $messages);

        $far = $this->snapshot([[['Row 1', 65, 114]]], 'dompdf');
        $this->assertSame(["page 1: line 'Row 1' moved 15 pt right"], $this->messages((new Comparator)->compare($this->snapshot([[['Row 1', 50, 114]]], 'dompdf'), $far)['differences']));
    }

    public function test_dompdf_page_breaks_are_exact(): void
    {
        $base = $this->snapshot([$this->items(1, 14), $this->items(15, 30)], 'dompdf');
        $now = $this->snapshot([$this->items(1, 13), $this->items(14, 30)], 'dompdf');

        $messages = $this->messages((new Comparator)->compare($base, $now)['differences']);

        $this->assertContains("page 2 starts with 'Item 14' instead of 'Item 15'", $messages);
    }

    public function test_default_tolerances_per_source(): void
    {
        $this->assertSame(1.5, Comparator::defaults('rustpdf')['max_dx']);
        $this->assertSame(0.005, Comparator::defaults('rustpdf')['max_pixel_diff']);
        $this->assertSame(12.0, Comparator::defaults('dompdf')['max_dx']);
        $this->assertSame(8.0, Comparator::defaults('dompdf')['max_step_dy']);
        $this->assertNull(Comparator::defaults('dompdf')['max_pixel_diff']);
        $this->assertSame(0.10, Comparator::defaults('dompdf')['max_rmse']);
    }

    public function test_a_line_that_only_crossed_a_page_break_is_not_also_removed_and_inserted(): void
    {
        $base = $this->snapshot([$this->items(1, 14), $this->items(15, 30)]);
        $now = $this->snapshot([$this->items(1, 13), $this->items(14, 30)]);

        $messages = $this->messages((new Comparator)->compare($base, $now, ['page_breaks' => true, 'max_dy' => 1000])['differences']);

        $this->assertSame([
            "page 1 ends with 'Item 13' instead of 'Item 14'",
            "page 2 starts with 'Item 14' instead of 'Item 15'",
        ], $messages);
    }

    public function test_a_line_that_spilled_back_and_a_line_really_removed_are_told_apart(): void
    {
        $base = $this->snapshot([$this->items(1, 14), $this->items(15, 30)]);
        // Item 15 moved up to page 1, and Item 20 is really gone.
        $page2 = array_values(array_filter($this->items(16, 30), fn (array $l) => $l[0] !== 'Item 20'));
        $now = $this->snapshot([[...$this->items(1, 14), ['Item 15', 50.0, 280.0]], $page2]);

        $messages = $this->messages((new Comparator)->compare($base, $now, ['max_dy' => 1000])['differences']);

        $this->assertContains("page 2: line removed: 'Item 20'", $messages);
        $this->assertNotContains("page 2: line removed: 'Item 15'", $messages);
        $this->assertNotContains("page 1: line inserted: 'Item 15'", $messages);
    }

    public function test_an_accepted_move_without_a_limit_keeps_the_default_tolerance(): void
    {
        $base = $this->snapshot([[['Total', 50, 100]]]);
        $accepted = [['kind' => 'moved', 'page' => 1, 'text' => 'Total', 'reason' => 'x']];

        $this->assertSame([], (new Comparator)->compare($base, $this->snapshot([[['Total', 51, 101]]]), [], $accepted)['differences']);
        $this->assertNotSame([], (new Comparator)->compare($base, $this->snapshot([[['Total', 53, 100]]]), [], $accepted)['differences']);
    }

    public function test_an_accepted_move_covers_only_the_axis_it_names(): void
    {
        $base = $this->snapshot([[['Total', 50, 100]]]);
        $accepted = [['kind' => 'moved', 'page' => 1, 'text' => 'Total', 'max_dy' => 5, 'reason' => 'x']];

        $this->assertSame([], (new Comparator)->compare($base, $this->snapshot([[['Total', 50, 104]]]), [], $accepted)['differences']);
        $this->assertSame(
            ["page 1: line 'Total' moved 4 pt right and 4 pt down"],
            $this->messages((new Comparator)->compare($base, $this->snapshot([[['Total', 54, 104]]]), [], $accepted)['differences']),
        );
    }

    public function test_dompdf_accepted_max_dy_is_compared_against_the_step(): void
    {
        $base = $this->snapshot([[['A', 50, 100], ['B', 50, 120]]], 'dompdf');
        $now = $this->snapshot([[['A', 50, 100], ['B', 50, 133]]], 'dompdf');

        $this->assertNotSame([], (new Comparator)->compare($base, $now)['differences']);
        $this->assertSame([], (new Comparator)->compare($base, $now, [], [['kind' => 'moved', 'page' => 1, 'text' => 'B', 'max_dy' => 13, 'reason' => 'x']])['differences']);
    }
}
