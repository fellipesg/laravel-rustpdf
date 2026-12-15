#![allow(dead_code)]
//! Shared helpers for the integration and golden tests.

use lopdf::{Document, Object};
use serde_json::Value;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub struct Out {
    pub code: i32,
    pub stdout: Vec<u8>,
    pub stderr: String,
}

impl Out {
    /// Every stderr line must be a JSON object with `level`, `code` and `message`.
    pub fn diagnostics(&self) -> Vec<Value> {
        self.stderr
            .lines()
            .map(|l| {
                let v: Value = serde_json::from_str(l).unwrap_or_else(|e| {
                    panic!(
                        "stderr line is not JSON ({e}): {l:?}\nfull stderr:\n{}",
                        self.stderr
                    )
                });
                assert!(v.is_object(), "not an object: {l}");
                assert!(
                    matches!(v["level"].as_str(), Some("warn" | "error")),
                    "bad level: {l}"
                );
                assert!(
                    v["code"].as_str().is_some_and(|c| !c.is_empty()
                        && c.chars().all(|ch| ch.is_ascii_lowercase() || ch == '_')),
                    "bad code: {l}"
                );
                assert!(v["message"].is_string(), "no message: {l}");
                v
            })
            .collect()
    }

    pub fn codes(&self) -> Vec<String> {
        self.diagnostics()
            .iter()
            .map(|d| d["code"].as_str().unwrap().to_string())
            .collect()
    }

    pub fn has_code(&self, code: &str) -> bool {
        self.codes().iter().any(|c| c == code)
    }

    pub fn find(&self, code: &str) -> Option<Value> {
        self.diagnostics().into_iter().find(|d| d["code"] == code)
    }

    pub fn is_pdf(&self) -> bool {
        self.stdout.starts_with(b"%PDF-")
    }
}

pub fn bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_htmlpdf"))
}

pub fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

pub fn fixture(name: &str) -> PathBuf {
    fixtures().join(name)
}

pub fn run(args: &[&str], stdin: Option<&[u8]>) -> Out {
    run_env(args, stdin, &[])
}

pub fn run_env(args: &[&str], stdin: Option<&[u8]>, env: &[(&str, &str)]) -> Out {
    let mut child = Command::new(bin())
        .args(args)
        .envs(env.iter().copied())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn htmlpdf");
    {
        let mut si = child.stdin.take().unwrap();
        if let Some(data) = stdin {
            // The child may exit before reading everything (usage errors); ignore EPIPE.
            let _ = si.write_all(data);
        }
    }
    let o = child.wait_with_output().unwrap();
    Out {
        code: o.status.code().unwrap_or(-1),
        stdout: o.stdout,
        stderr: String::from_utf8_lossy(&o.stderr).into_owned(),
    }
}

/// Render `html` from stdin to stdout with the given options JSON.
pub fn render_html(html: &str, options: &Value) -> Out {
    let opts = options.to_string();
    run(&["render", "--options", &opts], Some(html.as_bytes()))
}

/// Options that make rendering text possible and deterministic: the bundled Pacifico font, and no
/// embedded DejaVu set (the tests that exercise it say so explicitly).
pub fn base_options() -> Value {
    serde_json::json!({
        "base_path": fixtures().to_str().unwrap(),
        "fonts": [fixture("assets/Pacifico-Regular.ttf").to_str().unwrap()],
        "default_font": "Pacifico",
        "default_fonts": false,
    })
}

pub fn parse(pdf: &[u8]) -> Document {
    Document::load_mem(pdf).expect("output is a parseable PDF")
}

pub fn page_count(pdf: &[u8]) -> usize {
    parse(pdf).get_pages().len()
}

/// Text of each page, decoded through the fonts' ToUnicode maps.
pub fn page_texts(pdf: &[u8]) -> Vec<String> {
    let doc = parse(pdf);
    doc.get_pages()
        .keys()
        .map(|n| doc.extract_text(&[*n]).unwrap_or_default())
        .collect()
}

pub fn base_font_names(pdf: &[u8]) -> Vec<String> {
    let doc = parse(pdf);
    let mut names = Vec::new();
    for obj in doc.objects.values() {
        if let Ok(d) = obj.as_dict() {
            if let Ok(Object::Name(n)) = d.get(b"BaseFont") {
                names.push(String::from_utf8_lossy(n).into_owned());
            }
        }
    }
    names.sort();
    names.dedup();
    names
}

/// Number of image XObjects in the file.
pub fn image_count(pdf: &[u8]) -> usize {
    let doc = parse(pdf);
    doc.objects
        .values()
        .filter(|o| matches!(o.as_stream(), Ok(s) if matches!(s.dict.get(b"Subtype"), Ok(Object::Name(n)) if n == b"Image")))
        .count()
}

/// The `cm` matrices that precede a `Do` in the page content: (width, height) of each drawn XObject, in points.
pub fn drawn_image_sizes(pdf: &[u8]) -> Vec<(f32, f32)> {
    let doc = parse(pdf);
    let mut out = Vec::new();
    for (_, id) in doc.get_pages() {
        let data = doc.get_page_content(id);
        let content = lopdf::content::Content::decode(&data).unwrap();
        let mut last = (0.0, 0.0);
        for op in content.operations {
            match op.operator.as_str() {
                "cm" if op.operands.len() == 6 => {
                    let f = |o: &Object| o.as_float().unwrap_or(0.0);
                    last = (f(&op.operands[0]), f(&op.operands[3]));
                }
                "Do" => out.push(last),
                _ => {}
            }
        }
    }
    out
}

pub fn fixture_html(name: &str) -> String {
    std::fs::read_to_string(fixture(name)).unwrap()
}
