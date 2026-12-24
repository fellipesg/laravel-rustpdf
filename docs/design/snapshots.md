# PDF snapshots: design

Status: approved on 2026-12-24, with the recommendations of section 8. Implementation follows in phases 2 to 4.

## 0. Goal

Users pin their own templates in CI. When a renderer update changes the output, a diff fails the build and says what moved.

The headline use case: before migrating, render the templates once with laravel-dompdf and keep the result. Then prove that laravel-rustpdf keeps them the same, within tolerances, and keep checking on every update.

Recommendation: structural snapshots by default (text, positions, page breaks), visual snapshots opt-in.

## 1. What a snapshot stores

### Structural snapshot (default)

A JSON file. It holds:

- `format`: the snapshot format version.
- `pages`: count, and the page size in pt.
- Per page, the text lines in reading order. Each line is `{text, x, y}`.
  - `x` is the line `xMin` from poppler.
  - `y` is the line `yMax` from poppler, rounded to 0.5 pt.
  - Poppler gives no baseline. `yMax` is the bottom of the line box (baseline plus descent of the font). Both producers are read the same way, so the numbers are comparable, but they are not baselines. The docs say so.
- Per page, `first` and `last`: the first and last line. This is what moves when a page break moves.

Diffs read like "page 2 starts with 'Item 14' instead of 'Item 15'". They do not depend on anti-aliasing.

Two improvements over the first proposal:

1. Lines are matched by text with an LCS diff before any position is compared. One inserted line is reported as "inserted". It does not make every later line on the page "moved".
2. Position drift is reported once per run of lines: the first line that moved and by how much, then "and the 23 lines after it by the same amount". Not line by line. This matters: with dompdf the whole lower half of a page can sit 15 pt higher (see the measurements).

### Visual snapshot (opt-in)

Each page at 72 dpi as PNG. Compared by share of differing pixels (any channel differs by more than 16) and by RMSE (0..1). On failure a diff image is written next to the snapshot.

Implementation note:

- Render the current PDF with `pdftoppm -r 72` to PPM. PPM is trivial to read in pure PHP.
- Store the baseline as PNG, written by our own small encoder (zlib only, 8-bit RGB) and read back by the matching decoder.
- So neither GD nor Imagick is required.
- PNG keeps baselines viewable in a GitHub PR.

## 2. How text and positions are read

| Option | What | Verdict |
|---|---|---|
| A | poppler: `pdftotext -bbox-layout` and `pdftoppm` | Recommended |
| B | Pure-PHP parser (e.g. smalot/pdfparser) | Rejected |
| C | htmlpdf emits its own layout data | Rejected |

**A, poppler.** It is already installed by the Integration CI job ("PHP package against the real htmlpdf" in `.github/workflows/rust.yml`) and by the image used by `scripts/php-test.sh`. It reads dompdf and rustpdf PDFs the same way. It is a runtime dependency of the test helper only, never of rendering.

**B, why not.** Text positions need the font matrices, the CID to Unicode maps of Type0 fonts, and the text operators (`Tj`, `TJ`, `Td`, `Tm`), and the two producers use them differently. Grouping glyphs into lines would be code we write and maintain. More risk than value.

**C, why not.** A dompdf baseline cannot be read that way, and both sides must be read by the same tool. Kept only so the question does not come back.

Output format of `pdftotext -bbox-layout` (poppler 26.12, checked): XHTML, `<doc><page width height><flow><block xMin yMin xMax yMax><line ...><word xMin yMin xMax yMax>text</word>`. Coordinates are in pt, origin top-left, six decimals. The `<head>` carries the title and the `Producer` meta. Text is HTML-escaped.

`pdftotext -tsv` also exists in this version (columns: level, page_num, par_num, block_num, line_num, word_num, left, top, width, height, conf, text). It is easier to parse, but it is newer, so older poppler builds may lack it (not checked). Recommendation: parse `-bbox-layout`, which is the older and more widely shipped option.

A missing tool throws `RustPdf\Exceptions\SnapshotException`. The message names the missing program and how to install it (`apt-get install poppler-utils`, `brew install poppler`). Never a silent skip. The same rule as `RUSTPDF_REQUIRE_BINARY` in CI.

## 3. Tolerances

Defaults, for the two baseline sources. Measured numbers are in section 9.

| Check | source = rustpdf | source = dompdf | Why |
|---|---|---|---|
| Page count | exact | exact | |
| Page size | exact | exact | |
| Text per page | exact; `ignore_whitespace` option | same characters on the page (order-free); line match share at least 90% | Reading order and line splits differ between producers (see below) |
| Line x | +-1.5 pt | +-12 pt | dompdf p99 = max = 11.0 pt (an offset on some cells), p90 about 2 pt |
| Line y (yMax) | +-1.5 pt | step to the previous matched line +-8 pt | Drift grows down the page up to 22 pt, then resets at the next page; the step between lines stays within 7.1 pt |
| Page breaks (first and last line of each page) | exact | exact | Matched on every page of the two comparable documents |
| Visual: share of differing pixels | 0.5% | off by default | dompdf vs rustpdf: 3.05% on page 1 |
| Visual: RMSE | not used | 0.10 when switched on | dompdf vs rustpdf: 0.055 |

Why the dompdf defaults differ:

- Same HTML, two layout engines. In the real report, lines in rustpdf sit up to 22 pt higher near the bottom of a page. The cause is row and line heights that add up differently. The step between consecutive lines differs by only 0.19 pt at the median, p99 about 7 pt, max 7.1. So the drift is cumulative, and an absolute y tolerance wide enough for it (about 25 pt, nearly two lines) would check almost nothing. Comparing each line's step from the previous matched line, within +-8 pt, ignores the slow drift and still catches a block that jumps. The exact page breaks catch the drift once it changes what fits on a page.
- pdftotext does not group lines the same way. 93 to 95% of lines match by text. The rest are one line in one PDF that is two lines in the other (3 blocks in the small report, 32 in the typical one). Reading order also differs: only 50% to 58% of pages have the same text in the same order, but 100% of pages have the same characters.
- So, for dompdf: text is checked as the characters on the page (catches dropped or changed content), positions only loosely, and the page breaks exactly. A first or last line that changes is a real change.
- Visual comparison against dompdf is informative only. Anti-aliasing, font hinting and image resampling differ. Proposal: off by default for `source = dompdf`; when switched on, use RMSE 0.10.

Why rustpdf defaults are tight: the same binary renders the same PDF every time. A real minor engine update (0.7.1 to 0.7.2) moved text by at most 2.25 pt in x (p99 2.25, p90 0.75), 0 pt in y, and 0.66% of the pixels on page 1. Those moves were the intended 0.7.2 fixes (a logo that moved up, a card that was 3 px too wide). So +-1.5 pt and 0.5% of pixels would both have flagged 0.7.2, which is the point of the snapshot: the user looks, then updates the baseline or accepts the difference (section 5). A threshold loose enough to let 0.7.2 pass silently would also let a real regression of that size pass.

Per-snapshot overrides go through the `$options` array of the assertion, or the config entry of the document. Keys:

- `ignore_whitespace` (bool)
- `max_dx`, `max_dy` (pt), `max_step_dy` (pt, dompdf y check)
- `min_line_match` (0..1, dompdf text check)
- `page_breaks` (bool, default true)
- `visual` (bool)
- `max_pixel_diff` (share, 0..1), `max_rmse` (0..1)
- `allow_remote` (bool)
- `source` (`rustpdf` or `dompdf`), `checks` (list of baselines to check, default all that exist)

## 4. Baseline source

A baseline comes from `rustpdf` or from `dompdf`, rendered through barryvdh/laravel-dompdf.

Correction to the brief: barryvdh/laravel-dompdf is NOT a dev dependency today. `composer.json` lists it only under `suggest`, and `rustpdf:try` uses it when installed. So:

- The package keeps it in `suggest`.
- The user installs it (as a dev dependency) only to make dompdf baselines.
- The package's own `require-dev` gains it, for the Integration tests. Open question 3: check its supported Laravel 11-13 and PHP 8.2+ range first.

One file per (name, source): `invoice.dompdf.json` and `invoice.rustpdf.json`. Both may exist. The assertion checks every baseline that exists for the name, each with its own tolerances. So the migration baseline stays as a long-term "still looks like dompdf" check, and the rustpdf baseline catches small regressions.

Each file records:

- `source`
- package version
- htmlpdf version (`htmlpdf --version`)
- dompdf version (Composer `InstalledVersions`), for dompdf baselines
- the render options that affect layout: paper, orientation, `line_height`, `box_sizing`, dpi, default font

No timestamp, to avoid churn. A different htmlpdf version is a note in the failure message, not a failure by itself.

## 5. Accepted differences

A sidecar `invoice.accepted.json`, edited by the user, so `--update` never erases it. A list of:

```json
{"page": 2, "text": "Total", "kind": "moved", "max_dy": 3.0, "reason": "0.7.2 line pitch"}
```

- `kind`: `moved`, `text`, `inserted`, `removed` or `page_break`.
- `max_dx`, `max_dy`: optional, only for `moved`.
- `reason`: required.
- Entries match by page and line text, not by index, because the index shifts.

Rules:

- An entry silences only the difference it describes, and only up to its own limit. One accepted change cannot hide the rest.
- An entry that matches nothing is stale. Recommendation: a warning in the trait, a failure with `--check --strict`.

## 6. Determinism

The user must fix:

- **Data.** Fixed fixtures, `Carbon::setTestNow`, no `now()` in the view, no random ids, faker seeded.
- **Fonts.** True today (read from `docs/fonts.md` and `rust/README.md`): the binary embeds DejaVu Sans, Serif and Sans Mono, draws Helvetica and Arial with embedded Liberation Sans, and `system_fonts` is off by default so output does not depend on the machine. A template that uses its own fonts must load them from local `@font-face` files or the `fonts` option. With `system_fonts => true` a snapshot is machine-dependent.
- `remote_enabled` off.
- The same paper, orientation and options.

The tool checks:

- It refuses a snapshot made with `remote_enabled` on (a clear exception), unless the `allow_remote` option is set.
- It records and compares the layout options. A mismatch is an error that names the option.
- When CREATING a snapshot from a `PDF` object or from the command, it renders twice and refuses if the renders differ: "not deterministic: page 1 line 3 differs between two renders". A snapshot made from a path (a PDF the user already has) cannot be checked this way.

The docs ask the user for everything else (data and fonts above).

## 7. API and files

### Trait

```php
namespace RustPdf\Testing;

trait InteractsWithPdfSnapshots
{
    public function assertPdfMatchesSnapshot(
        \RustPdf\PDF|string $pdfOrPath,
        string $name,
        array $options = [],
    ): void;
}
```

- `PDF` is `RustPdf\PDF`. A string is a path to an existing PDF. That is also how a user pins a dompdf PDF they already have.
- `visual => true` is an option, not a second method. The two checks share the name, the files, the update flow and the accepted-differences file, and a user turns visual on per document. Two methods would double the surface and the docs.

Behaviour:

- First run, no snapshot: write it and mark the test incomplete ("snapshot created").
- When the env var `CI` is set, a missing snapshot FAILS instead. A CI run must never create baselines silently. This is an improvement over the brief.
- `RUSTPDF_UPDATE_SNAPSHOTS=1` rewrites instead of failing.

Failure output:

- A short diff in the test message: pages, lines moved and by how much, page breaks moved, inserted and removed lines.
- The full report in `invoice.rustpdf.diff.txt` (and `invoice.p2.diff.png` for visual), next to the snapshot.
- These generated files are gitignored. Line to add to the user's `.gitignore`:

```
tests/__snapshots__/rustpdf/*.diff.*
```

### Command

```
php artisan rustpdf:snapshot {view} {--data=} {--name=} {--from=rustpdf|dompdf} {--visual} {--update} {--check} {--all}
```

- `--data`: a JSON file, or a PHP file that returns the array.
- `--from=dompdf` errors clearly if barryvdh/laravel-dompdf is missing.
- `--check` compares and exits non-zero. Without it the command writes.
- `--all` reads the list from config.

### Config

The brief asked for the list at `config('rustpdf.snapshots')`. Proposal:

```php
'snapshots' => [
    'path' => base_path('tests/__snapshots__/rustpdf'),
    'documents' => [
        ['view' => 'pdf.invoice', 'data' => base_path('tests/fixtures/invoice.php'), 'name' => 'invoice', 'options' => []],
    ],
],
```

This nests the list one level deeper than the brief. The reason: `path` must be shared by the trait and the command so both see the same files, and it needs a home next to the list.

### Update flow

(a) Everyday change to a template:

1. Run the tests. The snapshot test fails and prints the diff.
2. Read `invoice.rustpdf.diff.txt`. If the change is wanted, run `RUSTPDF_UPDATE_SNAPSHOTS=1` for that test, or `php artisan rustpdf:snapshot ... --update`.
3. Review the JSON diff in the PR. Commit it.

(b) Engine update (new htmlpdf or package version):

1. Update, run the tests. Small moves fail the rustpdf baselines (see 0.7.1 to 0.7.2).
2. Read the reports. If a move is fine, either add it to `invoice.accepted.json` (one-off, with a reason) or `--update` the rustpdf baseline.
3. The dompdf baselines should not need touching. If one fails, the engine moved away from dompdf: treat as a regression.

(c) Migration from dompdf:

1. Install laravel-dompdf (dev). Run `php artisan rustpdf:snapshot pdf.invoice --data=... --from=dompdf` for each template. Commit the `.dompdf.json` files.
2. Run `--from=rustpdf` for the same templates. Commit the `.rustpdf.json` files.
3. Run with `--check`. Failures against the dompdf baseline are the migration to-do list. Fix the template or accept the difference with a reason.
4. Keep both baselines.

### Classes (internal, phase 2)

- `Snapshot\Extractor`: runs poppler, parses `-bbox-layout`.
- `Snapshot\Snapshot`: value object, JSON in and out.
- `Snapshot\Comparator`: LCS match, drift runs, tolerances, accepted differences.
- `Snapshot\Report`: the short message and the `.diff.txt`.
- `Snapshot\Raster`: PPM read, PNG read and write, pixel diff.

Plus `Testing\InteractsWithPdfSnapshots`, `Console\SnapshotCommand` and `Exceptions\SnapshotException`.

## 8. Open questions for the maintainer

1. Visual default for rustpdf: 0.5% differing pixels, as in the brief. The 0.7.1 to 0.7.2 update moved 0.66%, all of it intended fixes, and it should fail and be reviewed. Recommendation: 0.5%.
2. dompdf y tolerance: the step to the previous matched line within +-8 pt (measured max 7.1 pt), not an absolute +-25 pt, which would check almost nothing. Recommendation: step-based. Revisit with more real documents.
3. Add barryvdh/laravel-dompdf to `require-dev`? Check its Laravel 11-13 and PHP 8.2+ range first; if it lags a Laravel version, run the dompdf tests only in the matrix cells it supports.
4. dompdf text check: characters per page plus 90% line match, since reading order differs. Recommendation: accept, and say so in the docs.
5. Stale accepted entries: warning by default, failure with `--strict`. Recommendation: yes.
6. Fail on missing snapshot when `CI` is set. Recommendation: yes.
7. Parse `-bbox-layout` and not `-tsv`. Recommendation: yes (wider poppler support).
8. Visual snapshots at 72 dpi only? Higher dpi gives bigger PNGs in the repo. Recommendation: 72 dpi, option `dpi` later if asked.
9. Where the snapshots live: `tests/__snapshots__/rustpdf`. Recommendation: yes, one config key.
10. Should `rustpdf:try` print the same structural diff against dompdf? Recommendation: later, out of scope.

## 9. Measurements

Pairs render the same HTML (a real application report; no document text is stored here).

- dompdf 3.1.4: `bench-results-release-0.7.1/shared/<case>/dompdf.pdf`
- rustpdf 0.7.2: `bench-results-0.7.2/shared/<case>/rustpdf-0.7.2.pdf`
- rustpdf 0.7.1: `bench-results-release-0.7.1/shared/<case>/rustpdf-0.7.1.pdf`

Package defaults (`line_height` dompdf, `box_sizing` dompdf). A4 on both sides. Lines per page come from `pdftotext -bbox-layout`, matched per page by an LCS diff (`difflib`) on whitespace-normalised line text.

### Pages and lines

| Case | Pages dompdf / rustpdf | Lines dompdf / rustpdf | Matched by text | First and last line match |
|---|---|---|---|---|
| pequeno | 4 / 4 | 103 / 101 | 96 (93.2% / 95.0%) | 4/4 and 4/4 pages |
| tipico | 31 / 31 | 1160 / 1145 | 1100 (94.8% / 96.1%) | 31/31 and 31/31 pages |
| itens-longos | 6 / 14 | 210 / 407 on the pages in common | 66 (31.4% / 16.2%); whole document 168 (80% of dompdf, 17.7% of rustpdf) | 3/6 and 1/6 pages |

For itens-longos dompdf drops content (210 lines against 948 in rustpdf over the whole document), so this pair is a real difference and its positions are not comparable. Page breaks and line text fail correctly on it.

Lines that differ by text are mostly one line in one PDF that is two lines in the other: 3 blocks (pequeno), 32 (tipico). Characters per page are identical on every page of pequeno and tipico. Words are not (word splits differ).

### dompdf vs rustpdf 0.7.2, matched lines (pt)

| Case | Metric | median | p90 | p99 | max |
|---|---|---|---|---|---|
| pequeno | abs dx | 0.00 | 2.05 | 11.00 | 11.00 |
| pequeno | abs dy (yMax) | 1.33 | 15.83 | 18.35 | 18.44 |
| pequeno | abs d(line height) | 1.48 | 1.64 | 2.30 | 2.30 |
| tipico | abs dx | 0.00 | 1.85 | 11.00 | 11.00 |
| tipico | abs dy (yMax) | 4.57 | 17.27 | 21.05 | 22.05 |
| tipico | abs d(line height) | 1.48 | 1.64 | 2.30 | 2.30 |

- Share within 1.5 pt: dx 82% (pequeno) and 86% (tipico); dy 51% and 34%.
- dy is cumulative: the signed difference runs 0 to -0.8 pt in the first block of a page and reaches -15 to -19 pt near the bottom, then returns to 0 on the next page.
- Step between consecutive matched lines, abs d(dy): median 0.19, p90 1.9 to 2.1, p99 6.8 to 6.9, max 7.1.
- Line height (poppler box) differs by a constant about 1.5 pt: font metrics, not layout. Not compared.

### rustpdf 0.7.1 vs 0.7.2 (a real minor update)

| Case | Lines matched by text | abs dx p90 / p99 / max | abs dy | Page breaks |
|---|---|---|---|---|
| pequeno | 101 of 101 | 0.75 / 2.25 / 2.25 | 0 | same |
| tipico | 1145 of 1145 | 0.75 / 2.25 / 2.25 | 0 | same |
| itens-longos | 948 of 948 | 0.75 / 0.75 / 2.25 | 0 | same |

Render to render, the same binary is exact, so this is the useful figure: an engine update moved lines horizontally by up to 2.25 pt and left text, y and page breaks alone.

### Visual, pequeno page 1, `pdftoppm -r 72` (596 x 842)

| Pair | Share of pixels differing (any channel > 16) | RMSE (0..1) |
|---|---|---|
| dompdf vs rustpdf 0.7.2 | 3.05% | 0.055 |
| rustpdf 0.7.1 vs 0.7.2 | 0.66% | 0.043 |

About 33% of the pixels of the dompdf page are not white.

### Commands

```
pdftotext -bbox-layout file.pdf -        # lines and words with xMin yMin xMax yMax
pdftotext -tsv file.pdf -                # exists in poppler 26.12
pdfinfo file.pdf                         # pages and page size
pdftoppm -r 72 -f 1 -l 1 -singlefile file.pdf out   # writes out.ppm
```

The matching and statistics were a throwaway Python script (difflib, no third-party packages).
