//! A small CSS tokenizer: just enough to find `url(...)` references, to know which of them sit
//! inside `@font-face`, and to rewrite them. It is not a CSS parser. It understands comments,
//! strings (with escapes), `url(...)` with and without quotes, `@font-face { ... }` blocks and
//! `@import ...;` statements (whose URLs are skipped: fulgur resolves `@import` itself).

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UrlRef {
    /// Byte span of the whole `url(...)` token in the source.
    pub start: usize,
    pub end: usize,
    /// The URL with quotes and simple escapes removed.
    pub value: String,
    /// Index into [`Scan::font_faces`] when the URL is inside an `@font-face` block.
    pub font_face: Option<usize>,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FontFace {
    /// The `font-family` declared in the block, unquoted.
    pub family: Option<String>,
}

#[derive(Debug, Default)]
pub struct Scan {
    pub urls: Vec<UrlRef>,
    pub font_faces: Vec<FontFace>,
}

fn is_ident_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b >= 0x80
}

fn starts_with_ci(hay: &[u8], at: usize, needle: &str) -> bool {
    hay.len() >= at + needle.len() && hay[at..at + needle.len()].eq_ignore_ascii_case(needle.as_bytes())
}

/// Read a quoted string starting at `i` (which points at the quote). Returns (value, index after the closing quote).
fn read_string(src: &str, i: usize) -> (String, usize) {
    let b = src.as_bytes();
    let quote = b[i];
    let mut out = String::new();
    let mut j = i + 1;
    let mut run = j;
    while j < b.len() {
        match b[j] {
            c if c == quote => {
                out.push_str(&src[run..j]);
                return (out, j + 1);
            }
            b'\\' if j + 1 < b.len() => {
                out.push_str(&src[run..j]);
                // Skip the backslash, keep the escaped char literally (hex escapes are not decoded).
                let ch = src[j + 1..].chars().next().unwrap();
                if ch != '\n' {
                    out.push(ch);
                }
                j += 1 + ch.len_utf8();
                run = j;
            }
            b'\n' => {
                // Unterminated string: CSS ends it at the newline.
                out.push_str(&src[run..j]);
                return (out, j);
            }
            _ => j += 1,
        }
    }
    out.push_str(&src[run..]);
    (out, b.len())
}

/// Try to read `url(...)` at `i`. Returns (value, index after the `)`).
fn read_url(src: &str, i: usize) -> Option<(String, usize)> {
    let b = src.as_bytes();
    let mut j = i + 4; // after "url("
    while j < b.len() && b[j].is_ascii_whitespace() {
        j += 1;
    }
    if j >= b.len() {
        return None;
    }
    let (value, mut k) = if b[j] == b'"' || b[j] == b'\'' {
        read_string(src, j)
    } else {
        let start = j;
        let mut out = String::new();
        let mut run = start;
        while j < b.len() && b[j] != b')' {
            if b[j] == b'\\' && j + 1 < b.len() {
                out.push_str(&src[run..j]);
                let ch = src[j + 1..].chars().next().unwrap();
                out.push(ch);
                j += 1 + ch.len_utf8();
                run = j;
            } else {
                j += 1;
            }
        }
        out.push_str(&src[run..j]);
        (out.trim_end().to_string(), j)
    };
    while k < b.len() && b[k].is_ascii_whitespace() {
        k += 1;
    }
    if k < b.len() && b[k] == b')' {
        Some((value, k + 1))
    } else {
        None
    }
}

/// Read the value of a declaration starting at `i` up to `;` or `}`.
fn read_declaration_value(src: &str, mut i: usize) -> (String, usize) {
    let b = src.as_bytes();
    while i < b.len() && (b[i].is_ascii_whitespace() || b[i] == b':') {
        i += 1;
    }
    if i < b.len() && (b[i] == b'"' || b[i] == b'\'') {
        let (v, end) = read_string(src, i);
        return (v, end);
    }
    let start = i;
    while i < b.len() && b[i] != b';' && b[i] != b'}' {
        i += 1;
    }
    (src[start..i].trim().to_string(), i)
}

pub fn scan(src: &str) -> Scan {
    let b = src.as_bytes();
    let mut out = Scan::default();
    let mut i = 0;
    let mut depth = 0usize;
    let mut pending_font_face = false;
    let mut in_import = false;
    // (block depth, font-face index) of the innermost @font-face block we are inside.
    let mut font_face: Option<(usize, usize)> = None;

    while i < b.len() {
        match b[i] {
            b'/' if b.get(i + 1) == Some(&b'*') => {
                i = src[i + 2..].find("*/").map(|p| i + 2 + p + 2).unwrap_or(b.len());
            }
            b'"' | b'\'' => {
                let (_, next) = read_string(src, i);
                i = next;
            }
            b'{' => {
                depth += 1;
                if pending_font_face {
                    pending_font_face = false;
                    out.font_faces.push(FontFace::default());
                    font_face = Some((depth, out.font_faces.len() - 1));
                }
                i += 1;
            }
            b'}' => {
                if let Some((d, _)) = font_face {
                    if d == depth {
                        font_face = None;
                    }
                }
                depth = depth.saturating_sub(1);
                in_import = false;
                i += 1;
            }
            b';' => {
                in_import = false;
                i += 1;
            }
            b'@' => {
                if starts_with_ci(b, i, "@font-face") && !b.get(i + 10).is_some_and(|c| is_ident_byte(*c)) {
                    pending_font_face = true;
                    i += 10;
                } else if starts_with_ci(b, i, "@import") && !b.get(i + 7).is_some_and(|c| is_ident_byte(*c)) {
                    in_import = true;
                    i += 7;
                } else {
                    i += 1;
                }
            }
            c if (c == b'u' || c == b'U')
                && starts_with_ci(b, i, "url(")
                && (i == 0 || !is_ident_byte(b[i - 1])) =>
            {
                match read_url(src, i) {
                    Some((value, end)) => {
                        if !in_import {
                            out.urls.push(UrlRef {
                                start: i,
                                end,
                                value,
                                font_face: font_face.map(|(_, idx)| idx),
                            });
                        }
                        i = end;
                    }
                    None => i += 4,
                }
            }
            c if (c == b'f' || c == b'F')
                && font_face.is_some_and(|(d, _)| d == depth)
                && starts_with_ci(b, i, "font-family")
                && (i == 0 || !is_ident_byte(b[i - 1]))
                && !b.get(i + 11).is_some_and(|c| is_ident_byte(*c)) =>
            {
                let (value, end) = read_declaration_value(src, i + 11);
                if let Some((_, idx)) = font_face {
                    out.font_faces[idx].family = Some(value.trim_matches(|c| c == '"' || c == '\'').trim().to_string());
                }
                i = end;
            }
            _ => i += 1,
        }
    }
    out
}

/// Replace URLs: `f` receives each [`UrlRef`] and returns the new URL value, or `None` to keep it.
/// Replaced references are written as `url("...")`.
pub fn rewrite(src: &str, urls: &[UrlRef], mut f: impl FnMut(&UrlRef) -> Option<String>) -> String {
    let mut out = String::with_capacity(src.len());
    let mut last = 0;
    for u in urls {
        if let Some(new) = f(u) {
            out.push_str(&src[last..u.start]);
            out.push_str("url(\"");
            for ch in new.chars() {
                match ch {
                    '"' | '\\' => {
                        out.push('\\');
                        out.push(ch);
                    }
                    '\n' | '\r' => out.push(' '),
                    _ => out.push(ch),
                }
            }
            out.push_str("\")");
            last = u.end;
        }
    }
    out.push_str(&src[last..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn values(css: &str) -> Vec<String> {
        scan(css).urls.into_iter().map(|u| u.value).collect()
    }

    #[test]
    fn finds_quoted_unquoted_and_spaced_urls() {
        let css = r#"a{background:url(a.png)} b{background: URL( "b b.png" )} c{background:url('c.png') no-repeat}"#;
        assert_eq!(values(css), ["a.png", "b b.png", "c.png"]);
    }

    #[test]
    fn data_uris_keep_their_content() {
        let css = r#"a{background:url(data:image/png;base64,AAA=)} b{background:url("data:image/svg+xml;utf8,<svg xmlns='x'/>")}"#;
        assert_eq!(values(css), ["data:image/png;base64,AAA=", "data:image/svg+xml;utf8,<svg xmlns='x'/>"]);
    }

    #[test]
    fn ignores_comments_strings_and_lookalikes() {
        let css = r#"/* url(x.png) */ a{content:"url(y.png)"; background:url(z.png); mask: myurl(w.png)}"#;
        assert_eq!(values(css), ["z.png"]);
    }

    #[test]
    fn handles_escapes_and_parens_in_quotes() {
        let css = r#"a{background:url("a\"b).png")} b{background:url(c\ d.png)}"#;
        assert_eq!(values(css), ["a\"b).png", "c d.png"]);
    }

    #[test]
    fn marks_font_face_urls_and_family() {
        let css = r#"
          @font-face { font-family: "My Font"; src: url(a.woff2) format("woff2"), url('a.ttf') format("truetype"); }
          p { background: url(img.png); }
          @FONT-FACE { src: url(b.ttf); font-family: Other }
        "#;
        let s = scan(css);
        let v: Vec<_> = s.urls.iter().map(|u| (u.value.as_str(), u.font_face)).collect();
        assert_eq!(v, [("a.woff2", Some(0)), ("a.ttf", Some(0)), ("img.png", None), ("b.ttf", Some(1))]);
        assert_eq!(s.font_faces[0].family.as_deref(), Some("My Font"));
        assert_eq!(s.font_faces[1].family.as_deref(), Some("Other"));
    }

    #[test]
    fn font_face_inside_media_is_still_found() {
        let css = "@media print { @font-face { font-family: X; src: url(x.ttf) } .a { background: url(i.png) } }";
        let s = scan(css);
        let v: Vec<_> = s.urls.iter().map(|u| (u.value.as_str(), u.font_face)).collect();
        assert_eq!(v, [("x.ttf", Some(0)), ("i.png", None)]);
    }

    #[test]
    fn import_urls_are_skipped() {
        let css = r#"@import url("other.css") screen; a{background:url(i.png)}"#;
        assert_eq!(values(css), ["i.png"]);
    }

    #[test]
    fn unterminated_url_does_not_panic() {
        assert!(values("a{background:url(abc").is_empty());
        assert!(values("a{background:url(").is_empty());
        assert!(values("a{background:url(\"abc").is_empty());
    }

    #[test]
    fn multibyte_text_is_safe() {
        let css = "/* Relatório – ação */ a::before{content:\"São Paulo\"; background:url(áé.png)}";
        assert_eq!(values(css), ["áé.png"]);
    }

    #[test]
    fn rewrite_replaces_only_selected_urls() {
        let css = "a{background:url(a.png)} b{background:url(\"data:x\")} c{background:url(c.png)}";
        let s = scan(css);
        let out = rewrite(css, &s.urls, |u| (!u.value.starts_with("data:")).then(|| format!("x/{}", u.value)));
        assert_eq!(out, "a{background:url(\"x/a.png\")} b{background:url(\"data:x\")} c{background:url(\"x/c.png\")}");
    }

    #[test]
    fn rewrite_escapes_quotes() {
        let css = "a{background:url(a.png)}";
        let s = scan(css);
        assert_eq!(rewrite(css, &s.urls, |_| Some("q\"z".into())), "a{background:url(\"q\\\"z\")}");
    }
}
