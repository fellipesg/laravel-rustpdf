//! The embedded default fonts: DejaVu Sans, Serif and Sans Mono (regular, bold, italic or oblique,
//! bold italic), compiled in with `include_bytes!`. DejaVu is under the Bitstream Vera licence
//! (free to embed and redistribute, notice kept: `assets/fonts/dejavu/LICENSE-DejaVu.txt`).
//!
//! fulgur 0.41 has no API to set which family a generic keyword means, and without system fonts
//! its generic table is empty, so `sans-serif` draws nothing. The embedded fonts are therefore
//! registered under their own names and `css::rewrite_font_families` points the generic keywords
//! at them (`sans-serif` -> DejaVu Sans, `serif` -> DejaVu Serif, `monospace` -> DejaVu Sans Mono).

use crate::css::{MONO, SANS, SERIF};
use fulgur::AssetBundle;

macro_rules! dejavu {
    ($($f:literal),* $(,)?) => { &[$(include_bytes!(concat!("../assets/fonts/dejavu/", $f, ".ttf")) as &[u8]),*] };
}

macro_rules! liberation {
    ($($f:literal),* $(,)?) => { &[$(include_bytes!(concat!("../assets/fonts/liberation/", $f, ".ttf")) as &[u8]),*] };
}

/// Liberation Sans (SIL OFL 1.1, `assets/fonts/liberation/LICENSE-Liberation.txt`): drawn for the named families
/// Helvetica / Arial / Helvetica Neue, which it matches metric for metric.
const LIBERATION_FACES: &[&[u8]] = liberation!["LiberationSans-Regular", "LiberationSans-Bold", "LiberationSans-Italic", "LiberationSans-BoldItalic"];

const SANS_FACES: &[&[u8]] = dejavu!["DejaVuSans", "DejaVuSans-Bold", "DejaVuSans-Oblique", "DejaVuSans-BoldOblique"];
const SERIF_FACES: &[&[u8]] = dejavu!["DejaVuSerif", "DejaVuSerif-Bold", "DejaVuSerif-Italic", "DejaVuSerif-BoldItalic"];
const MONO_FACES: &[&[u8]] = dejavu!["DejaVuSansMono", "DejaVuSansMono-Bold", "DejaVuSansMono-Oblique", "DejaVuSansMono-BoldOblique"];

/// Elements whose user-agent style asks for a monospace font (`-moz-fixed`).
const MONO_TAGS: &[&str] = &["<pre", "<code", "<kbd", "<samp", "<tt", "<listing", "<plaintext", "<xmp"];

/// CSS that gives the document its default family and the monospace elements theirs. `:where()`
/// keeps the specificity at zero, so any rule the author wrote wins.
pub const MONO_ELEMENTS_CSS: &str = ":where(pre,code,kbd,samp,tt,listing,plaintext,xmp){font-family:\"DejaVu Sans Mono\"}";

fn mentions(haystack_lower: &str, needle: &str) -> bool {
    haystack_lower.contains(needle)
}

/// Register the embedded fonts the document can need and return how many faces were added. Sans is
/// always registered (it is the default and the last fallback); Serif and Mono only when the final
/// HTML (with linked CSS inlined and generic keywords rewritten) or `extra` names them, which keeps
/// the per-render font setup small.
pub fn register(bundle: &mut AssetBundle, html: &str, extra: &[&str]) -> usize {
    let mut text = html.to_ascii_lowercase();
    for e in extra {
        text.push('\n');
        text.push_str(&e.to_ascii_lowercase());
    }
    let mut sets: Vec<&[&[u8]]> = vec![SANS_FACES];
    if mentions(&text, &crate::css::LIBERATION_SANS.to_ascii_lowercase()) {
        sets.push(LIBERATION_FACES);
    }
    if mentions(&text, &SERIF.to_ascii_lowercase()) {
        sets.push(SERIF_FACES);
    }
    if mentions(&text, &MONO.to_ascii_lowercase()) || MONO_TAGS.iter().any(|t| mentions(&text, t)) {
        sets.push(MONO_FACES);
    }
    let mut n = 0;
    for set in sets {
        for data in set {
            if bundle.add_font_bytes(data.to_vec()).is_ok() {
                n += 1;
            }
        }
    }
    n
}

/// Whether the document has monospace elements (so [`MONO_ELEMENTS_CSS`] is needed).
pub fn has_mono_elements(html: &str) -> bool {
    let l = html.to_ascii_lowercase();
    MONO_TAGS.iter().any(|t| l.contains(t))
}

pub fn default_family() -> &'static str {
    SANS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sans_is_always_registered_and_serif_mono_on_demand() {
        let mut b = AssetBundle::new();
        assert_eq!(register(&mut b, "<p>x</p>", &[]), 4);
        let mut b = AssetBundle::new();
        assert_eq!(register(&mut b, "<p style='font-family:\"DejaVu Serif\"'>x</p>", &[]), 8);
        let mut b = AssetBundle::new();
        assert_eq!(register(&mut b, "<pre>x</pre>", &[]), 8);
        let mut b = AssetBundle::new();
        assert_eq!(register(&mut b, "<p>x</p>", &["DejaVu Serif"]), 8);
    }

    #[test]
    fn all_embedded_faces_decode() {
        let mut b = AssetBundle::new();
        assert_eq!(register(&mut b, "<pre style='font-family:\"DejaVu Serif\"'></pre>", &[]), 12);
    }

    #[test]
    fn liberation_sans_is_registered_only_when_the_document_names_it() {
        let mut b = AssetBundle::new();
        assert_eq!(register(&mut b, "<p style='font-family:\"Liberation Sans\"'>x</p>", &[]), 8);
        let mut b = AssetBundle::new();
        assert_eq!(register(&mut b, "<p>x</p>", &[]), 4);
    }
}
