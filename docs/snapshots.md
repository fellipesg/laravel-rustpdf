# PDF snapshots

A snapshot pins how one of your documents looks: its text lines, where they sit, and where each page breaks. A test or a command renders the document again and compares it with the pinned one. When something moved, it fails and says what.

Two uses:

- **Migrating from laravel-dompdf.** The hard part of the move is matching dompdf: line heights and table splits decide whether a long invoice still looks like the old one. Render your templates with dompdf once, keep the result, and let the tool show what changed after the switch.
- **Updating the renderer.** Pin your templates so that an update of the package or the `htmlpdf` binary shows up as a failing diff in CI, not on a customer's invoice.

Snapshots read the PDF, not the HTML, so they test the real output. They are structural by default (text, positions, page breaks). Comparing pixels is optional.

## Requirements

Reading a PDF needs poppler: `pdftotext` and `pdfinfo`, and `pdftoppm` for visual snapshots. It is needed only on the machine that makes or checks snapshots (your dev machine and CI), never to render.

```bash
apt-get install -y poppler-utils     # Debian, Ubuntu
apk add poppler-utils                # Alpine
brew install poppler                 # macOS
```

If a program is missing, the assertion or the command throws `RustPdf\Exceptions\SnapshotException` and names it. Nothing is skipped silently. If poppler is installed outside the `PATH`, set `RUSTPDF_POPPLER_PATH` to the directory that holds the programs.

`--from=dompdf` also needs laravel-dompdf, as a dev dependency only:

```bash
composer require --dev barryvdh/laravel-dompdf
```

## Migrating from dompdf

1. **Install laravel-dompdf** (dev) and make the dompdf baseline of each template, before you switch:

   ```bash
   php artisan rustpdf:snapshot pdf.invoice --data=tests/fixtures/invoice.php --from=dompdf
   ```

   This renders the view with dompdf on the paper and orientation of `config('rustpdf.options')` and writes `tests/__snapshots__/rustpdf/pdf-invoice.dompdf.json`. The default name is the view name with dots replaced by dashes; `--name=invoice` changes it. `--data` is a JSON file, or a PHP file that returns the array the view needs. Use fixed data (see [Determinism](#determinism)).

   With the documents listed in the config (see [`--all`](#all-the-documents-in-the-config)), `php artisan rustpdf:snapshot --all --from=dompdf` does every template at once.

2. **Switch** to laravel-rustpdf (see [migrating-from-dompdf.md](migrating-from-dompdf.md)).

3. **Check** every template against its dompdf baseline:

   ```bash
   php artisan rustpdf:snapshot --all --check
   ```

   It renders each template with laravel-rustpdf and compares it with the baselines that exist. A PDF rendered by dompdf (`--from=dompdf`) is compared only with the dompdf baseline, never with a rustpdf one: the engines differ. The failures are your list of differences to deal with.

4. **Fix or accept** each difference. If the template can be changed to match dompdf, change it. If the difference is fine, record it in a sidecar file next to the snapshot, `<name>.accepted.json`, with a reason:

   ```json
   [
     {"page": 2, "text": "Total", "kind": "moved", "max_dx": 3.0, "max_dy": 4.0, "reason": "new table padding"},
     {"page": 1, "text": "Page 1 of 4", "kind": "text", "reason": "footer text changed on purpose"},
     {"page": 3, "text": "Order notes", "kind": "inserted", "reason": "the new layout adds a heading"},
     {"page": 3, "text": "Old footer", "kind": "removed", "reason": "footer moved to the page margin"},
     {"page": 2, "text": "Item 15", "kind": "page_break", "reason": "page 2 starts one row later"}
   ]
   ```

   - `kind` is `moved`, `text`, `inserted`, `removed` or `page_break`. `reason` is required.
   - An entry matches by page number and line text, not by position in the list. For `text` it can name the old or the new text; for `page_break` it names the first or last line that changed.
   - An entry silences only the difference it describes. For `moved`, `max_dx` and `max_dy` (pt) give the largest move it covers; an axis without a limit keeps the default tolerance. One accepted change does not hide others.
   - An optional `"source": "dompdf"` (or `"rustpdf"`) limits the entry to the checks against that baseline.
   - Nothing writes this file for you, and `--update` never touches it.
   - An entry that matches nothing is stale. It is a warning by default; with `--check --strict` it fails.

5. **Make the rustpdf baselines** and keep both:

   ```bash
   php artisan rustpdf:snapshot --all
   ```

   This writes the rustpdf baseline of each template that has none, even while the template still differs from its dompdf baseline. A template with differences is still reported as FAILED (exit code `1`, the differences listed, then `snapshot created: <file>`), but its rustpdf baseline is written. Fix or accept the differences, then check again.

   Commit the `.dompdf.json` and the `.rustpdf.json` files. From now on every check runs against both. The dompdf baseline stays as a long-term "still looks like dompdf" check; the rustpdf one catches small regressions.

If a dompdf baseline fails later without a change in your template, the engine moved away from dompdf: treat it as a regression.

### How loose the dompdf check is

dompdf and laravel-rustpdf are two layout engines reading the same HTML, so their output is close, not identical. The defaults for a dompdf baseline come from measuring a real application report rendered by both (design note: [design/snapshots.md](design/snapshots.md), section 9):

| Check | Default for a dompdf baseline | Why |
|---|---|---|
| Page count and page size | exact | |
| Text per page | the same characters on the page, in any order, and at least 90% of the lines match by text | The two PDFs split lines and order text differently. 93 to 95% of lines matched by text, and 100% of the pages had the same characters. |
| Line x | within 12 pt | The measured maximum was 11 pt (an offset on some table cells); the 90th percentile was about 2 pt. |
| Line y | the step from the previous matched line, within 8 pt | Row and line heights add up differently, so lines drift down a page by up to 22 pt and reset on the next page. The step between lines stayed within 7.1 pt. An absolute tolerance wide enough for the drift would check almost nothing. |
| Page breaks | exact (the first and last line of each page) | A page that starts with another line is a real change. |
| Visual | off | Anti-aliasing and font hinting differ: 3.05% of the pixels of a page differed between the two. When switched on, it is the RMSE limit (0.10). |

What this catches: dropped or changed content, a block that jumps, and a page break that moved. What it does not catch: a slow drift of a few points that does not change what fits on a page.

A template where dompdf drops content (for example very long rows that dompdf cuts) can never pass against a dompdf baseline: the text and the page breaks differ, correctly. Pin that template with a rustpdf baseline only.

Against a rustpdf baseline the defaults are tight, because the same binary renders the same PDF every time. A real minor update (0.7.1 to 0.7.2) moved text by at most 2.25 pt in x, 0 in y and 0.66% of the pixels, all of it intended fixes. The 1.5 pt and 0.5% defaults flag that, which is the point: you look, then update the baseline or accept the difference.

## Everyday workflow

Use the trait in a test with fixed data:

```php
use Illuminate\Support\Carbon;
use RustPdf\Facades\Pdf;
use RustPdf\Testing\InteractsWithPdfSnapshots;
use Tests\TestCase;

class InvoicePdfTest extends TestCase
{
    use InteractsWithPdfSnapshots;

    public function test_the_invoice_keeps_its_layout(): void
    {
        Carbon::setTestNow('2026-01-15 10:00:00');

        $invoice = InvoiceFixture::long(); // fixed data: no random ids, no now() in the view

        $this->assertPdfMatchesSnapshot(
            Pdf::loadView('pdf.invoice', ['invoice' => $invoice]),
            'invoice',
        );
    }
}
```

The first argument is a `RustPdf\PDF` or the path of an existing PDF. The name is also the file name.

- **First run:** there is no snapshot, so it is written to `tests/__snapshots__/rustpdf/invoice.rustpdf.json` and the test is marked incomplete ("snapshot created"). Commit the file. When creating from a `PDF`, it renders twice and refuses to write if the two renders differ (see [Determinism](#determinism)).
- **With `CI` set** (GitHub Actions and most CI services set it), a missing snapshot fails instead of being created, so a CI run never writes baselines silently.
- **Later runs:** the PDF is compared with every baseline that exists for that name (`invoice.rustpdf.json`, `invoice.dompdf.json`).
- **Changing a template on purpose:** run the test with `RUSTPDF_UPDATE_SNAPSHOTS=1`, which rewrites the baseline, and review the JSON diff in the pull request. `php artisan rustpdf:snapshot ... --update` does the same from the command line.

A failure looks like this:

```
The PDF no longer matches the rustpdf snapshot 'invoice' (3 differences):
  - page 2 starts with 'Item 15' instead of 'Item 14'
  - page 1: line inserted: 'Reference 42'
  - page 2: line 'Total' moved 3 pt right
Full report: /app/tests/__snapshots__/rustpdf/invoice.rustpdf.diff.txt
```

At most 12 differences are listed; the rest are counted. A run of lines that moved by the same amount is reported once ("and the 23 lines after it by about the same amount"), and one inserted line does not make every later line "moved".

Files written next to the snapshot when a check fails:

- `invoice.rustpdf.diff.txt`: the full report.
- `invoice.rustpdf.p2.diff.png`: the pixel diff of page 2, for visual snapshots.

They are deleted when the check passes again. Do not commit them:

```
tests/__snapshots__/rustpdf/*.diff.*
```

Add that line to your `.gitignore`. The snapshots path is `rustpdf.snapshots.path` in `config/rustpdf.php`.

### Options

`assertPdfMatchesSnapshot($pdf, $name, $options)` takes these per-call options. Each defaults to the value for the source of the baseline it is compared with:

| Option | Meaning | rustpdf baseline | dompdf baseline |
|---|---|---|---|
| `ignore_whitespace` | ignore white space when comparing text | `false` | `true` |
| `max_dx` | largest move in x, in pt | `1.5` | `12` |
| `max_dy` | largest move in y, in pt (absolute) | `1.5` | not used |
| `max_step_dy` | largest change of the step to the previous matched line, in pt | not used | `8` |
| `min_line_match` | share of lines that must match by text (0 to 1) | not used (text is exact) | `0.9` |
| `page_breaks` | compare the first and last line of each page | `true` | `true` |
| `visual` | also compare page images | `false` | `false` |
| `max_pixel_diff` | share of differing pixels (0 to 1), only with `visual` | `0.005` | not used |
| `max_rmse` | RMSE (0 to 1), only with `visual` | not used | `0.10` |
| `allow_remote` | allow a document rendered with `remote_enabled` on | `false` | `false` |
| `source` | the renderer that made the PDF, and the baseline written when none exists | `rustpdf` | |
| `checks` | the baselines to compare with | all that exist | |

Page count and page size are always exact. An unknown option throws.

`visual => true` writes and compares one PNG per page at 72 dpi (`invoice.rustpdf.p1.png`, ...). It needs `pdftoppm`; no GD or Imagick. Commit the PNGs: they can be reviewed in a pull request. A visual check against a baseline that has no image is skipped with a warning.

To pin a PDF you already have (for example one made by dompdf), pass its path and `'source' => 'dompdf'`. It is then compared only with the dompdf baseline, unless you pass `checks`.

A stale accepted difference is written to stderr as a warning, and does not fail the test.

## The command

```bash
php artisan rustpdf:snapshot {view} [options]
```

The command makes the same snapshots without PHPUnit. It uses the same files and the same comparison as the assertion.

| Option | What it does |
|---|---|
| `{view}` | A Blade view name. Give it, or `--all`, not both. |
| `--data=` | A JSON file, or a PHP file that returns an array: the data passed to the view. A relative path is tried as given, then from the application's base path. |
| `--name=` | The snapshot name. Default: the view name with dots replaced by dashes. |
| `--from=rustpdf` | The renderer that makes the PDF and the baseline source: `rustpdf` (default) or `dompdf`. |
| `--visual` | Also write and compare page images. |
| `--update` | Rewrite the `--from` baseline, whatever it says. |
| `--check` | Compare only. Never write. A missing baseline is a failure. |
| `--strict` | With `--check`, a stale accepted difference fails too. |
| `--all` | Every document of `rustpdf.snapshots.documents` (no view). |

Without `--check` or `--update`, the command compares with the baselines that exist and writes the one for `--from` if there is none, even when the comparison with another baseline failed (the result is still a failure). It does not fail because `CI` is set; use `--check` in CI.

`--check` with `--update`, `--strict` without `--check`, and `--data` or `--name` with `--all` are refused.

Output is one line per document, `OK`, `created`, `updated` or `FAILED`, then the differences indented below it. With `--all` a summary line follows (`3 document(s): 2 OK, 1 FAILED.`).

Exit codes:

| Code | Meaning |
|---|---|
| `0` | Every document passed, or was created or updated. |
| `1` | At least one document failed: a difference, a missing baseline with `--check`, a render error, poppler missing. |
| `2` | The command was used wrongly: a bad option combination, or (with a single view) a view that does not exist or a data file that cannot be read. With `--all`, those are reported as a failed document and the exit code is `1`. |

### All the documents in the config

List them in `config/rustpdf.php`:

```php
'snapshots' => [
    'path' => base_path('tests/__snapshots__/rustpdf'),
    'documents' => [
        [
            'view' => 'pdf.invoice',
            'data' => base_path('tests/fixtures/invoice.php'),
            'name' => 'invoice',
            'options' => [],
        ],
        [
            'view' => 'pdf.statement',
            'data' => base_path('tests/fixtures/statement.json'),
            'options' => ['visual' => true, 'max_dx' => 2.0],
        ],
    ],
],
```

- `view` is required. `data` is a JSON or PHP file path, an array, or `null`. `name` defaults as above.
- `options` takes the options of the table above, and also `from` (alias `source`): the renderer and baseline source for this entry. Without it the entry uses `--from`, which is `rustpdf`.
- A document that fails does not stop the others. With no documents, `--all` warns and exits `0`.

## Determinism

A snapshot can only pin what renders the same twice. You must fix:

- **Data.** Fixed fixtures, `Carbon::setTestNow()`, no `now()` in the view, no random ids, a seeded faker.
- **Fonts.** The binary embeds DejaVu Sans, Serif and Mono and draws Helvetica and Arial with the embedded Liberation Sans, and `system_fonts` is off by default, so the output does not depend on the machine. A template with its own fonts must load them from local `@font-face` files or the `fonts` option. With `system_fonts => true` a snapshot depends on the machine. See [fonts.md](fonts.md).
- **`remote_enabled` off.** A document that fetches from the network is not pinned.
- **The same paper, orientation and options** in the test, the command and CI.

The tool checks some of it for you:

- It refuses a `PDF` rendered with `remote_enabled` on (a clear exception) unless you pass `allow_remote => true`.
- A rustpdf baseline records the layout options (`paper`, `orientation`, `margin`, `line_height`, `box_sizing`, `default_font`), and a check that finds one different fails with the option's name. A dompdf baseline records none of them, and none are compared.
- When it creates a snapshot from a `PDF` (in the test or with the command), it renders twice and refuses if the two differ: "The PDF is not deterministic: ... between two renders". A snapshot made from a path cannot be checked this way.
- The baseline also records the package, `htmlpdf` and dompdf versions. A different `htmlpdf` version is a note in the failure message, not a failure by itself.

Positions come from `pdftotext -bbox-layout`. `x` is the left edge of the line. `y` is the bottom of the line box (the baseline plus the font's descent), not the baseline. Both renderers are read the same way, so the numbers can be compared.

## In CI

A GitHub Actions job that checks every snapshot:

```yaml
name: pdf-snapshots
on: [pull_request]

jobs:
  snapshots:
    runs-on: ubuntu-24.04
    steps:
      - uses: actions/checkout@v4

      - uses: shivammathur/setup-php@v2
        with:
          php-version: '8.3'

      - run: composer install --no-interaction --prefer-dist

      - name: Install poppler
        run: sudo apt-get update && sudo apt-get install -y poppler-utils

      - name: Install the htmlpdf binary
        run: |
          php artisan rustpdf:install-binary --path="$RUNNER_TEMP/htmlpdf"
          echo "RUSTPDF_BINARY=$RUNNER_TEMP/htmlpdf" >> "$GITHUB_ENV"

      - name: Check the snapshots
        run: php artisan rustpdf:snapshot --all --check --strict
```

`COPY --from=fellipesg/htmlpdf:...` is for Docker images. In Actions, `rustpdf:install-binary` downloads the binary the installed package expects and checks its SHA-256 (it needs the Release of that version to have binaries; see [installation.md](installation.md)). You need an `.env` or environment that lets the application boot.

If your snapshots are PHPUnit tests, run `php artisan test` (or `vendor/bin/phpunit`) instead, or as well. Actions sets `CI`, so a snapshot that was never committed fails.

## Updating the engine

Update the package and the binary together, so the binary is the version the package expects (see [installation.md](installation.md#pinning-the-version)). Then:

1. Run the check: `php artisan rustpdf:snapshot --all --check`.
2. Read the reports (`*.diff.txt`). Small moves fail the rustpdf baselines, as the 0.7.2 update would have.
3. For each difference, decide. A fix you want: `php artisan rustpdf:snapshot --all --update` (or `RUSTPDF_UPDATE_SNAPSHOTS=1` on the tests), then review the JSON diff in the pull request. A one-off difference you accept: add it to `<name>.accepted.json` with a reason.
4. Leave the dompdf baselines alone. If one fails, the engine moved away from dompdf: treat it as a regression.

`--update` rewrites the baseline of `--from` (rustpdf by default). It never writes the accepted files.
