//! A small CSS tokenizer: just enough to find `url(...)` references, to know which of them sit
//! inside `@font-face`, and to rewrite them. It is not a CSS parser. It understands comments,
//! strings (with escapes), `url(...)` with and without quotes, `@font-face { ... }` blocks and
//! `@import ...;` statements (reported separately in [`Scan::imports`]: a local one is left to fulgur,
//! a remote one is inlined by [`crate::assets`]).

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

/// An `@import "x";` / `@import url(x) media;` statement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportRef {
    /// Byte span of the whole statement, including the closing `;`.
    pub start: usize,
    pub end: usize,
    pub value: String,
    /// The media query list after the URL, if any.
    pub media: Option<String>,
}

#[derive(Debug, Default)]
pub struct Scan {
    pub urls: Vec<UrlRef>,
    pub font_faces: Vec<FontFace>,
    pub imports: Vec<ImportRef>,
}

/// Parse the rest of an `@import` statement whose keyword ends at `i`. `None` for forms we do not
/// handle (`layer(...)`, `supports(...)`, no URL).
fn read_import(src: &str, at: usize, mut i: usize) -> Option<ImportRef> {
    let b = src.as_bytes();
    while i < b.len() && b[i].is_ascii_whitespace() {
        i += 1;
    }
    let (value, mut j) = if starts_with_ci(b, i, "url(") {
        read_url(src, i)?
    } else if i < b.len() && (b[i] == b'"' || b[i] == b'\'') {
        read_string(src, i)
    } else {
        return None;
    };
    let rest_start = j;
    while j < b.len() && b[j] != b';' && b[j] != b'{' && b[j] != b'}' {
        j += 1;
    }
    let rest = src[rest_start..j].trim();
    let lower = rest.to_ascii_lowercase();
    if lower.contains("layer") || lower.contains("supports(") {
        return None;
    }
    let end = if j < b.len() && b[j] == b';' {
        j + 1
    } else {
        j
    };
    Some(ImportRef {
        start: at,
        end,
        value,
        media: (!rest.is_empty()).then(|| rest.to_string()),
    })
}

fn is_ident_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b >= 0x80
}

fn starts_with_ci(hay: &[u8], at: usize, needle: &str) -> bool {
    hay.len() >= at + needle.len()
        && hay[at..at + needle.len()].eq_ignore_ascii_case(needle.as_bytes())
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
    // (block depth, font-face index) of the innermost @font-face block we are inside.
    let mut font_face: Option<(usize, usize)> = None;

    while i < b.len() {
        match b[i] {
            b'/' if b.get(i + 1) == Some(&b'*') => {
                i = src[i + 2..]
                    .find("*/")
                    .map(|p| i + 2 + p + 2)
                    .unwrap_or(b.len());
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
                i += 1;
            }
            b';' => i += 1,
            b'@' => {
                if starts_with_ci(b, i, "@font-face")
                    && !b.get(i + 10).is_some_and(|c| is_ident_byte(*c))
                {
                    pending_font_face = true;
                    i += 10;
                } else if starts_with_ci(b, i, "@import")
                    && !b.get(i + 7).is_some_and(|c| is_ident_byte(*c))
                {
                    match read_import(src, i, i + 7) {
                        Some(imp) => {
                            i = imp.end.max(i + 7);
                            out.imports.push(imp);
                        }
                        None => i += 7,
                    }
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
                        out.urls.push(UrlRef {
                            start: i,
                            end,
                            value,
                            font_face: font_face.map(|(_, idx)| idx),
                        });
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
                    out.font_faces[idx].family = Some(
                        value
                            .trim_matches(|c| c == '"' || c == '\'')
                            .trim()
                            .to_string(),
                    );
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

// ---- generic font families -----------------------------------------------------------------------
//
// fulgur 0.41 only knows the fonts it was handed, and its generic-family table (`sans-serif`,
// `serif`, `monospace`, ...) stays empty unless system fonts are loaded, which a static binary cannot
// do. So a generic keyword resolves to nothing and the text is not drawn. When the embedded DejaVu
// set is on, the keywords are rewritten here into the DejaVu family names.

pub const SANS: &str = "DejaVu Sans";
pub const SERIF: &str = "DejaVu Serif";
pub const MONO: &str = "DejaVu Sans Mono";
/// Metric-compatible with Helvetica and Arial (SIL OFL 1.1): the named families `Helvetica`,
/// `Arial` and `Helvetica Neue` are drawn with it, so text wraps like the original. The generic
/// `sans-serif` stays DejaVu Sans.
pub const LIBERATION_SANS: &str = "Liberation Sans";

/// Named families that Liberation Sans replaces in a `font-family` list.
fn is_helvetica_like(unquoted_lower: &str) -> bool {
    matches!(
        unquoted_lower,
        "helvetica" | "arial" | "helvetica neue" | "liberation sans" | "arimo"
    )
}

fn generic_target(keyword: &str) -> Option<&'static str> {
    match keyword.to_ascii_lowercase().as_str() {
        "sans-serif" | "system-ui" | "ui-sans-serif" | "ui-rounded" | "cursive" | "fantasy" => {
            Some(SANS)
        }
        "serif" | "ui-serif" => Some(SERIF),
        "monospace" | "ui-monospace" | "-moz-fixed" => Some(MONO),
        _ => None,
    }
}

/// Which DejaVu family stands in for a common named family when none of the list resolves
/// (dompdf does the same with its core fonts: Times is serif, Courier is mono, the rest sans).
fn named_fallback(unquoted_lower: &str) -> Option<&'static str> {
    match unquoted_lower {
        "courier" | "courier new" | "consolas" | "menlo" | "monaco" | "lucida console"
        | "sf mono" | "sfmono-regular" | "liberation mono" | "andale mono" | "fira code"
        | "source code pro" | "roboto mono" => Some(MONO),
        "times" | "times new roman" | "georgia" | "garamond" | "palatino" | "palatino linotype"
        | "book antiqua" | "cambria" | "liberation serif" | "baskerville" => Some(SERIF),
        _ => None,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FamilyProp {
    /// `font-family`: generics are replaced and a DejaVu fallback is appended.
    Family,
    /// `font` shorthand: the family list is its tail.
    Shorthand,
    /// `--*font*` / `--*family*` custom property: generics are replaced, nothing is appended.
    Custom,
}

/// Read a declaration value starting at `k` (after the colon). Returns the end (exclusive) at `;`,
/// `}` or the end of input, or `None` when a `{` shows this was a selector, not a declaration.
fn read_value_end(src: &str, mut k: usize) -> Option<usize> {
    let b = src.as_bytes();
    let mut parens = 0usize;
    while k < b.len() {
        match b[k] {
            b'/' if b.get(k + 1) == Some(&b'*') => {
                k = src[k + 2..]
                    .find("*/")
                    .map(|p| k + 2 + p + 2)
                    .unwrap_or(b.len())
            }
            b'"' | b'\'' => k = read_string(src, k).1,
            b'(' => {
                parens += 1;
                k += 1;
            }
            b')' => {
                parens = parens.saturating_sub(1);
                k += 1;
            }
            b'{' => return None,
            b';' | b'}' if parens == 0 => return Some(k),
            _ => k += 1,
        }
    }
    Some(b.len())
}

fn unquote(s: &str) -> &str {
    s.trim().trim_matches(|c| c == '"' || c == '\'').trim()
}

/// Rewrite one declaration value (without `!important`). Returns the new text.
fn map_family_value(value: &str, prop: FamilyProp) -> String {
    let b = value.as_bytes();
    // Split into segments at `,` `(` `)` outside strings; remember each delimiter.
    let mut segments: Vec<(String, Option<char>)> = Vec::new();
    let mut cur = String::new();
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'"' | b'\'' => {
                let end = read_string(value, i).1;
                cur.push_str(&value[i..end]);
                i = end;
            }
            b',' | b'(' | b')' => {
                segments.push((std::mem::take(&mut cur), Some(b[i] as char)));
                i += 1;
            }
            _ => {
                let ch = value[i..].chars().next().unwrap();
                cur.push(ch);
                i += ch.len_utf8();
            }
        }
    }
    segments.push((cur, None));

    let mut out = String::with_capacity(value.len() + 32);
    let mut has_dejavu = false;
    let mut fallback: Option<&'static str> = None;
    let mut saw_var = false;
    let n = segments.len();
    for (idx, (seg, delim)) in segments.iter().enumerate() {
        let core = seg.trim();
        let lead = &seg[..seg.len() - seg.trim_start().len()];
        let trail = &seg[seg.trim_end().len()..];
        let mut text = seg.clone();
        if core.to_ascii_lowercase().ends_with("var") && *delim == Some('(') {
            saw_var = true;
        }
        if let Some(t) = generic_target(core) {
            text = format!("{lead}\"{t}\"{trail}");
            has_dejavu = true;
        } else if is_helvetica_like(&unquote(core).to_ascii_lowercase()) {
            text = format!("{lead}\"{LIBERATION_SANS}\"{trail}");
        } else if prop == FamilyProp::Shorthand && idx == 0 {
            // `12px/1.4 sans-serif`: the family is the last token, after a size.
            if let Some((head, last)) = core.rsplit_once(char::is_whitespace) {
                let prev = head
                    .trim_end()
                    .rsplit(char::is_whitespace)
                    .next()
                    .unwrap_or("");
                let sized = prev.starts_with(|c: char| c.is_ascii_digit() || c == '.')
                    || prev.contains('/');
                if let (Some(t), true) = (generic_target(last), sized) {
                    text = format!("{lead}{head} \"{t}\"{trail}");
                    has_dejavu = true;
                } else if sized && is_helvetica_like(&unquote(last).to_ascii_lowercase()) {
                    text = format!("{lead}{head} \"{LIBERATION_SANS}\"{trail}");
                }
            }
        }
        if core.to_ascii_lowercase().contains("dejavu") {
            has_dejavu = true;
        }
        if fallback.is_none() {
            fallback = named_fallback(&unquote(core).to_ascii_lowercase());
        }
        out.push_str(&text);
        if let Some(d) = delim {
            out.push(*d);
        }
        let _ = n;
    }

    if prop == FamilyProp::Custom || has_dejavu || saw_var {
        return out;
    }

    let trimmed = out.trim();
    let lower = trimmed.to_ascii_lowercase();
    let css_wide = matches!(
        lower.as_str(),
        "inherit" | "initial" | "unset" | "revert" | "revert-layer" | ""
    );
    if css_wide {
        return out;
    }
    if prop == FamilyProp::Shorthand {
        // Only append to a real shorthand (it has a size); `font: caption`, `font: inherit` are left alone.
        if !trimmed.bytes().any(|c| c.is_ascii_digit()) {
            return out;
        }
    }
    format!("{trimmed}, \"{}\"", fallback.unwrap_or(SANS))
}

/// Rewrite `font-family` / `font` declarations (and `--*font*` custom properties) so generic
/// families and unknown named families end up in the embedded DejaVu set. `@font-face` blocks are
/// left alone. Works on stylesheets and on `style=""` declaration lists. `None` when nothing changed.
pub fn rewrite_font_families(src: &str) -> Option<String> {
    let b = src.as_bytes();
    let mut out = String::new();
    let mut last = 0;
    let mut i = 0;
    let mut depth = 0usize;
    let mut pending_face = false;
    let mut face_depth: Option<usize> = None;
    while i < b.len() {
        match b[i] {
            b'/' if b.get(i + 1) == Some(&b'*') => {
                i = src[i + 2..]
                    .find("*/")
                    .map(|p| i + 2 + p + 2)
                    .unwrap_or(b.len())
            }
            b'"' | b'\'' => i = read_string(src, i).1,
            b'{' => {
                depth += 1;
                if pending_face {
                    pending_face = false;
                    face_depth = Some(depth);
                }
                i += 1;
            }
            b'}' => {
                if face_depth == Some(depth) {
                    face_depth = None;
                }
                depth = depth.saturating_sub(1);
                i += 1;
            }
            b'@' if starts_with_ci(b, i, "@font-face")
                && !b.get(i + 10).is_some_and(|c| is_ident_byte(*c)) =>
            {
                pending_face = true;
                i += 10;
            }
            c if (c.is_ascii_alphabetic() || c == b'-') && (i == 0 || !is_ident_byte(b[i - 1])) => {
                let mut j = i;
                while j < b.len() && is_ident_byte(b[j]) {
                    j += 1;
                }
                let lower = src[i..j].to_ascii_lowercase();
                let prop = match lower.as_str() {
                    "font-family" => Some(FamilyProp::Family),
                    "font" => Some(FamilyProp::Shorthand),
                    l if l.starts_with("--") && (l.contains("font") || l.contains("family")) => {
                        Some(FamilyProp::Custom)
                    }
                    _ => None,
                };
                let mut k = j;
                while k < b.len() && b[k].is_ascii_whitespace() {
                    k += 1;
                }
                match prop {
                    Some(prop) if face_depth.is_none() && b.get(k) == Some(&b':') => {
                        let vstart = k + 1;
                        let Some(vend) = read_value_end(src, vstart) else {
                            i = j;
                            continue;
                        };
                        let raw = &src[vstart..vend];
                        let lower_raw = raw.to_ascii_lowercase();
                        let (value, important) = match lower_raw.rfind("!important") {
                            Some(p) if lower_raw[p + 10..].trim().is_empty() => {
                                (&raw[..p], &raw[p..])
                            }
                            _ => (raw, ""),
                        };
                        let lead = &value[..value.len() - value.trim_start().len()];
                        let mapped = map_family_value(value.trim(), prop);
                        let new = format!(
                            "{lead}{mapped}{}{important}",
                            if important.is_empty() { "" } else { " " }
                        );
                        if new.trim() != raw.trim() {
                            out.push_str(&src[last..vstart]);
                            out.push_str(&new);
                            last = vend;
                        }
                        i = vend;
                    }
                    _ => i = j,
                }
            }
            _ => i += 1,
        }
    }
    if last == 0 && out.is_empty() {
        return None;
    }
    out.push_str(&src[last..]);
    Some(out)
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
        assert_eq!(
            values(css),
            [
                "data:image/png;base64,AAA=",
                "data:image/svg+xml;utf8,<svg xmlns='x'/>"
            ]
        );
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
        let v: Vec<_> = s
            .urls
            .iter()
            .map(|u| (u.value.as_str(), u.font_face))
            .collect();
        assert_eq!(
            v,
            [
                ("a.woff2", Some(0)),
                ("a.ttf", Some(0)),
                ("img.png", None),
                ("b.ttf", Some(1))
            ]
        );
        assert_eq!(s.font_faces[0].family.as_deref(), Some("My Font"));
        assert_eq!(s.font_faces[1].family.as_deref(), Some("Other"));
    }

    #[test]
    fn font_face_inside_media_is_still_found() {
        let css = "@media print { @font-face { font-family: X; src: url(x.ttf) } .a { background: url(i.png) } }";
        let s = scan(css);
        let v: Vec<_> = s
            .urls
            .iter()
            .map(|u| (u.value.as_str(), u.font_face))
            .collect();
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
        let out = rewrite(css, &s.urls, |u| {
            (!u.value.starts_with("data:")).then(|| format!("x/{}", u.value))
        });
        assert_eq!(out, "a{background:url(\"x/a.png\")} b{background:url(\"data:x\")} c{background:url(\"x/c.png\")}");
    }

    #[test]
    fn rewrite_escapes_quotes() {
        let css = "a{background:url(a.png)}";
        let s = scan(css);
        assert_eq!(
            rewrite(css, &s.urls, |_| Some("q\"z".into())),
            "a{background:url(\"q\\\"z\")}"
        );
    }

    fn fam(css: &str) -> String {
        rewrite_font_families(css).unwrap_or_else(|| css.to_string())
    }

    #[test]
    fn generic_families_map_to_dejavu() {
        assert_eq!(
            fam("p{font-family: Arial, sans-serif}"),
            "p{font-family: \"Liberation Sans\", \"DejaVu Sans\"}"
        );
        assert_eq!(
            fam("p{font-family:Georgia,serif;color:red}"),
            "p{font-family:Georgia,\"DejaVu Serif\";color:red}"
        );
        assert_eq!(
            fam("code{font-family: monospace !important}"),
            "code{font-family: \"DejaVu Sans Mono\" !important}"
        );
    }

    #[test]
    fn unknown_family_lists_get_a_dejavu_fallback_chosen_like_dompdf() {
        assert_eq!(
            fam("p{font-family: Helvetica}"),
            "p{font-family: \"Liberation Sans\", \"DejaVu Sans\"}"
        );
        assert_eq!(
            fam("p{font-family: 'Times New Roman'}"),
            "p{font-family: 'Times New Roman', \"DejaVu Serif\"}"
        );
        assert_eq!(
            fam("p{font-family: Courier}"),
            "p{font-family: Courier, \"DejaVu Sans Mono\"}"
        );
    }

    #[test]
    fn font_family_edge_cases_are_left_alone() {
        for css in [
            "p{font-family: inherit}",
            "p{font-family: \"DejaVu Serif\"}",
            "p{font-family: var(--f)}",
            "@font-face{font-family:Brand;src:url(a.ttf)}",
            "p{color:red}",
            "a{content:\"font-family: serif\"}",
            "/* font-family: serif */ p{margin:0}",
            "font:hover{color:red}",
        ] {
            assert!(rewrite_font_families(css).is_none(), "{css}");
        }
    }

    #[test]
    fn font_shorthand_and_custom_properties() {
        assert_eq!(
            fam("p{font: 12px/1.4 sans-serif}"),
            "p{font: 12px/1.4 \"DejaVu Sans\"}"
        );
        assert_eq!(
            fam("p{font: bold 12px Arial}"),
            "p{font: bold 12px \"Liberation Sans\", \"DejaVu Sans\"}"
        );
        assert_eq!(fam("p{font: inherit}"), "p{font: inherit}");
        // Tailwind v4 theme variables: replaced, never appended to.
        assert_eq!(
            fam(":root{--font-sans: ui-sans-serif, system-ui, sans-serif, \"Apple Color Emoji\"; --font-mono: ui-monospace, Menlo, monospace}"),
            ":root{--font-sans: \"DejaVu Sans\", \"DejaVu Sans\", \"DejaVu Sans\", \"Apple Color Emoji\"; --font-mono: \"DejaVu Sans Mono\", Menlo, \"DejaVu Sans Mono\"}"
        );
        assert_eq!(
            fam("html{font-family: var(--default-font-family, ui-sans-serif, sans-serif)}"),
            "html{font-family: var(--default-font-family, \"DejaVu Sans\", \"DejaVu Sans\")}"
        );
    }

    #[test]
    fn noto_sans_serif_is_not_mistaken_for_the_generic() {
        assert_eq!(
            fam("p{font-family: Noto Sans Serif, serif}"),
            "p{font-family: Noto Sans Serif, \"DejaVu Serif\"}"
        );
        assert!(rewrite_font_families("p{font-family: Noto Sans Serif}")
            .is_some_and(|s| s.contains("Noto Sans Serif, \"DejaVu Sans\"")));
    }

    #[test]
    fn style_attribute_lists_work_too() {
        assert_eq!(
            fam("color:red; font-family: serif"),
            "color:red; font-family: \"DejaVu Serif\""
        );
    }

    #[test]
    fn helvetica_and_arial_become_liberation_sans_but_sans_serif_stays_dejavu() {
        let out =
            rewrite_font_families("p{font-family: Helvetica, Verdana, Arial, sans-serif}").unwrap();
        assert_eq!(
            out,
            "p{font-family: \"Liberation Sans\", Verdana, \"Liberation Sans\", \"DejaVu Sans\"}"
        );
        let out = rewrite_font_families("p{font-family: \"Helvetica Neue\", Arial}").unwrap();
        assert_eq!(
            out,
            "p{font-family: \"Liberation Sans\", \"Liberation Sans\", \"DejaVu Sans\"}"
        );
        let out = rewrite_font_families("p{font: 12px/1.4 Arial}").unwrap();
        assert!(
            out.contains("\"Liberation Sans\"") && out.contains("\"DejaVu Sans\""),
            "{out}"
        );
        // Only the sans-serif keyword: unchanged behaviour.
        assert_eq!(
            rewrite_font_families("p{font-family: sans-serif}").unwrap(),
            "p{font-family: \"DejaVu Sans\"}"
        );
    }
}
