//! `htmlpdf batch`: the contract (results, exit code, failure isolation) and, above all, that a document
//! rendered in a batch is byte-identical to the same document rendered alone.

mod common;
use common::*;
use serde_json::{json, Value};
use std::fs;
use std::path::Path;

const HTML_FIXTURES: &[&str] = &[
    "accents.html",
    "font-alias.html",
    "font-face.html",
    "images.html",
    "link.html",
    "margin-boxes.html",
    "table-collapse-pages.html",
    "table-collapse.html",
    "table-rowspan-pages.html",
];

fn batch(jobs: &[Value], extra: &[&str]) -> (Out, Vec<Value>) {
    let input: String = jobs.iter().map(|j| format!("{j}\n")).collect();
    let mut args = vec!["batch"];
    args.extend_from_slice(extra);
    let o = run(&args, Some(input.as_bytes()));
    let results = String::from_utf8_lossy(&o.stdout)
        .lines()
        .map(|l| {
            serde_json::from_str::<Value>(l)
                .unwrap_or_else(|e| panic!("stdout line is not JSON ({e}): {l:?}"))
        })
        .collect();
    (o, results)
}

fn by_id<'a>(results: &'a [Value], id: &Value) -> &'a Value {
    results
        .iter()
        .find(|r| &r["id"] == id)
        .unwrap_or_else(|| panic!("no result for {id}: {results:?}"))
}

fn render_alone(input: &Path, output: &Path, options: &Value) {
    let opts = options.to_string();
    let o = run(
        &[
            "render",
            "--input",
            input.to_str().unwrap(),
            "--output",
            output.to_str().unwrap(),
            "--options",
            &opts,
        ],
        None,
    );
    assert_eq!(o.code, 0, "{}", o.stderr);
}

/// Every fixture, with and without `collapse_adjacent_breaks`, as one batch of file inputs and as one of
/// inline HTML: the bytes equal the single-document run, with one worker and with several.
#[test]
fn batch_output_is_byte_identical_to_a_single_render() {
    let d = tempfile::tempdir().unwrap();
    let mut expected = Vec::new();
    let mut jobs = Vec::new();
    for (n, name) in HTML_FIXTURES.iter().enumerate() {
        for (collapse, variant) in [(false, 0), (true, 0), (false, 1), (true, 1)] {
            // Variant 0: Pacifico only. Variant 1: the embedded DejaVu / Liberation set and a paper size.
            let mut options = if variant == 0 {
                base_options()
            } else {
                json!({"paper": "letter", "margin": 12, "base_path": fixtures()})
            };
            options["collapse_adjacent_breaks"] = json!(collapse);
            let single = d
                .path()
                .join(format!("single-{n}-{collapse}-{variant}.pdf"));
            render_alone(&fixture(name), &single, &options);
            let id = format!("{name}:{collapse}:{variant}");
            let out = d.path().join(format!("batch-{n}-{collapse}-{variant}.pdf"));
            jobs.push(json!({"id": id, "input": fixture(name), "output": out, "options": options}));
            expected.push((id, single, out));
        }
    }
    // The same documents once more as inline HTML with an explicit base_path (what a view renders to), after
    // everything else, so state left behind by earlier documents would show.
    let html = fixture_html("accents.html");
    let single = d.path().join("single-inline.pdf");
    let mut options = base_options();
    options["base_path"] = json!(fixtures());
    let opts = options.to_string();
    let o = run(
        &[
            "render",
            "--options",
            &opts,
            "--output",
            single.to_str().unwrap(),
        ],
        Some(html.as_bytes()),
    );
    assert_eq!(o.code, 0, "{}", o.stderr);
    let out = d.path().join("batch-inline.pdf");
    jobs.push(json!({"id": "inline", "html": html, "output": out, "options": options}));
    expected.push(("inline".to_string(), single, out));

    for workers in ["1", "3"] {
        for (_, _, out) in &expected {
            let _ = fs::remove_file(out);
        }
        let (o, results) = batch(&jobs, &["--jobs", workers]);
        assert_eq!(
            o.code,
            0,
            "jobs {workers}: {}",
            String::from_utf8_lossy(&o.stdout)
        );
        assert_eq!(o.stderr, "");
        assert_eq!(results.len(), jobs.len());
        for (id, single, out) in &expected {
            let r = by_id(&results, &json!(id));
            assert_eq!(r["ok"], json!(true), "{id}: {r}");
            assert_eq!(
                fs::read(single).unwrap(),
                fs::read(out).unwrap(),
                "{id} differs from its single render (jobs {workers})"
            );
            assert_eq!(r["bytes"], json!(fs::metadata(out).unwrap().len()));
        }
    }
}

/// The same job twice in a row, and in two orders, must give the same bytes (no state leaks between documents).
#[test]
fn a_document_does_not_depend_on_what_was_rendered_before_it() {
    let d = tempfile::tempdir().unwrap();
    let job = |id: &str, name: &str| json!({"id": id, "input": fixture(name), "output": d.path().join(format!("{id}.pdf")), "options": base_options()});
    let (o, r) = batch(
        &[
            job("a1", "table-collapse.html"),
            job("b1", "font-face.html"),
            job("a2", "table-collapse.html"),
            job("b2", "font-face.html"),
            job("c", "images.html"),
            job("a3", "table-collapse.html"),
        ],
        &["--jobs", "1"],
    );
    assert_eq!(o.code, 0);
    assert!(r.iter().all(|x| x["ok"] == json!(true)));
    let read = |id: &str| fs::read(d.path().join(format!("{id}.pdf"))).unwrap();
    assert_eq!(read("a1"), read("a2"));
    assert_eq!(read("a1"), read("a3"));
    assert_eq!(read("b1"), read("b2"));
}

#[test]
fn a_failing_job_does_not_stop_the_others_and_sets_exit_6() {
    let d = tempfile::tempdir().unwrap();
    let out = |n: &str| d.path().join(n);
    let jobs = vec![
        json!({"id": 1, "html": "<p>one</p>", "output": out("1.pdf"), "options": base_options()}),
        json!({"id": 2, "input": "/no/such/file.html", "output": out("2.pdf")}),
        json!({"id": "three", "html": "<p>three</p>", "output": d.path().join("no/such/dir/3.pdf")}),
        json!({"id": 4, "html": "<p>four</p>", "output": out("4.pdf"), "options": {"orientation": "sideways"}}),
        json!({"id": 5, "html": "<p>five</p>", "output": out("5.pdf"), "options": base_options()}),
    ];
    for workers in ["1", "2"] {
        let (o, results) = batch(&jobs, &["--jobs", workers]);
        assert_eq!(o.code, 6, "jobs {workers}");
        assert_eq!(results.len(), 5);
        for id in [json!(1), json!(5)] {
            assert_eq!(by_id(&results, &id)["ok"], json!(true));
        }
        assert!(Path::new(&out("1.pdf")).is_file() && Path::new(&out("5.pdf")).is_file());
        for (id, code, exit) in [
            (json!(2), "input_unreadable", 3),
            (json!("three"), "output_unwritable", 5),
            (json!(4), "invalid_option", 2),
        ] {
            let r = by_id(&results, &id);
            assert_eq!(r["ok"], json!(false), "{r}");
            assert_eq!(r["error"]["code"], json!(code), "{r}");
            assert_eq!(r["error"]["exit"], json!(exit), "{r}");
            assert!(r["error"]["message"].is_string());
        }
        assert!(!out("2.pdf").exists() && !out("4.pdf").exists());
        assert_eq!(
            by_id(&results, &json!(4))["error"]["option"],
            json!("orientation")
        );
    }
}

#[test]
fn warnings_belong_to_their_own_job_and_strict_is_per_job() {
    let d = tempfile::tempdir().unwrap();
    let missing = r#"<p>x</p><img src="nope.png">"#;
    let (o, results) = batch(
        &[
            json!({"id": "warns", "html": missing, "output": d.path().join("w.pdf"), "options": {"base_path": d.path()}}),
            json!({"id": "clean", "html": "<p>x</p>", "output": d.path().join("c.pdf")}),
            json!({"id": "strict", "html": missing, "output": d.path().join("s.pdf"), "strict": true, "options": {"base_path": d.path()}}),
            json!({"id": "again", "html": missing, "output": d.path().join("a.pdf"), "options": {"base_path": d.path()}}),
        ],
        &["--jobs", "1"],
    );
    assert_eq!(o.code, 6);
    let codes = |id: &str| {
        by_id(&results, &json!(id))["warnings"]
            .as_array()
            .unwrap()
            .iter()
            .map(|w| w["code"].as_str().unwrap().to_string())
            .collect::<Vec<_>>()
    };
    assert_eq!(codes("warns"), vec!["asset_not_found"]);
    assert!(codes("clean").is_empty(), "{:?}", codes("clean"));
    // The same missing image is reported once per document, not once per process.
    assert_eq!(codes("again"), vec!["asset_not_found"]);
    assert_eq!(
        by_id(&results, &json!("warns"))["warnings"][0]["url"],
        json!("nope.png")
    );
    let s = by_id(&results, &json!("strict"));
    assert_eq!(s["ok"], json!(false));
    assert_eq!(s["error"]["code"], json!("strict_violation"));
    assert!(!d.path().join("s.pdf").exists());
    assert_eq!(by_id(&results, &json!("warns"))["ok"], json!(true));
}

#[test]
fn bad_job_lines_fail_that_line_only() {
    let d = tempfile::tempdir().unwrap();
    let ok = json!({"id": "ok", "html": "<p>x</p>", "output": d.path().join("ok.pdf")}).to_string();
    let input = format!(
        "not json\n\n[1]\n{ok}\n{}\n",
        json!({"id": "both", "html": "x", "input": "y", "output": "o.pdf", "extra": 1})
    );
    let o = run(&["batch", "--jobs", "2"], Some(input.as_bytes()));
    assert_eq!(o.code, 6);
    let results: Vec<Value> = String::from_utf8_lossy(&o.stdout)
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(results.len(), 4, "blank lines are skipped");
    assert_eq!(by_id(&results, &json!("ok"))["ok"], json!(true));
    assert_eq!(
        by_id(&results, &json!("both"))["error"]["code"],
        json!("invalid_job")
    );
    assert_eq!(
        results
            .iter()
            .filter(|r| r["id"].is_null() && r["error"]["code"] == "invalid_job")
            .count(),
        2
    );
}

#[test]
fn empty_input_is_a_successful_empty_batch_and_usage_errors_exit_2() {
    let o = run(&["batch"], Some(b""));
    assert_eq!((o.code, o.stdout.len(), o.stderr.as_str()), (0, 0, ""));
    let o = run(&["batch", "--jobs", "0"], Some(b""));
    assert_eq!(o.code, 2);
    assert!(o.has_code("usage"));
    let o = run(&["batch", "stray"], Some(b""));
    assert_eq!(o.code, 2);
}

#[test]
fn more_workers_than_jobs_and_default_jobs_work() {
    let d = tempfile::tempdir().unwrap();
    let jobs: Vec<Value> = (0..3).map(|i| json!({"id": i, "html": format!("<p>doc {i}</p>"), "output": d.path().join(format!("{i}.pdf")), "options": base_options()})).collect();
    for extra in [vec!["--jobs", "16"], vec![]] {
        let (o, results) = batch(&jobs, &extra);
        assert_eq!(o.code, 0);
        assert_eq!(results.len(), 3);
        for i in 0..3 {
            assert!(fs::read(d.path().join(format!("{i}.pdf")))
                .unwrap()
                .starts_with(b"%PDF-"));
        }
    }
}

/// Many documents through one worker: the process stays up and every PDF is right.
#[test]
fn a_long_run_in_one_process_keeps_rendering() {
    let d = tempfile::tempdir().unwrap();
    let jobs: Vec<Value> = (0..60)
        .map(|i| json!({"id": i, "html": format!("<!DOCTYPE html><h1>Fatura {i}</h1><table><tr><td>a</td><td>{i}</td></tr></table>"), "output": d.path().join(format!("{i}.pdf")), "options": base_options()}))
        .collect();
    let (o, results) = batch(&jobs, &["--jobs", "1"]);
    assert_eq!(o.code, 0);
    assert_eq!(results.len(), 60);
    for i in [0, 31, 59] {
        let pdf = fs::read(d.path().join(format!("{i}.pdf"))).unwrap();
        assert!(
            page_texts(&pdf)[0].contains(&format!("Fatura {i}")),
            "{:?}",
            page_texts(&pdf)
        );
    }
}
