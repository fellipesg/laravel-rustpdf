//! Diagnostics (JSON Lines on stderr) and the CLI error type with its exit codes.
//!
//! Every byte written to stderr goes through [`emit`], so stderr is always valid JSON Lines:
//! `{"level":"warn"|"error","code":"snake_case","message":"...", ...extra}`.

use serde_json::{json, Map, Value};
use std::io::Write;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

pub const EXIT_UNEXPECTED: i32 = 1;
pub const EXIT_USAGE: i32 = 2;
pub const EXIT_INPUT: i32 = 3;
pub const EXIT_RENDER: i32 = 4;
pub const EXIT_OUTPUT: i32 = 5;

/// Engine messages are capped so a pathological document cannot flood stderr.
const MAX_ENGINE_MESSAGES: usize = 100;

static ASSET_WARNINGS: AtomicUsize = AtomicUsize::new(0);
static ENGINE_MESSAGES: AtomicUsize = AtomicUsize::new(0);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Warn,
    Error,
}

impl Level {
    fn as_str(self) -> &'static str {
        match self {
            Level::Warn => "warn",
            Level::Error => "error",
        }
    }
}

/// Where diagnostics go while a batch job runs: `Some` collects them (they become the job's `warnings` in its
/// result line) instead of writing to stderr.
static COLLECTOR: Mutex<Option<Vec<Value>>> = Mutex::new(None);

/// Start collecting diagnostics for one batch job and reset the per-run counters (`--strict`, engine cap).
pub fn begin_collect() {
    ASSET_WARNINGS.store(0, Ordering::SeqCst);
    ENGINE_MESSAGES.store(0, Ordering::SeqCst);
    *COLLECTOR.lock().unwrap_or_else(|e| e.into_inner()) = Some(Vec::new());
}

/// Stop collecting and return what was collected.
pub fn end_collect() -> Vec<Value> {
    COLLECTOR
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .take()
        .unwrap_or_default()
}

/// The diagnostic as a JSON object. `extra` must be a JSON object or null.
pub fn build_object(level: Level, code: &str, message: &str, extra: &Value) -> Value {
    let mut obj = Map::new();
    obj.insert("level".into(), json!(level.as_str()));
    obj.insert("code".into(), json!(code));
    obj.insert("message".into(), json!(message));
    if let Value::Object(fields) = extra {
        for (k, v) in fields {
            if !matches!(k.as_str(), "level" | "code" | "message") {
                obj.insert(k.clone(), v.clone());
            }
        }
    }
    Value::Object(obj)
}

/// Build one diagnostic line (without the trailing newline). `extra` must be a JSON object or null.
pub fn format_line(level: Level, code: &str, message: &str, extra: &Value) -> String {
    build_object(level, code, message, extra).to_string()
}

pub fn emit(level: Level, code: &str, message: &str, extra: Value) {
    if level == Level::Warn && code.starts_with("asset_") {
        ASSET_WARNINGS.fetch_add(1, Ordering::SeqCst);
    }
    {
        let mut c = COLLECTOR.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(v) = c.as_mut() {
            v.push(build_object(level, code, message, &extra));
            return;
        }
    }
    let line = format_line(level, code, message, &extra);
    let stderr = std::io::stderr();
    let mut lock = stderr.lock();
    let _ = writeln!(lock, "{line}");
    let _ = lock.flush();
}

pub fn warn(code: &str, message: &str) {
    emit(Level::Warn, code, message, Value::Null);
}

pub fn warn_with(code: &str, message: &str, extra: Value) {
    emit(Level::Warn, code, message, extra);
}

/// Anything fulgur (or a library under it) reports: log records and stdout lines.
pub fn engine_message(message: &str, extra: Value) {
    let n = ENGINE_MESSAGES.fetch_add(1, Ordering::SeqCst);
    if n < MAX_ENGINE_MESSAGES {
        emit(Level::Warn, "engine", message, extra);
    } else if n == MAX_ENGINE_MESSAGES {
        emit(
            Level::Warn,
            "engine",
            &format!("further engine messages suppressed after {MAX_ENGINE_MESSAGES}"),
            Value::Null,
        );
    }
}

/// Number of `warn` diagnostics whose code starts with `asset_` emitted so far (`--strict`).
pub fn asset_warning_count() -> usize {
    ASSET_WARNINGS.load(Ordering::SeqCst)
}

/// A failure that ends the run with a given exit code.
#[derive(Debug)]
pub struct CliError {
    pub exit: i32,
    pub code: &'static str,
    pub message: String,
    pub extra: Value,
}

impl CliError {
    fn new(exit: i32, code: &'static str, message: impl Into<String>) -> Self {
        CliError {
            exit,
            code,
            message: message.into(),
            extra: Value::Null,
        }
    }

    pub fn usage(message: impl Into<String>) -> Self {
        Self::new(EXIT_USAGE, "usage", message)
    }

    pub fn invalid_options_json(message: impl Into<String>) -> Self {
        Self::new(EXIT_USAGE, "invalid_options_json", message)
    }

    /// An option has a bad value; `option` names the key.
    pub fn invalid_option(option: &str, message: impl Into<String>) -> Self {
        let mut e = Self::new(EXIT_USAGE, "invalid_option", message);
        e.extra = json!({ "option": option });
        e
    }

    pub fn input(message: impl Into<String>) -> Self {
        Self::new(EXIT_INPUT, "input_unreadable", message)
    }

    pub fn render(message: impl Into<String>) -> Self {
        Self::new(EXIT_RENDER, "render_failed", message)
    }

    pub fn strict(message: impl Into<String>) -> Self {
        Self::new(EXIT_RENDER, "strict_violation", message)
    }

    pub fn output(message: impl Into<String>) -> Self {
        Self::new(EXIT_OUTPUT, "output_unwritable", message)
    }

    pub fn emit(&self) {
        emit(Level::Error, self.code, &self.message, self.extra.clone());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_is_single_line_json_with_extras() {
        let l = format_line(
            Level::Warn,
            "asset_not_found",
            "multi\nline \"quoted\"",
            &json!({"url": "a.png"}),
        );
        assert!(!l.contains('\n'));
        let v: Value = serde_json::from_str(&l).unwrap();
        assert_eq!(v["level"], "warn");
        assert_eq!(v["code"], "asset_not_found");
        assert_eq!(v["message"], "multi\nline \"quoted\"");
        assert_eq!(v["url"], "a.png");
    }

    #[test]
    fn extras_cannot_overwrite_core_fields() {
        let l = format_line(
            Level::Error,
            "x",
            "m",
            &json!({"level": "warn", "code": "y"}),
        );
        let v: Value = serde_json::from_str(&l).unwrap();
        assert_eq!(v["level"], "error");
        assert_eq!(v["code"], "x");
    }

    #[test]
    fn exit_codes() {
        assert_eq!(CliError::usage("x").exit, 2);
        assert_eq!(CliError::invalid_options_json("x").exit, 2);
        assert_eq!(CliError::invalid_option("a", "x").exit, 2);
        assert_eq!(CliError::input("x").exit, 3);
        assert_eq!(CliError::render("x").exit, 4);
        assert_eq!(CliError::strict("x").exit, 4);
        assert_eq!(CliError::output("x").exit, 5);
    }
}
