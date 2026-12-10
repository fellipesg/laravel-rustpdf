# Viability bar

The project (a Laravel package that renders PDFs through our `htmlpdf` binary, which wraps the fulgur 0.41 engine) is worth shipping only if it **beats both wkhtmltopdf and dompdf**, the two engines Laravel users actually run, on three things.

## The criteria, in plain words

1. **Speed.** Rendering a document takes less time than with wkhtmltopdf and with dompdf.
2. **Styles and complex rendering.** You can include your styles the way you already write them (a linked compiled stylesheet, Tailwind, flexbox, grid, custom fonts, images, `@layer`, CSS variables, `oklch()`) and the PDF looks like the page does in a browser.
3. **Page breaks.** Content breaks across pages the way CSS says it should: `break-before/after: page`, `break-inside: avoid`, headings that stay with their text, repeating table headers, rows that do not split, `orphans`/`widows`, and the dompdf `page-break-after: always` idiom.

Chrome is not a competitor, it is the **reference**: the right answer for a check is whatever Chrome does. A check that Chrome fails is a broken check and must be fixed (the evaluator prints `BROKEN CHECK` for it), except when Chrome cannot render the fixture at all (marked `chrome_exempt` in the check file).

## The rules (exact)

All numbers come from `benchmarks/results/` and `benchmarks/checks/`; `benchmarks/report.php` computes them and writes them at the top of `benchmarks/RESULTS.md` ("Viability scorecard"). For each rival R in {wkhtmltopdf, dompdf} and each criterion the verdict is **BEATS**, **TIES**, **LOSES** or **MIXED**. The bar is met only if every cell is BEATS.

- **Speed.** For every fixture where htmlpdf and R both finished (status `ok`), take the ratio of median wall time htmlpdf / R. The score is the geometric mean of those ratios. BEATS if it is below 0.95, LOSES if above 1.05, TIES in between. (Failures do not count as slow or fast; they are visible in the table.) Wall time is GNU `time` around the whole process for every engine, including process start-up.
- **Styles.** Two measures, both must agree. (a) The share of `styles` checks passed, over all fixtures (`invoice`, `dashboard`, `fonts-images`, `tailwind`): layout checks (two columns on one line, flex rows, grid), custom font embedded, images embedded. (b) The mean page-1 RMSE against Chrome over those four fixtures (lower is closer). BEATS if htmlpdf is better on both, LOSES if worse on both, TIES if identical on both, otherwise MIXED. Content checks (accented text present, ligature text extractable) are reported but are `content`, not `styles`.
- **Page breaks.** The share of `breaks` checks passed, over all fixtures that have them (`breaks`, `report-50-gcpm`, `report-50-fixed`, `table-20k`). BEATS if htmlpdf's share is higher, LOSES if lower, TIES if equal. A fixture an engine could not render counts as all checks failed for that engine.

### How a check works

`benchmarks/checks/<fixture>.json` lists assertions, each with an `id`, a human `label`, a `criterion` (`styles`, `breaks` or `content`) and a `type`. They are evaluated on the PDF an engine produced, using only poppler: `pdftotext -layout` per page, `pdfinfo`, `pdffonts`, `pdfimages -list`. Types: `pages`, `text`, `texts`, `same_line`, `same_page`, `not_same_page`, `all_same_page`, `page_is`, `first_on_page`, `on_pages`, `lines_on_page`, `font`, `images` (the header of `benchmarks/checks/run.php` defines each). Unique markers such as `[[CARD-A-TOP]]` in `fixtures/breaks.html` make page membership unambiguous; every block there has a fixed pixel height, so where a break falls does not depend on font metrics. `fixtures/make-breaks.php` writes that file, and each check was confirmed to discriminate by removing the CSS property under test and watching Chrome's result change.

Known limits of the method: a text check sees text, not paint (a missing background or border is invisible to it; the page-1 RMSE and the montages cover that); `same_line` depends on `pdftotext -layout` grouping; the diff is page 1 only.

## How to run

```bash
scripts/rust.sh build                  # bin/htmlpdf-linux-<arch>
bash benchmarks/run.sh                 # all engines, all fixtures, 3 runs (table-20k 1 run); builds the image on first use
bash benchmarks/run.sh --fixture breaks,tailwind --runs 1      # a subset; other results are kept
bash benchmarks/tailwind/build.sh      # recompile fixtures/assets/tailwind.css after editing tailwind.html
```

Then read the top of `benchmarks/RESULTS.md`.

## Current verdict

Computed on every run and written at the top of `benchmarks/RESULTS.md` under **Viability scorecard** ("Current verdict: ..."). It is not copied here so it cannot go stale.
