# Third-party notices

The `htmlpdf` binary is a single static executable. This file lists the third-party material compiled into it. htmlpdf itself is MIT-licensed (see `LICENSE`).

## Fonts: DejaVu

DejaVu Sans, DejaVu Serif and DejaVu Sans Mono are embedded in the binary as the default fonts. The full licence text is in `assets/fonts/dejavu/LICENSE-DejaVu.txt` (shipped in the Docker image as `/licenses/LICENSE-DejaVu.txt`).

In short: the fonts are derived from Bitstream Vera (Copyright (c) 2003 Bitstream, Inc.) and Arev (Copyright (c) 2006 Tavmjong Bah); the DejaVu changes are in the public domain. The licence permits use, copying, embedding, modification and redistribution, including inside a larger software package, provided that:

- the copyright and permission notices are included in all copies of the fonts;
- modified fonts are renamed so they do not contain "Bitstream", "Vera", "Tavmjong Bah" or "Arev";
- the fonts are not sold by themselves;
- the names of the GNOME Foundation, Bitstream and Tavmjong Bah are not used to promote the software without written permission.

The fonts are provided "as is", without warranty. The licence file is authoritative.

## Fonts: Liberation Sans

Liberation Sans 2.1.5 (Regular, Bold, Italic, Bold Italic; Copyright (c) 2012 Red Hat, Inc., with Reserved Font Name Liberation; digitized data (c) 2010 Google Corporation) is embedded unmodified and drawn for the named families `Helvetica`, `Arial` and `Helvetica Neue`, whose metrics it matches. It is licensed under the SIL Open Font License 1.1; the full text is in `assets/fonts/liberation/LICENSE-Liberation.txt` (shipped in the Docker image as `/licenses/LICENSE-Liberation.txt`).

In short: the fonts may be used, embedded and redistributed with software (MIT included) as long as they are not sold by themselves, the copyright notice and licence are kept with them, and modified versions do not use the Reserved Font Name. htmlpdf does not modify the fonts. The licence does not apply to documents made with the fonts (the PDFs htmlpdf writes embed subsets of them). The licence file is authoritative.

## Rust crates

All dependencies are compiled in statically. The exact set and versions are pinned in `Cargo.lock`. By declared licence, they are almost entirely MIT, Apache-2.0, BSD-2/3-Clause, Zlib, ISC, Unlicense, Unicode-3.0 or combinations of these ("MIT OR Apache-2.0" being the most common). Each crate's licence text is in its published source on crates.io.

Where a crate offers a choice of licences, htmlpdf uses it under the permissive option (for example MIT).

### MPL-2.0 crates (Stylo and related Servo crates)

These crates are licensed under the Mozilla Public License 2.0 (https://www.mozilla.org/MPL/2.0/). They are used **unmodified**, exactly as published on crates.io, and their source is available there at the versions below (from `Cargo.lock`):

| Crate | Version |
| --- | --- |
| stylo | 0.8.0 |
| stylo_atoms | 0.8.0 |
| stylo_config | 0.8.0 |
| stylo_derive | 0.8.0 |
| stylo_dom | 0.8.0 |
| stylo_static_prefs | 0.8.0 |
| stylo_traits | 0.8.0 |
| selectors | 0.32.0 |
| cssparser | 0.35.0 and 0.37.0 |
| cssparser-macros | 0.6.1 and 0.7.1 |
| app_units | 0.7.8 |
| dtoa-short | 0.3.5 |
| to_shmem | 0.2.0 |
| to_shmem_derive | 0.1.0 |
| uluru | 3.1.0 |

Source: `https://crates.io/crates/<name>` (for example https://crates.io/crates/stylo). MPL-2.0 applies to those files only; it does not extend to the rest of htmlpdf.

(`stylo_taffy` 0.2.0 is "MIT OR Apache-2.0 OR MPL-2.0" and is used under MIT.)

## fulgur-blitz (patched, vendored)

`fulgur-blitz` 0.41.0 (MIT OR Apache-2.0) is vendored in `patches/fulgur-blitz/` with htmlpdf's modifications and wired in through `[patch.crates-io]` in `Cargo.toml`. Its licence applies to those files; the modifications are offered under the same terms. Upstream source and licence: https://crates.io/crates/fulgur-blitz.
