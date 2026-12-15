//! Command line parsing. Hand-rolled so that every failure is a JSON diagnostic with exit code 2
//! (clap prints free text to stderr).

use crate::errors::CliError;

pub const USAGE: &str = "\
usage:
  htmlpdf render [--input <file>|-] [--output <file>|-] [--options <json> | --options-file <file>] [--strict]
  htmlpdf batch [--jobs <n>]    (JSON Lines jobs on stdin, one JSON result line per job on stdout)
  htmlpdf --version
  htmlpdf --help";

#[derive(Debug, PartialEq, Eq)]
pub enum Command {
    Version,
    Help,
    Render(RenderArgs),
    Batch(BatchArgs),
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct BatchArgs {
    /// `None`: the number of available CPUs.
    pub jobs: Option<usize>,
    /// Internal: this process is a worker of a parent `batch` (jobs come one per line, results go back the same way).
    pub worker: bool,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct RenderArgs {
    /// `None` or `-` means stdin.
    pub input: Option<String>,
    /// `None` or `-` means stdout.
    pub output: Option<String>,
    pub options_json: Option<String>,
    pub options_file: Option<String>,
    pub strict: bool,
}

impl RenderArgs {
    pub fn input_path(&self) -> Option<&str> {
        self.input.as_deref().filter(|p| *p != "-")
    }

    pub fn output_path(&self) -> Option<&str> {
        self.output.as_deref().filter(|p| *p != "-")
    }
}

pub fn parse(args: &[String]) -> Result<Command, CliError> {
    let mut it = args.iter();
    let first = it
        .next()
        .ok_or_else(|| CliError::usage(format!("missing command\n{USAGE}")))?;
    match first.as_str() {
        "--version" | "-V" | "version" => return Ok(Command::Version),
        "--help" | "-h" | "help" => return Ok(Command::Help),
        "batch" => return parse_batch(it.collect()),
        "render" => {}
        other => {
            return Err(CliError::usage(format!(
                "unknown command `{other}`\n{USAGE}"
            )))
        }
    }

    let mut out = RenderArgs::default();
    let rest: Vec<&String> = it.collect();
    let mut i = 0;
    while i < rest.len() {
        let arg = rest[i].as_str();
        let (name, inline) = match arg.split_once('=') {
            Some((n, v)) if n.starts_with("--") => (n, Some(v.to_string())),
            _ => (arg, None),
        };
        let value = |i: &mut usize| -> Result<String, CliError> {
            if let Some(v) = inline.clone() {
                return Ok(v);
            }
            *i += 1;
            rest.get(*i)
                .map(|s| s.to_string())
                .ok_or_else(|| CliError::usage(format!("option `{name}` needs a value")))
        };
        match name {
            "--input" | "-i" => out.input = Some(value(&mut i)?),
            "--output" | "-o" => out.output = Some(value(&mut i)?),
            "--options" => out.options_json = Some(value(&mut i)?),
            "--options-file" => out.options_file = Some(value(&mut i)?),
            "--strict" => {
                if inline.is_some() {
                    return Err(CliError::usage("option `--strict` takes no value"));
                }
                out.strict = true;
            }
            _ => {
                return Err(CliError::usage(format!(
                    "unknown argument `{arg}`\n{USAGE}"
                )))
            }
        }
        i += 1;
    }
    if out.options_json.is_some() && out.options_file.is_some() {
        return Err(CliError::usage(
            "`--options` and `--options-file` are mutually exclusive",
        ));
    }
    Ok(Command::Render(out))
}

fn parse_batch(rest: Vec<&String>) -> Result<Command, CliError> {
    let mut out = BatchArgs::default();
    let mut i = 0;
    while i < rest.len() {
        let arg = rest[i].as_str();
        let (name, inline) = match arg.split_once('=') {
            Some((n, v)) if n.starts_with("--") => (n, Some(v.to_string())),
            _ => (arg, None),
        };
        match name {
            "--jobs" | "-j" => {
                let v = match inline {
                    Some(v) => v,
                    None => {
                        i += 1;
                        rest.get(i)
                            .map(|s| s.to_string())
                            .ok_or_else(|| CliError::usage("option `--jobs` needs a value"))?
                    }
                };
                match v.parse::<usize>() {
                    Ok(n) if n >= 1 => out.jobs = Some(n),
                    _ => {
                        return Err(CliError::usage(format!(
                            "`--jobs` must be a positive integer, got `{v}`"
                        )))
                    }
                }
            }
            "--worker" if inline.is_none() => out.worker = true,
            _ => {
                return Err(CliError::usage(format!(
                    "unknown argument `{arg}`\n{USAGE}"
                )))
            }
        }
        i += 1;
    }
    Ok(Command::Batch(out))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(args: &[&str]) -> Result<Command, CliError> {
        parse(&args.iter().map(|s| s.to_string()).collect::<Vec<_>>())
    }

    #[test]
    fn version_and_help() {
        assert_eq!(p(&["--version"]).unwrap(), Command::Version);
        assert_eq!(p(&["--help"]).unwrap(), Command::Help);
    }

    #[test]
    fn render_defaults_to_stdin_stdout() {
        let Command::Render(a) = p(&["render"]).unwrap() else {
            panic!()
        };
        assert_eq!(a.input_path(), None);
        assert_eq!(a.output_path(), None);
        assert!(!a.strict);
    }

    #[test]
    fn render_all_flags() {
        let Command::Render(a) = p(&[
            "render",
            "--input",
            "a.html",
            "--output=b.pdf",
            "--options",
            "{}",
            "--strict",
        ])
        .unwrap() else {
            panic!()
        };
        assert_eq!(a.input_path(), Some("a.html"));
        assert_eq!(a.output_path(), Some("b.pdf"));
        assert_eq!(a.options_json.as_deref(), Some("{}"));
        assert!(a.strict);
    }

    #[test]
    fn dash_means_std_streams() {
        let Command::Render(a) = p(&["render", "-i", "-", "-o", "-"]).unwrap() else {
            panic!()
        };
        assert_eq!(a.input_path(), None);
        assert_eq!(a.output_path(), None);
    }

    #[test]
    fn batch_flags() {
        let Command::Batch(a) = p(&["batch"]).unwrap() else {
            panic!()
        };
        assert_eq!((a.jobs, a.worker), (None, false));
        let Command::Batch(a) = p(&["batch", "--jobs", "4"]).unwrap() else {
            panic!()
        };
        assert_eq!(a.jobs, Some(4));
        let Command::Batch(a) = p(&["batch", "--jobs=2", "--worker"]).unwrap() else {
            panic!()
        };
        assert_eq!((a.jobs, a.worker), (Some(2), true));
        for bad in [
            vec!["batch", "--jobs", "0"],
            vec!["batch", "--jobs", "x"],
            vec!["batch", "--jobs"],
            vec!["batch", "--nope"],
        ] {
            assert_eq!(p(&bad).unwrap_err().exit, 2, "{bad:?}");
        }
    }

    #[test]
    fn usage_errors_exit_2() {
        for bad in [
            vec![],
            vec!["bogus"],
            vec!["render", "--nope"],
            vec!["render", "--input"],
            vec!["render", "--options", "{}", "--options-file", "x"],
            vec!["render", "--strict=1"],
        ] {
            assert_eq!(p(&bad).unwrap_err().exit, 2, "{bad:?}");
        }
    }
}
