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
            errors::engine_message(&r.args().to_string(), json!({ "target": r.target(), "log_level": r.level().as_str().to_lowercase() }));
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
                BufReader::new(read_end).lines().map_while(Result::ok).collect::<Vec<_>>()
            });
            Some(StdoutCapture { saved, reader: Some(reader) })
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
        self.reader.take().map(|h| h.join().unwrap_or_default()).unwrap_or_default()
    }
}

pub fn build_engine(opts: &Options, bundle: AssetBundle, base_path: Option<&std::path::Path>) -> Engine {
    // On Linux the system fonts are registered by `assets::register_system_fonts` (the engine's own
    // discovery needs a dlopen-ed fontconfig, which the static binary cannot load).
    let engine_system_fonts = opts.system_fonts && !cfg!(target_os = "linux");
    let mut b = Engine::builder().system_fonts(engine_system_fonts).assets(bundle);
    if let Some((w, h)) = opts.paper {
        b = b.page_size(PageSize { width: w, height: h });
    }
    if let Some(l) = opts.landscape {
        b = b.landscape(l);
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

/// Render `html`, capturing the engine's stdout noise. Panics inside the engine become errors.
pub fn render(engine: &Engine, html: &str) -> Result<Vec<u8>, CliError> {
    #[cfg(unix)]
    let capture = StdoutCapture::start();
    #[cfg(unix)]
    if capture.is_none() {
        errors::warn("engine", "could not capture engine stdout; engine messages may be lost");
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
        Err(_) => Err(CliError::render("the engine panicked while rendering this document")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_font_css_escapes_quotes() {
        assert_eq!(default_font_css("DejaVu Sans"), ":where(html){font-family:\"DejaVu Sans\"}");
        assert_eq!(default_font_css("a\"b\\c"), ":where(html){font-family:\"a\\\"b\\\\c\"}");
        assert_eq!(default_font_css_with_fallback("X", Some("DejaVu Sans")), ":where(html){font-family:\"X\",\"DejaVu Sans\"}");
    }
}
