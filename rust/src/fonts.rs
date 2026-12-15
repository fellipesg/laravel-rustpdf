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
const LIBERATION_FACES: &[&[u8]] = liberation![
    "LiberationSans-Regular",
    "LiberationSans-Bold",
    "LiberationSans-Italic",
    "LiberationSans-BoldItalic"
];

const SANS_FACES: &[&[u8]] = dejavu![
    "DejaVuSans",
    "DejaVuSans-Bold",
    "DejaVuSans-Oblique",
    "DejaVuSans-BoldOblique"
];
const SERIF_FACES: &[&[u8]] = dejavu![
    "DejaVuSerif",
    "DejaVuSerif-Bold",
    "DejaVuSerif-Italic",
    "DejaVuSerif-BoldItalic"
];
const MONO_FACES: &[&[u8]] = dejavu![
    "DejaVuSansMono",
    "DejaVuSansMono-Bold",
    "DejaVuSansMono-Oblique",
    "DejaVuSansMono-BoldOblique"
];

/// Elements whose user-agent style asks for a monospace font (`-moz-fixed`).
const MONO_TAGS: &[&str] = &[
    "<pre",
    "<code",
    "<kbd",
    "<samp",
    "<tt",
    "<listing",
    "<plaintext",
    "<xmp",
];

/// CSS that gives the document its default family and the monospace elements theirs. `:where()`
/// keeps the specificity at zero, so any rule the author wrote wins.
pub const MONO_ELEMENTS_CSS: &str =
    ":where(pre,code,kbd,samp,tt,listing,plaintext,xmp){font-family:\"DejaVu Sans Mono\"}";

fn mentions(haystack_lower: &str, needle: &str) -> bool {
    haystack_lower.contains(needle)
}

/// Whether `lower` (lower-case HTML plus CSS) can ask for a bold face: `font-weight`, `bold`, the `font`
/// shorthand, or an element the user-agent sheet makes bold (`b`, `strong`, `th`, `h1`..`h6`). A superset
/// on purpose: a false positive only registers a face the page does not draw.
fn may_need_bold(lower: &str) -> bool {
    [
        "font-weight",
        "bold",
        "font:",
        "<strong",
        "<th",
        "<h1",
        "<h2",
        "<h3",
        "<h4",
        "<h5",
        "<h6",
    ]
    .iter()
    .any(|t| lower.contains(t))
        || has_tag(lower, "<b")
}

/// Same for an italic or oblique face: `font-style`, `italic`, `oblique`, the `font` shorthand, and `i`, `em`,
/// `cite`, `var`, `dfn`, `address`.
fn may_need_italic(lower: &str) -> bool {
    [
        "font-style",
        "italic",
        "oblique",
        "font:",
        "<em",
        "<cite",
        "<var",
        "<dfn",
        "<address",
    ]
    .iter()
    .any(|t| lower.contains(t))
        || has_tag(lower, "<i")
}

/// `<b>`, `<b class=..>`, `<b/>` but not `<body>` or `<br>`.
fn has_tag(lower: &str, open: &str) -> bool {
    let mut from = 0;
    while let Some(p) = lower[from..].find(open) {
        let end = from + p + open.len();
        match lower.as_bytes().get(end) {
            Some(b'>' | b' ' | b'\t' | b'\n' | b'\r' | b'/' | b'\x0c') | None => return true,
            _ => from = end,
        }
    }
    false
}

/// Register the embedded fonts the document can need and return how many faces were added. The regular
/// face of Sans is always registered (it is the default and the last fallback); Serif, Mono and Liberation
/// Sans only when the final HTML (with linked CSS inlined and generic keywords rewritten) or `extra` names
/// them, and the bold, italic and bold italic faces of each family only when the text can ask for them.
/// Every face skipped is 0.6-0.7 MB that is neither copied nor parsed.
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
    let bold = may_need_bold(&text);
    let italic = may_need_italic(&text);
    let mut n = 0;
    for set in sets {
        // Each set is [regular, bold, italic or oblique, bold italic or oblique].
        for (i, data) in set.iter().enumerate() {
            let wanted = match i {
                0 => true,
                1 => bold,
                2 => italic,
                _ => bold && italic,
            };
            if wanted && bundle.add_font_bytes(data.to_vec()).is_ok() {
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

    const ALL: &str = "<b>x</b><i>y</i>";

    #[test]
    fn the_regular_sans_is_always_registered_and_the_rest_on_demand() {
        let mut b = AssetBundle::new();
        assert_eq!(register(&mut b, "<p>x</p>", &[]), 1);
        let mut b = AssetBundle::new();
        assert_eq!(
            register(&mut b, "<p style='font-family:\"DejaVu Serif\"'>x</p>", &[]),
            2
        );
        let mut b = AssetBundle::new();
        assert_eq!(register(&mut b, "<pre>x</pre>", &[]), 2);
        let mut b = AssetBundle::new();
        assert_eq!(register(&mut b, "<p>x</p>", &["DejaVu Serif"]), 2);
    }

    #[test]
    fn bold_and_italic_faces_follow_the_text() {
        let count = |html: &str| register(&mut AssetBundle::new(), html, &[]);
        assert_eq!(count("<p>x</p><br><body>"), 1);
        assert_eq!(count("<b>x</b>"), 2);
        assert_eq!(count("<p style='font-weight:600'>x</p>"), 2);
        assert_eq!(count("<h1>x</h1>"), 2);
        assert_eq!(count("<table><tr><th>x</th></tr></table>"), 2);
        assert_eq!(count("<i>x</i>"), 2);
        assert_eq!(count("<p style='font-style:oblique'>x</p>"), 2);
        assert_eq!(count("<address>x</address>"), 2);
        assert_eq!(count("<b>x</b><i>y</i>"), 4);
        assert_eq!(count("<p style='font:bold italic 12px serif'>x</p>"), 4);
        assert_eq!(count("<p class=bold>x</p>"), 2);
    }

    #[test]
    fn all_embedded_faces_decode() {
        let mut b = AssetBundle::new();
        assert_eq!(
            register(
                &mut b,
                &format!("<pre style='font-family:\"DejaVu Serif\"'>{ALL}</pre>"),
                &[]
            ),
            12
        );
    }

    #[test]
    fn liberation_sans_is_registered_only_when_the_document_names_it() {
        let mut b = AssetBundle::new();
        assert_eq!(
            register(
                &mut b,
                "<p style='font-family:\"Liberation Sans\"'>x</p>",
                &[]
            ),
            2
        );
        let mut b = AssetBundle::new();
        assert_eq!(
            register(
                &mut b,
                &format!("<p style='font-family:\"Liberation Sans\"'>{ALL}</p>"),
                &[]
            ),
            8
        );
        let mut b = AssetBundle::new();
        assert_eq!(register(&mut b, "<p>x</p>", &[]), 1);
    }
}
