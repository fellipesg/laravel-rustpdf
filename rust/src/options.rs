//! The options JSON: parsing and validation. Key names follow laravel-dompdf's options.

use crate::errors::CliError;
use fulgur::Margin;
use serde_json::Value;
use std::path::PathBuf;

/// A non-fatal finding while reading the options; the caller emits it as a diagnostic.
#[derive(Debug, PartialEq, Eq)]
pub struct OptionWarning {
    pub code: &'static str,
    pub option: String,
    pub message: String,
}

#[derive(Debug, Default)]
pub struct Options {
    /// Page size in points (width, height) before orientation is applied.
    pub paper: Option<(f32, f32)>,
    pub landscape: Option<bool>,
    pub margin: Option<Margin>,
    pub base_path: Option<PathBuf>,
    pub chroot: Vec<PathBuf>,
    pub fonts: Vec<PathBuf>,
    pub default_font: Option<String>,
    pub system_fonts: bool,
    /// Embedded DejaVu fonts as the fallback (default true).
    pub default_fonts: bool,
    pub title: Option<String>,
    pub authors: Vec<String>,
    pub lang: Option<String>,
    /// Collapse adjacent forced page breaks like wkhtmltopdf (default false).
    pub collapse_adjacent_breaks: bool,
    pub warnings: Vec<OptionWarning>,
}

/// dompdf's paper sizes in points (portrait), from `CPDF::$PAPER_SIZES`.
const PAPER_SIZES: &[(&str, f32, f32)] = &[
    ("4a0", 4767.87, 6740.79),
    ("2a0", 3370.39, 4767.87),
    ("a0", 2383.94, 3370.39),
    ("a1", 1683.78, 2383.94),
    ("a2", 1190.55, 1683.78),
    ("a3", 841.89, 1190.55),
    ("a4", 595.28, 841.89),
    ("a5", 419.53, 595.28),
    ("a6", 297.64, 419.53),
    ("a7", 209.76, 297.64),
    ("a8", 147.40, 209.76),
    ("a9", 104.88, 147.40),
    ("a10", 73.70, 104.88),
    ("b0", 2834.65, 4008.19),
    ("b1", 2004.09, 2834.65),
    ("b2", 1417.32, 2004.09),
    ("b3", 1000.63, 1417.32),
    ("b4", 708.66, 1000.63),
    ("b5", 498.90, 708.66),
    ("b6", 354.33, 498.90),
    ("b7", 249.45, 354.33),
    ("b8", 175.75, 249.45),
    ("b9", 124.72, 175.75),
    ("b10", 87.87, 124.72),
    ("c0", 2599.37, 3676.54),
    ("c1", 1836.85, 2599.37),
    ("c2", 1298.27, 1836.85),
    ("c3", 918.43, 1298.27),
    ("c4", 649.13, 918.43),
    ("c5", 459.21, 649.13),
    ("c6", 323.15, 459.21),
    ("c7", 229.61, 323.15),
    ("c8", 161.57, 229.61),
    ("c9", 113.39, 161.57),
    ("c10", 79.37, 113.39),
    ("ra0", 2437.80, 3458.27),
    ("ra1", 1729.13, 2437.80),
    ("ra2", 1218.90, 1729.13),
    ("ra3", 864.57, 1218.90),
    ("ra4", 609.45, 864.57),
    ("sra0", 2551.18, 3628.35),
    ("sra1", 1814.17, 2551.18),
    ("sra2", 1275.59, 1814.17),
    ("sra3", 907.09, 1275.59),
    ("sra4", 637.80, 907.09),
    ("letter", 612.0, 792.0),
    ("half-letter", 396.0, 612.0),
    ("legal", 612.0, 1008.0),
    ("ledger", 1224.0, 792.0),
    ("tabloid", 792.0, 1224.0),
    ("executive", 521.86, 756.0),
    ("folio", 612.0, 936.0),
    ("commercial #10 envelope", 297.0, 684.0),
    ("catalog #10 1/2 envelope", 648.0, 864.0),
    ("8.5x11", 612.0, 792.0),
    ("8.5x14", 612.0, 1008.0),
    ("11x17", 792.0, 1224.0),
];

pub fn paper_size(keyword: &str) -> Option<(f32, f32)> {
    let k = keyword.trim().to_ascii_lowercase();
    PAPER_SIZES
        .iter()
        .find(|(n, _, _)| *n == k)
        .map(|&(_, w, h)| (w, h))
}

const KNOWN_KEYS: &[&str] = &[
    "paper",
    "orientation",
    "margin",
    "base_path",
    "chroot",
    "fonts",
    "default_font",
    "system_fonts",
    "default_fonts",
    "dpi",
    "remote_enabled",
    "title",
    "author",
    "lang",
    "collapse_adjacent_breaks",
];

impl Options {
    pub fn parse(json: &str) -> Result<Options, CliError> {
        let json = if json.trim().is_empty() { "{}" } else { json };
        let value: Value = serde_json::from_str(json).map_err(|e| {
            CliError::invalid_options_json(format!("options are not valid JSON: {e}"))
        })?;
        let Value::Object(map) = value else {
            return Err(CliError::invalid_options_json(
                "options must be a JSON object",
            ));
        };

        let mut o = Options::default();

        for key in map.keys() {
            if !KNOWN_KEYS.contains(&key.as_str()) {
                o.warnings.push(OptionWarning {
                    code: "unknown_option",
                    option: key.clone(),
                    message: format!("unknown option `{key}` ignored"),
                });
            }
        }

        if let Some(v) = non_null(&map, "paper") {
            o.paper = Some(parse_paper(v)?);
        }
        if let Some(v) = non_null(&map, "orientation") {
            o.landscape = Some(
                match v.as_str().map(|s| s.to_ascii_lowercase()).as_deref() {
                    Some("portrait") => false,
                    Some("landscape") => true,
                    _ => {
                        return Err(CliError::invalid_option(
                            "orientation",
                            "orientation must be \"portrait\" or \"landscape\"",
                        ))
                    }
                },
            );
        }
        if let Some(v) = non_null(&map, "margin") {
            o.margin = Some(parse_margin(v)?);
        }
        if let Some(v) = non_null(&map, "base_path") {
            let p = string_opt("base_path", v)?;
            let path = PathBuf::from(p);
            if !path.is_dir() {
                return Err(CliError::invalid_option(
                    "base_path",
                    format!("base_path `{p}` is not a directory"),
                ));
            }
            o.base_path = Some(path);
        }
        if let Some(v) = non_null(&map, "chroot") {
            o.chroot = string_list("chroot", v)?
                .into_iter()
                .map(PathBuf::from)
                .collect();
        }
        if let Some(v) = non_null(&map, "fonts") {
            o.fonts = string_list("fonts", v)?
                .into_iter()
                .map(PathBuf::from)
                .collect();
        }
        if let Some(v) = non_null(&map, "default_font") {
            let s = string_opt("default_font", v)?;
            if s.chars().any(|c| c.is_control()) {
                return Err(CliError::invalid_option(
                    "default_font",
                    "default_font contains control characters",
                ));
            }
            o.default_font = Some(s.to_string());
        }
        o.system_fonts = match non_null(&map, "system_fonts") {
            Some(v) => bool_opt("system_fonts", v)?,
            None => false,
        };
        o.default_fonts = match non_null(&map, "default_fonts") {
            Some(v) => bool_opt("default_fonts", v)?,
            None => true,
        };
        if let Some(v) = non_null(&map, "dpi") {
            let dpi = v
                .as_f64()
                .filter(|d| d.is_finite() && *d > 0.0 && *d <= 4800.0);
            if dpi.is_none() {
                return Err(CliError::invalid_option(
                    "dpi",
                    "dpi must be a number greater than 0 and at most 4800",
                ));
            }
            o.warnings.push(OptionWarning {
                code: "unsupported_option",
                option: "dpi".into(),
                message: "`dpi` is accepted but ignored: the engine lays out in CSS pixels and writes vector PDF".into(),
            });
        }
        if let Some(v) = non_null(&map, "remote_enabled") {
            if bool_opt("remote_enabled", v)? {
                o.warnings.push(OptionWarning {
                    code: "unsupported_option",
                    option: "remote_enabled".into(),
                    message:
                        "`remote_enabled` is not supported yet: remote assets are never fetched"
                            .into(),
                });
            }
        }
        if let Some(v) = non_null(&map, "title") {
            o.title = Some(string_opt("title", v)?.to_string());
        }
        if let Some(v) = non_null(&map, "author") {
            o.authors = match v {
                Value::String(s) => vec![s.clone()],
                Value::Array(_) => string_list("author", v)?,
                _ => {
                    return Err(CliError::invalid_option(
                        "author",
                        "author must be a string or a list of strings",
                    ))
                }
            };
        }
        if let Some(v) = non_null(&map, "lang") {
            o.lang = Some(string_opt("lang", v)?.to_string());
        }
        o.collapse_adjacent_breaks = match non_null(&map, "collapse_adjacent_breaks") {
            Some(v) => bool_opt("collapse_adjacent_breaks", v)?,
            None => false,
        };
        Ok(o)
    }
}

fn non_null<'a>(map: &'a serde_json::Map<String, Value>, key: &str) -> Option<&'a Value> {
    map.get(key).filter(|v| !v.is_null())
}

fn string_opt<'a>(key: &str, v: &'a Value) -> Result<&'a str, CliError> {
    match v.as_str() {
        Some(s) if !s.is_empty() => Ok(s),
        _ => Err(CliError::invalid_option(
            key,
            format!("{key} must be a non-empty string"),
        )),
    }
}

fn bool_opt(key: &str, v: &Value) -> Result<bool, CliError> {
    v.as_bool()
        .ok_or_else(|| CliError::invalid_option(key, format!("{key} must be true or false")))
}

fn string_list(key: &str, v: &Value) -> Result<Vec<String>, CliError> {
    let Value::Array(items) = v else {
        return Err(CliError::invalid_option(
            key,
            format!("{key} must be a list of strings"),
        ));
    };
    items
        .iter()
        .map(|i| match i.as_str() {
            Some(s) if !s.is_empty() => Ok(s.to_string()),
            _ => Err(CliError::invalid_option(
                key,
                format!("{key} must be a list of non-empty strings"),
            )),
        })
        .collect()
}

fn parse_paper(v: &Value) -> Result<(f32, f32), CliError> {
    match v {
        Value::String(s) => paper_size(s).ok_or_else(|| {
            CliError::invalid_option("paper", format!("unknown paper size `{s}`; use a dompdf keyword such as a4 or letter, or [width_pt, height_pt]"))
        }),
        Value::Array(items) if items.len() == 2 => {
            let dim = |i: &Value| i.as_f64().filter(|d| d.is_finite() && *d > 0.0 && *d <= 20000.0);
            match (dim(&items[0]), dim(&items[1])) {
                (Some(w), Some(h)) => Ok((w as f32, h as f32)),
                _ => Err(CliError::invalid_option("paper", "paper dimensions must be numbers in points, greater than 0")),
            }
        }
        _ => Err(CliError::invalid_option("paper", "paper must be a keyword or [width_pt, height_pt]")),
    }
}

fn parse_margin(v: &Value) -> Result<Margin, CliError> {
    let bad = |m: &str| CliError::invalid_option("margin", m.to_string());
    match v {
        Value::Number(n) => {
            let mm = n
                .as_f64()
                .filter(|d| d.is_finite() && *d >= 0.0)
                .ok_or_else(|| bad("margin must not be negative"))?;
            Ok(Margin::uniform_mm(mm as f32))
        }
        Value::String(s) => parse_margin_css(s).map_err(|m| bad(&m)),
        _ => Err(bad(
            "margin must be a number (mm) or a CSS-like string such as \"10mm 15mm\"",
        )),
    }
}

/// 1 to 4 lengths, CSS order (top, right, bottom, left). A bare number means millimetres.
pub fn parse_margin_css(s: &str) -> Result<Margin, String> {
    let parts: Vec<&str> = s.split_whitespace().collect();
    if parts.is_empty() || parts.len() > 4 {
        return Err("margin takes 1 to 4 lengths".into());
    }
    let mut pt = Vec::new();
    for p in &parts {
        pt.push(length_to_pt(p)?);
    }
    let (t, r, b, l) = match pt.as_slice() {
        [a] => (*a, *a, *a, *a),
        [v, h] => (*v, *h, *v, *h),
        [t, h, b] => (*t, *h, *b, *h),
        [t, r, b, l] => (*t, *r, *b, *l),
        _ => unreachable!(),
    };
    Ok(Margin {
        top: t,
        right: r,
        bottom: b,
        left: l,
    })
}

fn length_to_pt(s: &str) -> Result<f32, String> {
    let lower = s.to_ascii_lowercase();
    let split = lower
        .find(|c: char| !(c.is_ascii_digit() || c == '.'))
        .unwrap_or(lower.len());
    let (num, unit) = lower.split_at(split);
    let n: f32 = num.parse().map_err(|_| format!("invalid length `{s}`"))?;
    let factor = match unit {
        "" | "mm" => 72.0 / 25.4,
        "cm" => 72.0 / 2.54,
        "in" => 72.0,
        "pt" => 1.0,
        "px" => 0.75,
        "pc" => 12.0,
        _ => {
            return Err(format!(
                "unsupported unit in `{s}` (use mm, cm, in, pt, px or pc)"
            ))
        }
    };
    if !n.is_finite() {
        return Err(format!("invalid length `{s}`"));
    }
    Ok(n * factor)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok(json: &str) -> Options {
        Options::parse(json).unwrap()
    }
    fn bad(json: &str) -> CliError {
        Options::parse(json).unwrap_err()
    }

    #[test]
    fn empty_options_are_defaults() {
        for j in ["", "  ", "{}"] {
            let o = ok(j);
            assert!(o.paper.is_none() && o.margin.is_none() && o.base_path.is_none());
            assert!(!o.system_fonts);
            assert!(o.warnings.is_empty());
        }
    }

    #[test]
    fn invalid_json_and_non_objects_exit_2() {
        for j in ["{", "[]", "\"x\"", "12", "{\"paper\":"] {
            assert_eq!(bad(j).exit, 2, "{j}");
            assert_eq!(bad(j).code, "invalid_options_json");
        }
    }

    #[test]
    fn paper_keywords_are_case_insensitive() {
        assert_eq!(ok(r#"{"paper":"A4"}"#).paper, Some((595.28, 841.89)));
        assert_eq!(ok(r#"{"paper":"Letter"}"#).paper, Some((612.0, 792.0)));
        assert_eq!(ok(r#"{"paper":"LEGAL"}"#).paper, Some((612.0, 1008.0)));
        assert_eq!(ok(r#"{"paper":"a3"}"#).paper, Some((841.89, 1190.55)));
        assert_eq!(ok(r#"{"paper":"a5"}"#).paper, Some((419.53, 595.28)));
        assert_eq!(ok(r#"{"paper":"11x17"}"#).paper, Some((792.0, 1224.0)));
    }

    #[test]
    fn paper_array_and_bad_papers() {
        assert_eq!(ok(r#"{"paper":[300,400.5]}"#).paper, Some((300.0, 400.5)));
        for j in [
            r#"{"paper":"a99"}"#,
            r#"{"paper":[1]}"#,
            r#"{"paper":[0,10]}"#,
            r#"{"paper":[-5,10]}"#,
            r#"{"paper":["a","b"]}"#,
            r#"{"paper":5}"#,
        ] {
            let e = bad(j);
            assert_eq!((e.exit, e.code), (2, "invalid_option"), "{j}");
        }
    }

    #[test]
    fn orientation() {
        assert_eq!(ok(r#"{"orientation":"landscape"}"#).landscape, Some(true));
        assert_eq!(ok(r#"{"orientation":"Portrait"}"#).landscape, Some(false));
        assert_eq!(bad(r#"{"orientation":"sideways"}"#).exit, 2);
        assert_eq!(bad(r#"{"orientation":1}"#).exit, 2);
    }

    #[test]
    fn margin_number_is_millimetres() {
        let m = ok(r#"{"margin":10}"#).margin.unwrap();
        let expected = 10.0 * 72.0 / 25.4;
        assert!((m.top - expected).abs() < 1e-3 && m.top == m.left && m.right == m.bottom);
    }

    #[test]
    fn margin_css_shorthand() {
        let m = parse_margin_css("10mm 20mm").unwrap();
        assert!((m.top - 28.346).abs() < 0.01 && (m.right - 56.693).abs() < 0.01);
        assert_eq!(m.top, m.bottom);
        assert_eq!(m.right, m.left);
        let m = parse_margin_css("1in 2pt 3px 4cm").unwrap();
        assert_eq!(m.top, 72.0);
        assert_eq!(m.right, 2.0);
        assert_eq!(m.bottom, 2.25);
        assert!((m.left - 113.386).abs() < 0.01);
        let m = parse_margin_css("5 6 7").unwrap();
        assert_eq!(m.right, m.left);
        assert_eq!(parse_margin_css("0").unwrap().top, 0.0);
    }

    #[test]
    fn bad_margins() {
        for j in [
            r#"{"margin":-1}"#,
            r#"{"margin":"1 2 3 4 5"}"#,
            r#"{"margin":""}"#,
            r#"{"margin":"10em"}"#,
            r#"{"margin":"abc"}"#,
            r#"{"margin":"-5mm"}"#,
            r#"{"margin":true}"#,
            r#"{"margin":[1,2]}"#,
        ] {
            let e = bad(j);
            assert_eq!((e.exit, e.code), (2, "invalid_option"), "{j}");
        }
    }

    #[test]
    fn base_path_must_be_a_directory() {
        let d = tempfile::tempdir().unwrap();
        let o = ok(&format!(
            r#"{{"base_path":{}}}"#,
            serde_json::to_string(d.path().to_str().unwrap()).unwrap()
        ));
        assert_eq!(o.base_path.as_deref(), Some(d.path()));
        assert_eq!(bad(r#"{"base_path":"/definitely/not/here"}"#).exit, 2);
        assert_eq!(bad(r#"{"base_path":""}"#).exit, 2);
        assert_eq!(bad(r#"{"base_path":3}"#).exit, 2);
    }

    #[test]
    fn lists() {
        let o = ok(r#"{"chroot":["/a","/b"],"fonts":["/f.ttf","/dir"]}"#);
        assert_eq!(o.chroot.len(), 2);
        assert_eq!(o.fonts.len(), 2);
        for j in [
            r#"{"chroot":"/a"}"#,
            r#"{"fonts":[1]}"#,
            r#"{"fonts":[""]}"#,
            r#"{"chroot":{}}"#,
        ] {
            assert_eq!(bad(j).exit, 2, "{j}");
        }
    }

    #[test]
    fn default_font_and_system_fonts() {
        let o = ok(r#"{"default_font":"DejaVu Sans","system_fonts":true}"#);
        assert_eq!(o.default_font.as_deref(), Some("DejaVu Sans"));
        assert!(o.system_fonts);
        assert_eq!(bad(r#"{"default_font":""}"#).exit, 2);
        assert_eq!(bad(r#"{"default_font":"a\nb"}"#).exit, 2);
        assert_eq!(bad(r#"{"system_fonts":"yes"}"#).exit, 2);
    }

    #[test]
    fn dpi_is_validated_then_ignored_with_a_warning() {
        let o = ok(r#"{"dpi":96}"#);
        assert_eq!(o.warnings.len(), 1);
        assert_eq!(
            (o.warnings[0].code, o.warnings[0].option.as_str()),
            ("unsupported_option", "dpi")
        );
        for j in [
            r#"{"dpi":0}"#,
            r#"{"dpi":-96}"#,
            r#"{"dpi":"96"}"#,
            r#"{"dpi":100000}"#,
        ] {
            assert_eq!(bad(j).exit, 2, "{j}");
        }
    }

    #[test]
    fn remote_enabled() {
        assert!(ok(r#"{"remote_enabled":false}"#).warnings.is_empty());
        let o = ok(r#"{"remote_enabled":true}"#);
        assert_eq!(o.warnings[0].code, "unsupported_option");
        assert_eq!(bad(r#"{"remote_enabled":"1"}"#).exit, 2);
    }

    #[test]
    fn metadata() {
        let o = ok(r#"{"title":"T","author":"A","lang":"pt-BR"}"#);
        assert_eq!(
            (o.title.as_deref(), o.lang.as_deref()),
            (Some("T"), Some("pt-BR"))
        );
        assert_eq!(o.authors, vec!["A"]);
        assert_eq!(ok(r#"{"author":["A","B"]}"#).authors, vec!["A", "B"]);
        for j in [
            r#"{"title":1}"#,
            r#"{"title":""}"#,
            r#"{"author":1}"#,
            r#"{"lang":[]}"#,
        ] {
            assert_eq!(bad(j).exit, 2, "{j}");
        }
    }

    #[test]
    fn collapse_adjacent_breaks() {
        assert!(!ok("{}").collapse_adjacent_breaks);
        assert!(ok(r#"{"collapse_adjacent_breaks":true}"#).collapse_adjacent_breaks);
        assert!(!ok(r#"{"collapse_adjacent_breaks":null}"#).collapse_adjacent_breaks);
        assert!(ok(r#"{"collapse_adjacent_breaks":true}"#)
            .warnings
            .is_empty());
        assert_eq!(bad(r#"{"collapse_adjacent_breaks":"yes"}"#).exit, 2);
    }

    #[test]
    fn unknown_keys_warn() {
        let o = ok(r#"{"foo":1,"paper":"a4","bar":null}"#);
        let names: Vec<_> = o
            .warnings
            .iter()
            .map(|w| (w.code, w.option.as_str()))
            .collect();
        assert_eq!(
            names,
            vec![("unknown_option", "bar"), ("unknown_option", "foo")]
        );
    }

    #[test]
    fn null_means_unset() {
        let o = ok(r#"{"paper":null,"margin":null,"base_path":null}"#);
        assert!(o.paper.is_none() && o.margin.is_none() && o.base_path.is_none());
    }
}
