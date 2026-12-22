//! htmlpdf: HTML to PDF through the fulgur engine. See README.md for the CLI contract.

mod assets;
mod batch;
mod cli;
mod css;
mod errors;
mod fonts;
mod options;
mod remote;
mod render;

use cli::{Command, RenderArgs};
use errors::CliError;
use serde_json::json;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

// musl's malloc is slow and returns memory to the kernel eagerly (an mmap / munmap per big block); mimalloc
// is a drop-in replacement that keeps the static binary static.
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

/// The fulgur version pinned in Cargo.toml (`fulgur = "=0.41.0"`). A unit test keeps them in sync.
pub const FULGUR_VERSION: &str = "0.41.0";

fn main() {
    // Nothing may reach stderr as free text: panics become JSON diagnostics.
    std::panic::set_hook(Box::new(|info| {
        let loc = info
            .location()
            .map(|l| format!("{}:{}", l.file(), l.line()))
            .unwrap_or_default();
        let msg = if let Some(s) = info.payload().downcast_ref::<&str>() {
            (*s).to_string()
        } else if let Some(s) = info.payload().downcast_ref::<String>() {
            s.clone()
        } else {
            "panic".to_string()
        };
        errors::emit(
            errors::Level::Error,
            "internal_panic",
            &msg,
            json!({ "location": loc }),
        );
    }));

    // The engine recurses over the DOM; a big stack keeps deeply nested documents from overflowing.
    let worker = std::thread::Builder::new()
        .stack_size(256 * 1024 * 1024)
        .spawn(real_main);
    let code = match worker.map(|h| h.join()) {
        Ok(Ok(code)) => code,
        _ => errors::EXIT_UNEXPECTED,
    };
    std::process::exit(code);
}

fn real_main() -> i32 {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => 0,
        Err(e) => {
            e.emit();
            e.exit
        }
    }
}

fn run(args: &[String]) -> Result<(), CliError> {
    match cli::parse(args)? {
        Command::Version => {
            println!("htmlpdf {}", env!("CARGO_PKG_VERSION"));
            println!("fulgur {FULGUR_VERSION}");
            Ok(())
        }
        Command::Help => {
            println!("{}", cli::USAGE);
            Ok(())
        }
        Command::Render(a) => render_command(&a),
        Command::Batch(a) => {
            let code = batch::run(&a)?;
            if code != 0 {
                // Per-job failures are already in the result lines; only the exit code is left.
                std::process::exit(code);
            }
            Ok(())
        }
    }
}

fn read_options(a: &RenderArgs) -> Result<options::Options, CliError> {
    let json = match (&a.options_json, &a.options_file) {
        (Some(j), _) => j.clone(),
        (None, Some(f)) => std::fs::read_to_string(f)
            .map_err(|e| CliError::usage(format!("cannot read options file `{f}`: {e}")))?,
        (None, None) => String::new(),
    };
    options::Options::parse(&json)
}

/// Where a document comes from.
pub enum Source {
    /// A file (relative URLs resolve against its directory unless `base_path` is set).
    File(String),
    /// Standard input.
    Stdin,
    /// HTML already in memory (batch jobs with `html`).
    Html(String),
}

impl Source {
    fn path(&self) -> Option<&str> {
        match self {
            Source::File(p) => Some(p),
            _ => None,
        }
    }
}

fn read_input(source: Source) -> Result<String, CliError> {
    let bytes = match source {
        Source::Html(h) => return Ok(h),
        Source::File(p) => std::fs::read(&p)
            .map_err(|e| CliError::input(format!("cannot read input `{p}`: {e}")))?,
        Source::Stdin => {
            let mut buf = Vec::new();
            std::io::stdin()
                .lock()
                .read_to_end(&mut buf)
                .map_err(|e| CliError::input(format!("cannot read input from stdin: {e}")))?;
            buf
        }
    };
    Ok(match String::from_utf8(bytes) {
        Ok(s) => s,
        Err(e) => {
            errors::warn(
                "invalid_utf8",
                "input is not valid UTF-8; invalid bytes were replaced",
            );
            String::from_utf8_lossy(e.as_bytes()).into_owned()
        }
    })
}

fn render_command(a: &RenderArgs) -> Result<(), CliError> {
    let opts = read_options(a)?;
    let source = match a.input_path() {
        Some(p) => Source::File(p.to_string()),
        None => Source::Stdin,
    };
    let pdf = render_pdf(source, &opts, a.strict)?;
    write_output(a.output_path(), &pdf)
}

/// The whole single-document pipeline up to the PDF bytes. `htmlpdf render` and every `batch` job go through
/// here, which is what keeps their output identical.
pub fn render_pdf(
    source: Source,
    opts: &options::Options,
    strict: bool,
) -> Result<Vec<u8>, CliError> {
    for w in &opts.warnings {
        errors::warn_with(w.code, &w.message, json!({ "option": w.option }));
    }

    let input_path = source.path().map(str::to_string);
    let html = read_input(source)?;
    render::install_logger();

    // Without an explicit base_path, a file input resolves relative URLs against its own directory.
    let base: Option<PathBuf> = opts.base_path.clone().or_else(|| {
        input_path.as_deref().and_then(|p| {
            Path::new(p).parent().map(|d| {
                if d.as_os_str().is_empty() {
                    PathBuf::from(".")
                } else {
                    d.to_path_buf()
                }
            })
        })
    });
    let policy = assets::Policy::new(base.as_deref(), &opts.chroot);

    let mut bundle = fulgur::AssetBundle::new();
    let mut fonts = assets::register_option_fonts(&opts.fonts, &mut bundle);
    if opts.system_fonts && cfg!(target_os = "linux") {
        fonts += assets::register_system_fonts(&mut bundle);
    }
    let html = assets::prepare(html, &policy, &mut bundle, opts.default_fonts, &opts.remote);
    if opts.default_fonts {
        let extra: Vec<&str> = opts.default_font.iter().map(String::as_str).collect();
        fonts::register(&mut bundle, &html, &extra);
        if fonts::has_mono_elements(&html) {
            bundle.add_css(fonts::MONO_ELEMENTS_CSS.to_string());
        }
    }
    // Chrome's UA sheet gives check boxes and radios `box-sizing: border-box` (Blitz's does not), so a
    // `width: 20px` check box is 20px wide, not 26.
    bundle.add_css(render::CONTROL_BOX_SIZING_CSS.to_string());
    let html = if opts.collapse_adjacent_breaks {
        render::inject_collapse_marker(html)
    } else {
        html
    };
    if render::is_quirks_mode(&html) {
        bundle.add_css(render::QUIRKS_TABLE_CSS.to_string());
    }
    match (&opts.default_font, opts.default_fonts) {
        (Some(family), true) => bundle.add_css(render::default_font_css_with_fallback(
            family,
            Some(fonts::default_family()),
        )),
        (Some(family), false) => bundle.add_css(render::default_font_css(family)),
        (None, true) => bundle.add_css(render::default_font_css(fonts::default_family())),
        (None, false) => {}
    }
    if fonts == 0
        && bundle.fonts.is_empty()
        && !(opts.system_fonts && cfg!(not(target_os = "linux")))
    {
        errors::warn(
            "no_fonts",
            if opts.system_fonts {
                "system_fonts is on but no fonts were found in the system font directories, and none are registered: the engine has no font to draw text with"
            } else {
                "default_fonts and system_fonts are off and no fonts are registered: the engine has no font to draw text with"
            },
        );
    }

    if strict && errors::asset_warning_count() > 0 {
        return Err(CliError::strict(format!(
            "--strict: {} asset warning(s); not rendering",
            errors::asset_warning_count()
        )));
    }

    // A process-wide switch of the engine, set for every document (a batch worker renders many).
    fulgur_blitz::engine::set_dompdf_line_height(opts.dompdf_line_height);
    fulgur_blitz::engine::set_dompdf_box_sizing(opts.dompdf_box_sizing);
    let engine = render::build_engine(opts, bundle, policy.base.as_deref());
    let pdf = render::render(&engine, &html)?;

    if strict && errors::asset_warning_count() > 0 {
        return Err(CliError::strict("--strict: asset warnings while rendering"));
    }
    Ok(pdf)
}

fn write_output(path: Option<&str>, pdf: &[u8]) -> Result<(), CliError> {
    match path {
        None => {
            let mut out = std::io::stdout().lock();
            out.write_all(pdf)
                .and_then(|_| out.flush())
                .map_err(|e| CliError::output(format!("cannot write PDF to stdout: {e}")))
        }
        Some(p) => write_atomic(Path::new(p), pdf),
    }
}

/// Write to a temporary file next to `path`, then rename: a failure never leaves a partial PDF.
fn write_atomic(path: &Path, pdf: &[u8]) -> Result<(), CliError> {
    let fail = |what: &str, e: std::io::Error| {
        CliError::output(format!("{what} `{}`: {e}", path.display()))
    };
    let dir = match path.parent() {
        Some(d) if !d.as_os_str().is_empty() => d.to_path_buf(),
        _ => PathBuf::from("."),
    };
    let name = path
        .file_name()
        .ok_or_else(|| CliError::output(format!("`{}` is not a file path", path.display())))?;
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_nanos())
        .unwrap_or(0);
    let tmp = dir.join(format!(
        ".{}.{}.{nanos}.tmp",
        name.to_string_lossy(),
        std::process::id()
    ));

    let result = (|| -> Result<(), CliError> {
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)
            .map_err(|e| fail("cannot create temporary file for", e))?;
        f.write_all(pdf).map_err(|e| fail("cannot write", e))?;
        f.sync_all().map_err(|e| fail("cannot flush", e))?;
        drop(f);
        std::fs::rename(&tmp, path).map_err(|e| fail("cannot move the PDF to", e))
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fulgur_version_constant_matches_the_pin() {
        let manifest = include_str!("../Cargo.toml");
        assert!(
            manifest.contains(&format!("fulgur = \"={FULGUR_VERSION}\"")),
            "Cargo.toml pin and FULGUR_VERSION diverged"
        );
    }

    #[test]
    fn atomic_write_replaces_and_leaves_no_temp_files() {
        let d = tempfile::tempdir().unwrap();
        let target = d.path().join("out.pdf");
        std::fs::write(&target, b"old").unwrap();
        write_atomic(&target, b"new").unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), b"new");
        let names: Vec<_> = std::fs::read_dir(d.path())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names.len(), 1);
    }

    #[test]
    fn atomic_write_to_missing_directory_fails_with_exit_5() {
        let d = tempfile::tempdir().unwrap();
        let e = write_atomic(&d.path().join("no/such/dir/out.pdf"), b"x").unwrap_err();
        assert_eq!(e.exit, 5);
    }
}
