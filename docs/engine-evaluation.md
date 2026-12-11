# Engine evaluation

Date: 2026-12-09. Candidates checked against crates.io, their GitHub repositories and docs, and a hands-on probe (fulgur and ironpress only).

## TL;DR

**Recommendation: fulgur 0.41**, wrapped behind our own `htmlpdf` CLI so the engine can be swapped later.

fulgur is the only candidate that rendered our probe correctly: a 20,000-row table split into 514 pages with the header row repeated and `Página X de 514` in the footer, in 12 s. ironpress (the other serious option) **silently dropped rows** whenever the document has a `page-break-before: always` after a table, which is the most common dompdf pattern there is.

fulgur's real gaps for Laravel documents are `border-collapse: collapse` (not supported, borders draw doubled), a margin-box alignment bug (no default `text-align` / `vertical-align`; see the correction at the end), and memory that grows with page count. All three are documented upstream; we document them in `docs/css-support.md`.

## Candidates

| | fulgur | ironpress | hyper-render | pdf_oxide (`html_css`) |
|---|---|---|---|---|
| Version | 0.41.0 (2026-11-01) | 1.7.0 (2026-09-16) | 0.2.2 (2026-01-30) | 0.3.78 (2026-09-08) |
| License | MIT OR Apache-2.0 | MIT | MIT OR Apache-2.0 | MIT OR Apache-2.0 |
| Engine | Blitz (html5ever + Stylo + Taffy) + Krilla | **Own engine** (html5ever + own cascade/layout), PDF 1.4 writer | Blitz + Vello/Krilla | **Own engine** (own HTML/CSS parser, Taffy glue) |
| Activity | Very active: ~100 commits in the last 3 weeks, release every few weeks. Effectively one maintainer (3,349 of ~3,500 commits) | Active: 662 + 130 commits from two main authors, last push 2026-11 | 23 commits over 3 days in Jan 2026, nothing since | Very active, but the project is a PDF *extraction* library; HTML→PDF is one module added in 0.3.35 |
| Pagination | Yes, the core design goal | Yes | **No**: renders a viewport, not pages | Yes (`paginate` module) |
| Prebuilt CLI | Yes (linux gnu x64/arm64, linux musl x64, macOS) | No CLI binary; C library releases only (`cargo install` for CLI) | No | No |
| API stability | 0.x, breaking changes allowed each minor | 1.x | 0.x | 0.x |

Note: the brief described all four as Blitz-based. Only fulgur and hyper-render are. ironpress and pdf_oxide have their own layout engines.

**Dropped early:**
- **hyper-render**: abandoned weekend project, and it does not paginate at all.
- **pdf_oxide**: HTML/CSS is a side module of a large extraction library (OCR, signatures, XFA…). We would pull a huge dependency for its least mature feature.

## Paged media support (from docs)

| Feature | fulgur (Blitz engine) | ironpress |
|---|---|---|
| `@page` size / margins | Supported (A3–A5, B4/B5, letter, legal, ledger, explicit sizes, landscape) | Supported |
| `@page :first/:left/:right`, named pages | Partial: margin boxes ignore their default alignment (not page-specific) | Supported (+ `:blank`, compound selectors) |
| Margin boxes + `counter(page)` / `counter(pages)` | Supported | Supported |
| Running elements `position: running()` | Partial: also painted in the body | Supported per docs |
| `string-set` / `string()` | Partial (no `counter()` inside) | Supported per docs |
| `break-*` / `page-break-*`, orphans/widows | Supported | Supported per docs, **broken in practice (see probe)** |
| `thead` repeated across pages | Supported | Supported per docs |
| `border-collapse: collapse` | **Not supported** (upstream Blitz gap, DioxusLabs/blitz#386) | Supported |
| Nested tables across pages | Not split (overflows) | Unknown |
| `position: fixed` (dompdf-style headers) | Not documented, to be tested | Supported per docs |
| Flexbox / grid | Yes (Taffy) | Yes |
| Fonts | TTF/OTF/TTC/WOFF2, subsetting | TTF, subsetting, CJK packs |
| Images | PNG/JPEG/GIF, inline SVG | PNG/JPEG, SVG |
| Streaming output | Not in the default engine (only in the experimental "Raikiri" engine) | Yes (`convert_to_writer`) |
| Asset loading | Offline by design: fonts/images passed explicitly (`-f`, `-i name=path`) | `base_path` / `resource_root`, optional remote fetching |

## Hands-on probe

`docs/engine-evaluation/` holds the fixtures and `run.sh` (Docker, `rust:1-trixie`, arm64). `probe.html` combines the things a typical Laravel report uses: `@page` margin boxes with accents and `Página X de Y`, a flex row, a grid row, a 120-row `border-collapse` table with a `thead`, zebra rows, and a `page-break-before: always` section after the table. `big.html` is the same with 20,000 rows.

| Run | fulgur 0.41 | ironpress 1.7 |
|---|---|---|
| minimal (200-row plain table) | 5 pages, 0.06 s, 19 MB | 6 pages, 0.37 s, 27 MB |
| probe (120 rows) | 5 pages, all rows, 0.09 s, 25 MB | **2 pages, rows 38–120 missing**, 0.37 s, 29 MB |
| big (20,000 rows) | **514 pages, all rows, 12.4 s, 727 MB RSS**, 2.9 MB PDF | **2 pages (stops at row 37), 443–498 s, 776 MB RSS** |

Times are wall time inside Docker on an Apple Silicon Mac; RSS is the engine process's peak. These are not benchmark numbers (the real harness comes later), only a sanity check.

### ironpress: rows silently dropped

Bisecting `probe.html` (removing one feature at a time):

| Variant | Pages | Last row rendered |
|---|---|---|
| without flex/grid | 2 | 43 |
| without margin boxes | 2 | 37 |
| without `border-collapse` | 2 | 32 |
| without zebra rows | 2 | 37 |
| **without `page-break-before: always`** | **4** | **120** |

A forced page break anywhere after a long table makes ironpress stop the table at the end of the first page and throw away the rest, with exit code 0 and no warning. dompdf templates use `.page-break { page-break-after: always }` constantly, so for a dompdf drop-in this is disqualifying until fixed upstream. (It would be worth an upstream issue. I have not filed one; that's your call.)

It is also far slower on large documents: 443–498 s for 20,000 rows across two runs, versus 12 s.

### fulgur: what we saw

- Table split correctly over 514 pages, `thead` repeated on every page, `Página 514 de 514` correct, UTF-8 accents correct in body and margin boxes.
- `@top-center` rendered at the top **left** and `@bottom-right` at the bottom **left**. At the time this was attributed to a `:right`-page bug; see the 2026-12-11 correction at the end.
- `border-collapse: collapse` ignored: inner borders draw twice (visibly thicker).
- It printed `ERROR: Unexpected token` on stderr for the probe, yet produced a correct PDF. Probably a CSS parse warning from something in the stylesheet; needs to be tracked down, because our CLI has to tell warnings from real errors.
- The prebuilt Linux gnu binaries need **glibc ≥ 2.39** (they fail on Debian 12 / Ubuntu 22.04). We should build our own `htmlpdf` and link it statically against musl in any case.

## Risks with fulgur

1. **Memory grows with document size.** 727 MB for 514 pages, roughly 1.4 MB per page. That memory is in the Rust process, so PHP memory stays flat (criterion 2 holds for PHP), but the server still pays for it. Mitigations to explore: a `page-break`-based chunking mode in our CLI (render sections, then concatenate the PDFs), and fulgur's streaming engine (Raikiri) once it becomes the default.
2. **Bus factor of one.** Almost every commit comes from one maintainer. Our CLI wrapper keeps the engine replaceable.
3. **0.x API.** Pin the exact minor (`fulgur = "=0.41"`) and upgrade deliberately.
4. **Asset model differs from dompdf.** dompdf resolves `<img src>` and `@font-face` URLs against `chroot`/base path; fulgur wants assets registered up front. Our CLI has to scan the HTML (or hook the resolver) and register local files under `base_path`. Remote URLs (`isRemoteEnabled`) need a decision.
5. **`border-collapse`** is very common in invoices. Until Blitz lands it, we document it in `docs/css-support.md`.

## Recommendation

Use **fulgur 0.41**, called as a Rust library from our own `htmlpdf` binary (not by shelling out to `fulgur-cli`), so we control options, the asset resolution, error codes and the static build.

Keep ironpress as the fallback to watch: it has the better CSS coverage on paper (`border-collapse`, `position: fixed`, `:right` pages) and a stable C ABI that would suit the FFI phase. If the pagination bug gets fixed, it is worth re-running this probe.

## Addendum: fulgur vs dompdf vs wkhtmltopdf (quick check)

Same `probe.html` with 120, 2,000 and 20,000 rows, each tool in Docker on the same Mac (arm64). fulgur on `debian:trixie`; dompdf 3 (PHP 8.2, `memory_limit=-1`) and wkhtmltopdf 0.12.6 (Debian package, unpatched Qt, via `xvfb-run`) on `debian:bookworm`. Preliminary: one run each, not the benchmark harness.

| Rows | fulgur | dompdf | wkhtmltopdf |
|---|---|---|---|
| 120 | 0.15 s, 26 MB, 5 pages | 0.25 s, 49 MB, 5 pages | 0.69 s, 88 MB, 4 pages |
| 2,000 | 1.0 s, 91 MB, 53 pages | 11.2 s, 528 MB, 53 pages | 0.77 s, 101 MB, 36 pages |
| 20,000 | 12–20 s, 727 MB, 514 pages | **killed (OOM at 2.6 GB)** | 9.1 s, 251 MB, 343 pages |

Fidelity on page 1 of the probe:
- **fulgur**: flex and grid correct, `@page` margins and margin boxes rendered (wrong corner, see above).
- **dompdf**: no flex, no grid (both stack vertically), no `@page` margin boxes (no header/footer, no page count).
- **wkhtmltopdf**: grid ignored, `@page` margins and margin boxes ignored (content runs edge to edge), and its default smart shrinking scales the page down, which is why it produces fewer pages. The project has been archived since 2023 (Qt WebKit from ~2012).

## Correction, 2026-12-11: margin-box placement

Earlier sections call the margin-box problem a bug on `:right` pages. That is wrong. It happens on every page, and the cause is that fulgur 0.41 does not apply the default alignment of margin boxes (CSS Paged Media 3): text is always drawn at the top-left of its box, so `@top-center` shows at the left edge of its third, `@bottom-right` at the left, top boxes at the very top of the paper and bottom boxes too low. The box rectangles themselves are computed correctly. Adding `text-align` in the rule worked around the horizontal part; `vertical-align` in the rule had no effect. The vendored fulgur-blitz now applies the defaults and honours an author `vertical-align` (`rust/patches/README.md`); positions match Chromium to about 1.5 pt. The earlier text is left as written.
