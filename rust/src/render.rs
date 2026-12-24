//! Engine construction and the render call, with everything the engine prints captured as
//! diagnostics.
//!
//! fulgur 0.41 reports html5ever parse errors with `println!("ERROR: ...")`, i.e. on **stdout**,
//! which would corrupt a PDF written to stdout. fd 1 is therefore redirected into a pipe for the
//! duration of the render and each captured line becomes an `engine` warning. Messages sent
//! through the `log` crate (warn and above) are captured the same way.

use crate::errors::{self, CliError};
use crate::options::Options;
use fulgur::{AssetBundle, Engine, PageSize};
use serde_json::json;
use std::io::{BufRead, BufReader, Write};

struct EngineLogger;

impl log::Log for EngineLogger {
    fn enabled(&self, m: &log::Metadata) -> bool {
        m.level() <= log::Level::Warn
    }

    fn log(&self, r: &log::Record) {
        if self.enabled(r.metadata()) {
            errors::engine_message(
                &r.args().to_string(),
                json!({ "target": r.target(), "log_level": r.level().as_str().to_lowercase() }),
            );
        }
    }

    fn flush(&self) {}
}

static LOGGER: EngineLogger = EngineLogger;

pub fn install_logger() {
    if log::set_logger(&LOGGER).is_ok() {
        log::set_max_level(log::LevelFilter::Warn);
    }
}

/// Redirects fd 1 into a pipe and collects what is written to it.
#[cfg(unix)]
struct StdoutCapture {
    saved: libc::c_int,
    reader: Option<std::thread::JoinHandle<Vec<String>>>,
}

#[cfg(unix)]
impl StdoutCapture {
    fn start() -> Option<StdoutCapture> {
        use std::os::fd::FromRawFd;
        let _ = std::io::stdout().flush();
        let mut fds = [0 as libc::c_int; 2];
        // SAFETY: plain POSIX fd plumbing; every fd created here is closed on all paths.
        unsafe {
            if libc::pipe(fds.as_mut_ptr()) != 0 {
                return None;
            }
            let saved = libc::dup(1);
            if saved < 0 || libc::dup2(fds[1], 1) < 0 {
                libc::close(fds[0]);
                libc::close(fds[1]);
                if saved >= 0 {
                    libc::close(saved);
                }
                return None;
            }
            libc::close(fds[1]);
            let read_end = std::fs::File::from_raw_fd(fds[0]);
            let reader = std::thread::spawn(move || {
                BufReader::new(read_end)
                    .lines()
                    .map_while(Result::ok)
                    .collect::<Vec<_>>()
            });
            Some(StdoutCapture {
                saved,
                reader: Some(reader),
            })
        }
    }

    /// Put fd 1 back and return the lines captured meanwhile.
    fn finish(mut self) -> Vec<String> {
        let _ = std::io::stdout().flush();
        // SAFETY: restores the original fd 1; closing the pipe's last write end ends the reader.
        unsafe {
            libc::dup2(self.saved, 1);
            libc::close(self.saved);
        }
        self.reader
            .take()
            .map(|h| h.join().unwrap_or_default())
            .unwrap_or_default()
    }
}

pub fn build_engine(
    opts: &Options,
    bundle: AssetBundle,
    base_path: Option<&std::path::Path>,
) -> Engine {
    // On Linux the system fonts are registered by `assets::register_system_fonts` (the engine's own
    // discovery needs a dlopen-ed fontconfig, which the static binary cannot load).
    let engine_system_fonts = opts.system_fonts && !cfg!(target_os = "linux");
    let mut b = Engine::builder()
        .system_fonts(engine_system_fonts)
        .assets(bundle);
    if let Some((w, h)) = opts.paper {
        b = b.page_size(PageSize {
            width: w,
            height: h,
        });
    }
    if let Some(l) = opts.landscape {
        b = b.landscape(l);
    }
    if let Some(m) = opts.default_margin {
        b = b.default_margin(m);
    }
    if let Some(m) = opts.margin {
        b = b.margin(m);
    }
    if let Some(t) = &opts.title {
        b = b.title(t.clone());
    }
    for a in &opts.authors {
        b = b.author(a.clone());
    }
    if let Some(l) = &opts.lang {
        b = b.lang(l.clone());
    }
    if let Some(p) = base_path {
        b = b.base_path(p);
    }
    b.build()
}

/// CSS that makes `family` the document's default font. `:where()` keeps specificity at zero so
/// any `html`, `body` or `*` rule written by the author wins.
pub fn default_font_css(family: &str) -> String {
    default_font_css_with_fallback(family, None)
}

/// Same, with an optional second family (the embedded DejaVu Sans) for glyphs and documents the
/// first one cannot serve.
pub fn default_font_css_with_fallback(family: &str, fallback: Option<&str>) -> String {
    let escaped: String = family
        .chars()
        .flat_map(|c| match c {
            '"' | '\\' => vec!['\\', c],
            _ => vec![c],
        })
        .collect();
    match fallback {
        Some(f) if f != family => format!(":where(html){{font-family:\"{escaped}\",\"{f}\"}}"),
        _ => format!(":where(html){{font-family:\"{escaped}\"}}"),
    }
}

/// A document with no doctype is in quirks mode. One of the quirks (HTML spec, "Quirks mode" rendering
/// rules) matters for tables: they do not inherit the text properties of their container. Bootstrap pages
/// written for wkhtmltopdf have no doctype and `body { line-height: 1.43 }`, but Chrome and wkhtmltopdf draw
/// their tables with `line-height: normal`.
pub fn is_quirks_mode(html: &str) -> bool {
    let mut rest = html.trim_start_matches('\u{feff}').trim_start();
    // Skip leading comments.
    while let Some(r) = rest.strip_prefix("<!--") {
        match r.find("-->") {
            Some(e) => rest = r[e + 3..].trim_start(),
            None => return true,
        }
    }
    !rest
        .get(..9)
        .is_some_and(|p| p.eq_ignore_ascii_case("<!doctype"))
}

/// The quirks-mode table reset, with zero specificity so any rule of the document wins.
pub const QUIRKS_TABLE_CSS: &str = ":where(table){font-weight:normal;font-style:normal;font-variant:normal;font-size:medium;line-height:normal;white-space:normal;text-align:start}";

/// Chrome's user-agent `box-sizing: border-box` for check boxes and radios, with zero specificity.
pub const CONTROL_BOX_SIZING_CSS: &str =
    ":where(input[type=checkbox],input[type=radio]){box-sizing:border-box}";

/// The marker rule the engine reads for `collapse_adjacent_breaks` (see rust/patches/README.md).
const COLLAPSE_MARKER: &str = "<style>html{-htmlpdf-collapse-adjacent-breaks:1}</style>";

/// Insert the marker `<style>` before `</head>`, else after the `<body ...>` tag, else after the
/// doctype (or at the very start), without ever putting anything ahead of the doctype.
pub fn inject_collapse_marker(html: String) -> String {
    let lower = html.to_ascii_lowercase();
    let at = lower
        .find("</head")
        .or_else(|| {
            let b = lower.find("<body")?;
            lower[b..].find('>').map(|e| b + e + 1)
        })
        .or_else(|| {
            let d = lower.find("<!doctype")?;
            lower[d..].find('>').map(|e| d + e + 1)
        })
        .unwrap_or(0);
    let mut out = String::with_capacity(html.len() + COLLAPSE_MARKER.len());
    out.push_str(&html[..at]);
    out.push_str(COLLAPSE_MARKER);
    out.push_str(&html[at..]);
    out
}

/// Render `html`, capturing the engine's stdout noise. Panics inside the engine become errors.
pub fn render(engine: &Engine, html: &str) -> Result<Vec<u8>, CliError> {
    #[cfg(unix)]
    let capture = StdoutCapture::start();
    #[cfg(unix)]
    if capture.is_none() {
        errors::warn(
            "engine",
            "could not capture engine stdout; engine messages may be lost",
        );
    }

    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| engine.render(html)));

    #[cfg(unix)]
    if let Some(c) = capture {
        for line in c.finish() {
            let line = line.trim();
            if !line.is_empty() {
                errors::engine_message(line, json!({ "stream": "stdout" }));
            }
        }
    }

    match result {
        Ok(Ok(pdf)) => Ok(pdf),
        Ok(Err(e)) => Err(CliError::render(format!("the engine failed: {e}"))),
        Err(_) => Err(CliError::render(
            "the engine panicked while rendering this document",
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quirks_mode_is_a_missing_doctype() {
        assert!(is_quirks_mode("<html><body>x"));
        assert!(is_quirks_mode("  <!-- c --><head></head>"));
        assert!(!is_quirks_mode("<!DOCTYPE html><html>"));
        assert!(!is_quirks_mode("\n<!-- c -->\n<!doctype html>"));
        assert!(!is_quirks_mode(
            "\u{feff}<!DOCTYPE HTML PUBLIC \"-//W3C//DTD HTML 4.01//EN\">"
        ));
    }

    #[test]
    fn collapse_marker_never_precedes_the_doctype() {
        let m = COLLAPSE_MARKER;
        assert_eq!(
            inject_collapse_marker(
                "<!DOCTYPE html><html><head></head><body>x</body></html>".into()
            ),
            format!("<!DOCTYPE html><html><head>{m}</head><body>x</body></html>")
        );
        assert_eq!(
            inject_collapse_marker("<!DOCTYPE html><BODY class=a>x".into()),
            format!("<!DOCTYPE html><BODY class=a>{m}x")
        );
        assert_eq!(
            inject_collapse_marker("<!doctype html><p>x".into()),
            format!("<!doctype html>{m}<p>x")
        );
        assert_eq!(
            inject_collapse_marker("<p>é</p>".into()),
            format!("{m}<p>é</p>")
        );
    }

    #[test]
    fn default_font_css_escapes_quotes() {
        assert_eq!(
            default_font_css("DejaVu Sans"),
            ":where(html){font-family:\"DejaVu Sans\"}"
        );
        assert_eq!(
            default_font_css("a\"b\\c"),
            ":where(html){font-family:\"a\\\"b\\\\c\"}"
        );
        assert_eq!(
            default_font_css_with_fallback("X", Some("DejaVu Sans")),
            ":where(html){font-family:\"X\",\"DejaVu Sans\"}"
        );
    }
}
