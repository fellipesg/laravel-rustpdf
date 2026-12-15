//! `htmlpdf batch`: many documents from one invocation.
//!
//! Jobs arrive as JSON Lines on stdin, one result line per job leaves on stdout (in completion order). Each
//! job goes through `main::render_pdf`, the function `htmlpdf render` uses, so the PDF is the same bytes.
//!
//! Parallelism is by worker *processes* (`--jobs N`): Stylo has a process-global traversal lock and the engine
//! output capture redirects fd 1, so threads in one process cannot render concurrently. The parent re-executes
//! itself as `batch --worker` N times; each worker renders the jobs it is handed one after another, keeping the
//! user-agent stylesheet, the font tables and the allocator warm. With one worker (`--jobs 1`, or a single
//! job) the parent renders in its own process through the same loop.

use crate::cli::BatchArgs;
use crate::errors::{self, CliError, Level};
use crate::{options, render_pdf, write_atomic, Source};
use serde_json::{json, Map, Value};
use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// Exit code of `htmlpdf batch` when at least one job failed (every result line says which).
pub const EXIT_JOBS_FAILED: i32 = 6;

const JOB_KEYS: &[&str] = &["id", "input", "html", "output", "options", "strict"];

/// Entry point. Returns the process exit code (0, or `EXIT_JOBS_FAILED`).
pub fn run(args: &BatchArgs) -> Result<i32, CliError> {
    if args.worker {
        return Ok(
            worker_loop(std::io::stdin().lock().lines().map_while(Result::ok), |l| {
                emit_stdout(&l)
            })
            .0,
        );
    }

    let mut lines = Vec::new();
    for l in std::io::stdin().lock().lines() {
        let l = l.map_err(|e| CliError::input(format!("cannot read jobs from stdin: {e}")))?;
        if !l.trim().is_empty() {
            lines.push(l);
        }
    }
    if lines.is_empty() {
        return Ok(0);
    }
    let want = args.jobs.unwrap_or_else(|| {
        std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1)
    });
    let workers = want.min(lines.len()).max(1);
    if workers == 1 {
        return Ok(worker_loop(lines.into_iter(), |l| emit_stdout(&l)).0);
    }
    Ok(run_pool(lines, workers))
}

fn emit_stdout(line: &str) {
    let out = std::io::stdout();
    let mut lock = out.lock();
    let _ = writeln!(lock, "{line}");
    let _ = lock.flush();
}

/// Render each job line in this process, calling `sink` with every result line. Returns the exit code and
/// the number of failed jobs.
fn worker_loop(lines: impl Iterator<Item = String>, mut sink: impl FnMut(String)) -> (i32, usize) {
    // The documents are dropped after layout (a one-shot process leaks them to exit sooner), so memory stays flat.
    fulgur_blitz::engine::set_leak_documents(false);
    let mut failed = 0;
    for line in lines {
        if line.trim().is_empty() {
            continue;
        }
        let result = run_job(&line);
        if result["ok"] != json!(true) {
            failed += 1;
        }
        sink(result.to_string());
    }
    (if failed == 0 { 0 } else { EXIT_JOBS_FAILED }, failed)
}

/// Run one job line and build its result object.
pub fn run_job(line: &str) -> Value {
    let started = Instant::now();
    errors::begin_collect();
    let mut id = Value::Null;
    let outcome = run_job_inner(line, &mut id);
    let warnings = errors::end_collect();
    let ms = started.elapsed().as_millis() as u64;
    let mut r = Map::new();
    r.insert("id".into(), id);
    match outcome {
        Ok((output, bytes)) => {
            r.insert("ok".into(), json!(true));
            r.insert("output".into(), json!(output));
            r.insert("bytes".into(), json!(bytes));
        }
        Err(e) => {
            r.insert("ok".into(), json!(false));
            let mut err = errors::build_object(Level::Error, e.code, &e.message, &e.extra);
            if let Value::Object(o) = &mut err {
                o.remove("level");
                o.insert("exit".into(), json!(e.exit));
            }
            r.insert("error".into(), err);
        }
    }
    r.insert("warnings".into(), Value::Array(warnings));
    r.insert("ms".into(), json!(ms));
    Value::Object(r)
}

fn invalid_job(message: impl Into<String>) -> CliError {
    CliError {
        exit: errors::EXIT_USAGE,
        code: "invalid_job",
        message: message.into(),
        extra: Value::Null,
    }
}

fn run_job_inner(line: &str, id_out: &mut Value) -> Result<(String, usize), CliError> {
    let job: Value = serde_json::from_str(line)
        .map_err(|e| invalid_job(format!("the job line is not valid JSON: {e}")))?;
    let Value::Object(job) = job else {
        return Err(invalid_job("a job must be a JSON object"));
    };
    if let Some(id) = job.get("id") {
        *id_out = id.clone();
    }
    for k in job.keys() {
        if !JOB_KEYS.contains(&k.as_str()) {
            errors::warn_with(
                "unknown_job_field",
                &format!("unknown job field `{k}` ignored"),
                json!({ "field": k }),
            );
        }
    }
    let string = |key: &str| -> Result<Option<String>, CliError> {
        match job.get(key) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::String(s)) => Ok(Some(s.clone())),
            Some(_) => Err(invalid_job(format!("`{key}` must be a string"))),
        }
    };
    let input = string("input")?;
    let html = string("html")?;
    let output = string("output")?.ok_or_else(|| invalid_job("a job needs an `output` path"))?;
    if output.is_empty() || output == "-" {
        return Err(invalid_job(
            "`output` must be a file path (a batch cannot write PDFs to stdout)",
        ));
    }
    let strict = match job.get("strict") {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(_) => return Err(invalid_job("`strict` must be a boolean")),
    };
    let source = match (input, html) {
        (Some(p), None) if !p.is_empty() && p != "-" => Source::File(p),
        (None, Some(h)) => Source::Html(h),
        (Some(_), Some(_)) => return Err(invalid_job("give either `input` or `html`, not both")),
        _ => {
            return Err(invalid_job(
                "a job needs `input` (a file path) or `html` (the document text)",
            ))
        }
    };
    let opts = match job.get("options") {
        None | Some(Value::Null) => options::Options::parse("")?,
        Some(v @ Value::Object(_)) => options::Options::parse(&v.to_string())?,
        Some(_) => return Err(invalid_job("`options` must be an object")),
    };
    let pdf = render_pdf(source, &opts, strict)?;
    write_atomic(std::path::Path::new(&output), &pdf)?;
    Ok((output, pdf.len()))
}

struct Worker {
    child: std::process::Child,
    stdin: std::process::ChildStdin,
    stdout: BufReader<std::process::ChildStdout>,
}

fn spawn_worker() -> std::io::Result<Worker> {
    let exe = std::env::current_exe()?;
    let mut child = Command::new(exe)
        .args(["batch", "--worker"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()?;
    let stdin = child
        .stdin
        .take()
        .ok_or_else(|| std::io::Error::other("no stdin"))?;
    let stdout = BufReader::new(
        child
            .stdout
            .take()
            .ok_or_else(|| std::io::Error::other("no stdout"))?,
    );
    Ok(Worker {
        child,
        stdin,
        stdout,
    })
}

/// One round trip: send the job, wait for its result line.
fn ask(w: &mut Worker, line: &str) -> Option<String> {
    writeln!(w.stdin, "{line}").ok()?;
    w.stdin.flush().ok()?;
    let mut out = String::new();
    match w.stdout.read_line(&mut out) {
        Ok(n) if n > 0 => Some(out.trim_end().to_string()),
        _ => None,
    }
}

fn crashed_result(line: &str, why: &str) -> String {
    let id = serde_json::from_str::<Value>(line)
        .ok()
        .and_then(|v| v.get("id").cloned())
        .unwrap_or(Value::Null);
    json!({
        "id": id,
        "ok": false,
        "error": { "code": "worker_failed", "message": why, "exit": errors::EXIT_UNEXPECTED },
        "warnings": [],
        "ms": 0,
    })
    .to_string()
}

fn run_pool(lines: Vec<String>, workers: usize) -> i32 {
    let queue = Arc::new(Mutex::new(lines.into_iter().collect::<VecDeque<_>>()));
    let failed = Arc::new(AtomicUsize::new(0));
    let threads: Vec<_> = (0..workers)
        .map(|_| {
            let queue = Arc::clone(&queue);
            let failed = Arc::clone(&failed);
            std::thread::spawn(move || {
                let mut worker: Option<Worker> = None;
                loop {
                    let Some(line) = queue.lock().unwrap_or_else(|e| e.into_inner()).pop_front() else { break };
                    if worker.is_none() {
                        worker = spawn_worker().ok();
                    }
                    let reply = match worker.as_mut() {
                        Some(w) => ask(w, &line),
                        None => None,
                    };
                    let result = match reply {
                        Some(r) => r,
                        None => {
                            // The worker died (out of memory, abort) or could not start: report this job and start afresh.
                            let why = match worker.take() {
                                Some(mut w) => {
                                    let _ = w.child.kill();
                                    let status = w.child.wait().map(|s| s.to_string()).unwrap_or_default();
                                    format!("the worker process ended while rendering this job ({status})")
                                }
                                None => "could not start a worker process".to_string(),
                            };
                            crashed_result(&line, &why)
                        }
                    };
                    if serde_json::from_str::<Value>(&result).ok().and_then(|v| v["ok"].as_bool()) != Some(true) {
                        failed.fetch_add(1, Ordering::SeqCst);
                    }
                    emit_stdout(&result);
                }
                if let Some(mut w) = worker {
                    drop(w.stdin);
                    let _ = w.child.wait();
                }
            })
        })
        .collect();
    for t in threads {
        let _ = t.join();
    }
    if failed.load(Ordering::SeqCst) == 0 {
        0
    } else {
        EXIT_JOBS_FAILED
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_lines_become_failed_results_not_panics() {
        for (line, code) in [
            ("not json", "invalid_job"),
            ("[1]", "invalid_job"),
            (r#"{"id":1,"input":"a.html"}"#, "invalid_job"),
            (r#"{"id":1,"output":"o.pdf"}"#, "invalid_job"),
            (
                r#"{"id":1,"input":"a","html":"b","output":"o.pdf"}"#,
                "invalid_job",
            ),
            (r#"{"id":1,"html":"x","output":"-"}"#, "invalid_job"),
            (
                r#"{"id":1,"html":"x","output":"o.pdf","options":[]}"#,
                "invalid_job",
            ),
            (
                r#"{"id":1,"html":"x","output":"o.pdf","options":{"orientation":"sideways"}}"#,
                "invalid_option",
            ),
            (
                r#"{"id":"a","input":"/no/such/file.html","output":"o.pdf"}"#,
                "input_unreadable",
            ),
        ] {
            let r = run_job(line);
            assert_eq!(r["ok"], json!(false), "{line}");
            assert_eq!(r["error"]["code"], json!(code), "{line}");
        }
        assert_eq!(
            run_job(r#"{"id":7,"input":"/no/such","output":"o.pdf"}"#)["id"],
            json!(7)
        );
    }
}
