//! Integration tests: the built binary, its exit codes and its stderr contract.

mod common;
use common::*;
use serde_json::json;
use std::fs;

const HELLO: &str = "<!DOCTYPE html><html><body><p>Olá, mundo</p></body></html>";

#[test]
fn version_prints_both_versions() {
    let o = run(&["--version"], None);
    assert_eq!(o.code, 0);
    let out = String::from_utf8(o.stdout).unwrap();
    let lines: Vec<_> = out.lines().collect();
    assert!(lines[0].starts_with("htmlpdf "), "{out}");
    assert_eq!(lines[1], "fulgur 0.41.0");
    assert_eq!(o.stderr, "");
}

#[test]
fn stdin_to_stdout_is_a_pdf_and_stdout_has_nothing_else() {
    let o = render_html(HELLO, &base_options());
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert!(o.is_pdf());
    assert!(
        o.stdout.ends_with(b"%%EOF\n") || o.stdout.ends_with(b"%%EOF"),
        "PDF must end at its trailer, nothing appended"
    );
    assert_eq!(page_count(&o.stdout), 1);
    o.diagnostics();
    assert_eq!(o.stderr, "", "a clean render writes nothing to stderr");
}

#[test]
fn no_options_at_all_works() {
    let o = run(&["render"], Some(HELLO.as_bytes()));
    assert_eq!(o.code, 0);
    assert!(o.is_pdf());
    // The embedded DejaVu set is on by default, so there is a font to draw with and nothing to warn about.
    assert!(!o.has_code("no_fonts"), "{}", o.stderr);
    assert!(
        base_font_names(&o.stdout)
            .iter()
            .any(|n| n.ends_with("DejaVuSans")),
        "{:?}",
        base_font_names(&o.stdout)
    );
}

#[test]
fn no_fonts_warns_only_when_the_embedded_set_is_disabled_too() {
    let o = render_html(HELLO, &json!({"default_fonts": false}));
    assert_eq!(o.code, 0);
    assert!(o.has_code("no_fonts"), "{}", o.stderr);
    assert!(base_font_names(&o.stdout).is_empty(), "no font, no text");
    assert!(o.find("no_fonts").unwrap()["message"]
        .as_str()
        .unwrap()
        .contains("default_fonts"));
}

#[test]
fn file_to_file_writes_atomically_and_prints_nothing() {
    let d = tempfile::tempdir().unwrap();
    let input = d.path().join("in.html");
    let output = d.path().join("out.pdf");
    fs::write(&input, HELLO).unwrap();
    let opts = base_options().to_string();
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
    assert!(
        o.stdout.is_empty(),
        "nothing but the PDF on stdout, and here the PDF went to the file"
    );
    assert!(fs::read(&output).unwrap().starts_with(b"%PDF-"));
    let leftovers: Vec<_> = fs::read_dir(d.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(
        leftovers.len(),
        2,
        "no temp files left behind: {leftovers:?}"
    );
}

#[test]
fn options_file_works() {
    let d = tempfile::tempdir().unwrap();
    let of = d.path().join("o.json");
    fs::write(&of, json!({"paper":"letter"}).to_string()).unwrap();
    let o = run(
        &["render", "--options-file", of.to_str().unwrap()],
        Some(HELLO.as_bytes()),
    );
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert_eq!(first_page_size(&o.stdout), (612.0, 792.0));
}

#[test]
fn a_file_input_resolves_relative_assets_against_its_own_directory() {
    let d = tempfile::tempdir().unwrap();
    fs::create_dir(d.path().join("assets")).unwrap();
    fs::copy(fixture("assets/logo.png"), d.path().join("assets/logo.png")).unwrap();
    fs::write(
        d.path().join("in.html"),
        r#"<html><body><img src="assets/logo.png" width="100" height="30"></body></html>"#,
    )
    .unwrap();
    let o = run(
        &[
            "render",
            "--input",
            d.path().join("in.html").to_str().unwrap(),
        ],
        None,
    );
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert_eq!(image_count(&o.stdout), 1);
}

// ---- exit codes ---------------------------------------------------------------------------------

fn assert_usage_error(o: &Out, code: &str) {
    assert_eq!(o.code, 2, "{}", o.stderr);
    assert!(o.stdout.is_empty(), "no stdout on failure");
    assert!(o.has_code(code), "expected `{code}` in {}", o.stderr);
    assert_eq!(o.diagnostics().last().unwrap()["level"], "error");
}

#[test]
fn exit_2_for_usage_errors() {
    assert_usage_error(&run(&[], None), "usage");
    assert_usage_error(&run(&["bogus"], None), "usage");
    assert_usage_error(&run(&["render", "--nope"], None), "usage");
    assert_usage_error(
        &run(&["render", "--options", "{}", "--options-file", "x"], None),
        "usage",
    );
    assert_usage_error(
        &run(
            &["render", "--options-file", "/no/such/file.json"],
            Some(b"x"),
        ),
        "usage",
    );
}

#[test]
fn exit_2_for_invalid_options_json_and_values() {
    assert_usage_error(
        &run(&["render", "--options", "{nope"], Some(HELLO.as_bytes())),
        "invalid_options_json",
    );
    assert_usage_error(
        &run(&["render", "--options", "[]"], Some(HELLO.as_bytes())),
        "invalid_options_json",
    );
    for bad in [
        json!({"paper":"a99"}),
        json!({"paper":[1,2,3]}),
        json!({"orientation":"diagonal"}),
        json!({"margin":-4}),
        json!({"margin":"3 parsecs"}),
        json!({"base_path":"/no/such/dir"}),
        json!({"chroot":"not-a-list"}),
        json!({"fonts":[1]}),
        json!({"system_fonts":"yes"}),
        json!({"dpi":0}),
        json!({"remote_enabled":"no"}),
        json!({"title":5}),
        json!({"collapse_adjacent_breaks":"yes"}),
    ] {
        let o = render_html(HELLO, &bad);
        assert_usage_error(&o, "invalid_option");
        let key = bad.as_object().unwrap().keys().next().unwrap().clone();
        assert_eq!(o.find("invalid_option").unwrap()["option"], key);
    }
}

#[test]
fn exit_3_when_the_input_cannot_be_read() {
    let o = run(&["render", "--input", "/no/such/input.html"], None);
    assert_eq!(o.code, 3);
    assert!(o.stdout.is_empty());
    assert!(o.has_code("input_unreadable"));
    let d = tempfile::tempdir().unwrap();
    let o = run(&["render", "--input", d.path().to_str().unwrap()], None);
    assert_eq!(o.code, 3, "a directory is not readable input");
    o.diagnostics();
}

#[test]
fn exit_4_when_the_engine_refuses_and_nothing_is_written() {
    // 150 mm margins on every side leave no content area on an A4 page.
    let o = render_html(HELLO, &json!({"margin": 150}));
    assert_eq!(o.code, 4, "{}", o.stderr);
    assert!(o.stdout.is_empty());
    assert!(o.has_code("render_failed"));

    let d = tempfile::tempdir().unwrap();
    let out = d.path().join("out.pdf");
    let opts = json!({"margin": 150}).to_string();

    // Fresh target: not created.
    let o = run(
        &[
            "render",
            "--output",
            out.to_str().unwrap(),
            "--options",
            &opts,
        ],
        Some(HELLO.as_bytes()),
    );
    assert_eq!(o.code, 4);
    assert!(!out.exists(), "a failed render must not leave a PDF");

    // Existing target: untouched.
    fs::write(&out, b"previous good pdf").unwrap();
    let o = run(
        &[
            "render",
            "--output",
            out.to_str().unwrap(),
            "--options",
            &opts,
        ],
        Some(HELLO.as_bytes()),
    );
    assert_eq!(o.code, 4);
    assert_eq!(fs::read(&out).unwrap(), b"previous good pdf");
    let names: Vec<_> = fs::read_dir(d.path())
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(names.len(), 1, "no temp file left behind: {names:?}");
}

#[test]
fn exit_5_when_the_output_cannot_be_written() {
    let d = tempfile::tempdir().unwrap();
    let opts = base_options().to_string();

    let missing = d.path().join("no/such/dir/out.pdf");
    let o = run(
        &[
            "render",
            "--output",
            missing.to_str().unwrap(),
            "--options",
            &opts,
        ],
        Some(HELLO.as_bytes()),
    );
    assert_eq!(o.code, 5, "{}", o.stderr);
    assert!(o.has_code("output_unwritable"));

    // The target is an existing directory: the final rename fails, and the temp file is cleaned up.
    let dir_target = d.path().join("target");
    fs::create_dir(&dir_target).unwrap();
    let o = run(
        &[
            "render",
            "--output",
            dir_target.to_str().unwrap(),
            "--options",
            &opts,
        ],
        Some(HELLO.as_bytes()),
    );
    assert_eq!(o.code, 5, "{}", o.stderr);
    o.diagnostics();
    let names: Vec<_> = fs::read_dir(d.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(
        names,
        vec!["target".to_string()],
        "no temp file left behind"
    );
}

// ---- diagnostics --------------------------------------------------------------------------------

#[test]
fn unknown_and_unsupported_options_warn_and_do_not_fail() {
    let mut opts = base_options();
    opts["colour_mode"] = json!("cmyk");
    opts["dpi"] = json!(150);
    opts["remote_enabled"] = json!(true); // no longer unsupported: it must not warn
    let o = render_html(HELLO, &opts);
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert!(o.is_pdf());
    let diags = o.diagnostics();
    assert!(diags
        .iter()
        .any(|d| d["code"] == "unknown_option" && d["option"] == "colour_mode"));
    let unsupported: Vec<_> = diags
        .iter()
        .filter(|d| d["code"] == "unsupported_option")
        .map(|d| d["option"].as_str().unwrap())
        .collect();
    assert_eq!(
        unsupported,
        vec!["dpi"],
        "dpi is reported exactly once, remote_enabled not at all"
    );
}

#[test]
fn engine_messages_never_reach_stdout_and_become_engine_warnings() {
    // fulgur 0.41 on Blitz 0.2 printed html5ever parse errors with println! ("ERROR: ..."), which would have
    // corrupted a PDF on stdout; render.rs redirects fd 1 and turns every line into an `engine` warning.
    // Blitz 0.3 no longer prints parse errors at all (like a browser), so misnested markup now produces
    // no message; what stays guaranteed is that nothing but the PDF reaches stdout and that any line the
    // engine does print would be reported as an `engine` warning (the capture is unchanged).
    let html =
        "<!DOCTYPE html><html><body><p><b>unclosed <i>mixed</b> up</i></p></div></body></html>";
    let o = render_html(html, &base_options());
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert!(
        o.is_pdf(),
        "stdout must start with the PDF, not engine text"
    );
    assert!(!String::from_utf8_lossy(&o.stdout).contains("ERROR:"));
    for engine in o.diagnostics().iter().filter(|d| d["code"] == "engine") {
        assert_eq!(engine["level"], "warn");
    }
}

/// A `<link rel="stylesheet">` that cannot be read (no `base_path`, or a file that is not there) must not
/// stop the document from being laid out: Blitz 0.3 holds layout back while a linked stylesheet is
/// pending, and every refused fetch has to be answered (the benchmark fixtures `link` and `tailwind`
/// rendered an empty page).
#[test]
fn an_unreadable_linked_stylesheet_does_not_blank_the_page() {
    let html = r#"<html><head><link rel="stylesheet" href="css/app.css"></head><body><p>Texto visivel</p></body></html>"#;
    let o = render_html(html, &json!({}));
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert!(
        page_texts(&o.stdout)[0].contains("Texto visivel"),
        "{:?}",
        page_texts(&o.stdout)
    );
    let o = render_html(html, &json!({"base_path": fixtures().to_str().unwrap()}));
    assert!(page_texts(&o.stdout)[0].contains("Texto visivel"));
    let o = render_html(
        &html.replace("css/app.css", "css/nope.css"),
        &json!({"base_path": fixtures().to_str().unwrap()}),
    );
    assert!(page_texts(&o.stdout)[0].contains("Texto visivel"));
}

#[test]
fn missing_assets_warn_with_the_url_and_exit_0() {
    let html = r#"<html><body><img src="assets/nope.png" width="10" height="10"><div style="background:url(missing/bg.png)"></div></body></html>"#;
    let o = render_html(html, &base_options());
    assert_eq!(o.code, 0, "{}", o.stderr);
    let diags: Vec<_> = o
        .diagnostics()
        .into_iter()
        .filter(|d| d["code"] == "asset_not_found")
        .collect();
    let urls: Vec<_> = diags
        .iter()
        .map(|d| d["url"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(urls, vec!["assets/nope.png", "missing/bg.png"]);
    assert!(diags.iter().all(|d| d["level"] == "warn"));
}

#[test]
fn images_the_engine_cannot_draw_warn_instead_of_vanishing() {
    let d = tempfile::tempdir().unwrap();
    fs::write(d.path().join("corrupt.png"), b"not a png at all").unwrap();
    fs::write(
        d.path().join("photo.webp"),
        b"RIFF\x24\x00\x00\x00WEBPVP8 \x18\x00\x00\x00\x30\x01\x00\x9d\x01\x2a\x01\x00\x01\x00",
    )
    .unwrap();
    let mut header_only = fs::read(fixture("assets/logo.png")).unwrap();
    header_only.truncate(12);
    fs::write(d.path().join("truncated.png"), header_only).unwrap();
    fs::copy(fixture("assets/logo.png"), d.path().join("ok.png")).unwrap();
    let html = format!(
        r#"<html><body><img src="corrupt.png"><img src="photo.webp"><img src="truncated.png"><img src="ok.png" width="10" height="10">
        <div style="background:url(data:image/png;base64,{})"></div></body></html>"#,
        "bm90IGEgcG5n" // "not a png"
    );
    let o = render_html(
        &html,
        &json!({"base_path": d.path(), "default_fonts": false}),
    );
    assert_eq!(o.code, 0, "{}", o.stderr);
    let diags: Vec<_> = o
        .diagnostics()
        .into_iter()
        .filter(|d| d["code"] == "asset_unsupported_format")
        .collect();
    let urls: Vec<_> = diags
        .iter()
        .map(|d| d["url"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(
        urls,
        vec![
            "corrupt.png",
            "photo.webp",
            "truncated.png",
            "data:image/png;base64,bm90IGEgcG5n"
        ],
        "{}",
        o.stderr
    );
    assert!(
        diags[1]["message"]
            .as_str()
            .unwrap()
            .contains("(found webp)"),
        "{}",
        diags[1]
    );
    assert_eq!(image_count(&o.stdout), 1, "the valid PNG is still drawn");

    let o = run(
        &[
            "render",
            "--strict",
            "--options",
            &json!({"base_path": d.path()}).to_string(),
        ],
        Some(html.as_bytes()),
    );
    assert_eq!(o.code, 4, "--strict catches them: {}", o.stderr);
}

#[test]
fn repeated_missing_asset_is_reported_once() {
    let html = r#"<html><body><img src="x.png"><img src="x.png"><img src="x.png"></body></html>"#;
    let o = render_html(html, &base_options());
    assert_eq!(
        o.codes().iter().filter(|c| *c == "asset_not_found").count(),
        1
    );
}

#[test]
fn remote_assets_are_skipped_with_a_warning_when_disabled() {
    let html = r#"<html><body><img src="https://example.com/a.png"><div style="background:url(//cdn.example.com/b.png)"></div></body></html>"#;
    let o = render_html(
        html,
        &json!({"remote_enabled": false, "fonts": [fixture("assets/Pacifico-Regular.ttf").to_str().unwrap()]}),
    );
    assert_eq!(o.code, 0, "{}", o.stderr);
    let urls: Vec<_> = o
        .diagnostics()
        .into_iter()
        .filter(|d| d["code"] == "remote_asset_skipped")
        .map(|d| d["url"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(
        urls,
        vec!["https://example.com/a.png", "//cdn.example.com/b.png"]
    );
    assert_eq!(image_count(&o.stdout), 0);
}

// ---- --strict -----------------------------------------------------------------------------------

#[test]
fn strict_turns_asset_warnings_into_exit_4_and_writes_nothing() {
    let d = tempfile::tempdir().unwrap();
    let out = d.path().join("out.pdf");
    let opts = base_options().to_string();
    let html = r#"<html><body><img src="assets/nope.png"></body></html>"#;

    let o = run(
        &[
            "render",
            "--strict",
            "--output",
            out.to_str().unwrap(),
            "--options",
            &opts,
        ],
        Some(html.as_bytes()),
    );
    assert_eq!(o.code, 4, "{}", o.stderr);
    assert!(o.has_code("asset_not_found") && o.has_code("strict_violation"));
    assert!(!out.exists());

    // The same document without --strict renders.
    let o = run(
        &[
            "render",
            "--output",
            out.to_str().unwrap(),
            "--options",
            &opts,
        ],
        Some(html.as_bytes()),
    );
    assert_eq!(o.code, 0);
    assert!(out.exists());
}

#[test]
fn strict_ignores_non_asset_warnings() {
    let mut opts = base_options();
    opts["colour_mode"] = json!(1);
    opts["remote_enabled"] = json!(false);
    let html = r#"<html><body><img src="https://example.com/a.png"><p>x</p></body></html>"#;
    let o = run(
        &["render", "--strict", "--options", &opts.to_string()],
        Some(html.as_bytes()),
    );
    assert_eq!(
        o.code, 0,
        "unknown_option and remote_asset_skipped are not asset_* codes: {}",
        o.stderr
    );
}

#[test]
fn strict_also_fails_on_files_outside_the_chroot() {
    let d = tempfile::tempdir().unwrap();
    let base = d.path().join("base");
    fs::create_dir(&base).unwrap();
    fs::copy(fixture("assets/logo.png"), d.path().join("secret.png")).unwrap();
    let html = r#"<html><body><img src="../secret.png" width="10" height="10"></body></html>"#;
    let opts = json!({"base_path": base.to_str().unwrap()}).to_string();
    let o = run(
        &["render", "--strict", "--options", &opts],
        Some(html.as_bytes()),
    );
    assert_eq!(o.code, 4);
    assert!(o.has_code("asset_outside_chroot"));
}

// ---- chroot, end to end ---------------------------------------------------------------------------

#[test]
fn traversal_and_symlink_escapes_are_refused_and_extra_chroot_allows() {
    let d = tempfile::tempdir().unwrap();
    let base = d.path().join("base");
    let outside = d.path().join("outside");
    fs::create_dir_all(&base).unwrap();
    fs::create_dir_all(&outside).unwrap();
    fs::copy(fixture("assets/logo.png"), outside.join("logo.png")).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(&outside, base.join("link")).unwrap();

    let html = r#"<html><body><img src="../outside/logo.png" width="10" height="10"><img src="link/logo.png" width="10" height="10"></body></html>"#;
    let opts = json!({"base_path": base.to_str().unwrap()}).to_string();
    let o = run(&["render", "--options", &opts], Some(html.as_bytes()));
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert_eq!(image_count(&o.stdout), 0);
    let outside_count = o
        .codes()
        .iter()
        .filter(|c| *c == "asset_outside_chroot")
        .count();
    assert_eq!(outside_count, if cfg!(unix) { 2 } else { 1 });

    // Allowing the directory makes both resolve.
    let opts = json!({"base_path": base.to_str().unwrap(), "chroot": [outside.to_str().unwrap()]})
        .to_string();
    let o = run(&["render", "--options", &opts], Some(html.as_bytes()));
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert!(!o.has_code("asset_outside_chroot"), "{}", o.stderr);
    assert_eq!(image_count(&o.stdout), 1, "same file, one XObject");
}

// ---- page setup and metadata ------------------------------------------------------------------------

fn first_page_size(pdf: &[u8]) -> (f32, f32) {
    let doc = parse(pdf);
    let (_, id) = doc.get_pages().into_iter().next().unwrap();
    let page = doc.get_dictionary(id).unwrap();
    let mb = page.get(b"MediaBox").unwrap().as_array().unwrap();
    let f = |i: usize| mb[i].as_float().unwrap();
    ((f(2) - f(0)).round(), (f(3) - f(1)).round())
}

#[test]
fn paper_and_orientation() {
    let size = |opts: serde_json::Value| first_page_size(&render_html(HELLO, &opts).stdout);
    assert_eq!(size(json!({"paper":"a4"})), (595.0, 842.0));
    assert_eq!(size(json!({"paper":"LETTER"})), (612.0, 792.0));
    assert_eq!(size(json!({"paper":"legal"})), (612.0, 1008.0));
    assert_eq!(size(json!({"paper":"a3"})), (842.0, 1191.0));
    assert_eq!(size(json!({"paper":"a5"})), (420.0, 595.0));
    assert_eq!(size(json!({"paper":[300,500]})), (300.0, 500.0));
    assert_eq!(
        size(json!({"paper":"a4","orientation":"landscape"})),
        (842.0, 595.0)
    );
    assert_eq!(
        size(json!({"paper":[300,500],"orientation":"landscape"})),
        (500.0, 300.0)
    );
    assert_eq!(size(json!({"orientation":"portrait"})), (595.0, 842.0));
}

#[test]
fn margin_moves_the_content() {
    // The first glyph run sits at the top-left of the content box: a bigger margin pushes it right and down.
    fn first_text_origin(pdf: &[u8]) -> (f32, f32) {
        let doc = parse(pdf);
        let (_, id) = doc.get_pages().into_iter().next().unwrap();
        let content = lopdf::content::Content::decode(&doc.get_page_content(id)).unwrap();
        for op in content.operations {
            if op.operator == "Tm" && op.operands.len() == 6 {
                return (
                    op.operands[4].as_float().unwrap(),
                    op.operands[5].as_float().unwrap(),
                );
            }
            if op.operator == "Td" && op.operands.len() == 2 {
                return (
                    op.operands[0].as_float().unwrap(),
                    op.operands[1].as_float().unwrap(),
                );
            }
        }
        panic!("no text positioning operator found");
    }
    let mut a = base_options();
    a["margin"] = json!("10mm");
    let mut b = base_options();
    b["margin"] = json!("30mm 40mm");
    let (ax, ay) = first_text_origin(&render_html(HELLO, &a).stdout);
    let (bx, by) = first_text_origin(&render_html(HELLO, &b).stdout);
    assert!(
        bx - ax > 60.0,
        "left margin grew by ~30mm = 85pt: {ax} -> {bx}"
    );
    assert!(
        (by - ay).abs() > 40.0,
        "top margin grew by ~20mm = 57pt: {ay} -> {by}"
    );
}

#[test]
fn title_author_and_lang_land_in_the_pdf() {
    let mut opts = base_options();
    opts["title"] = json!("Relatório 2026");
    opts["author"] = json!("Felipe");
    opts["lang"] = json!("pt-BR");
    let o = render_html(HELLO, &opts);
    assert_eq!(o.code, 0, "{}", o.stderr);
    let raw = String::from_utf8_lossy(&o.stdout).into_owned();
    let doc = parse(&o.stdout);
    let info_id = doc.trailer.get(b"Info").unwrap().as_reference().unwrap();
    let info = doc.get_dictionary(info_id).unwrap();
    let text = |k: &[u8]| lopdf::decode_text_string(info.get(k).unwrap()).unwrap();
    assert_eq!(text(b"Title"), "Relatório 2026");
    assert_eq!(text(b"Author"), "Felipe");
    assert!(raw.contains("pt-BR"), "document language is set");
}

#[test]
fn default_font_applies_when_the_document_sets_none_and_loses_to_the_document() {
    // Pacifico is the only font registered; without a default font the document has nothing to use.
    let opts_no_default = json!({"fonts": [fixture("assets/Pacifico-Regular.ttf").to_str().unwrap()], "default_fonts": false});
    let o = render_html("<html><body><p>Texto</p></body></html>", &opts_no_default);
    assert!(
        base_font_names(&o.stdout).is_empty(),
        "no font-family and no default_font: nothing matches the registered font"
    );

    let o = render_html("<html><body><p>Texto</p></body></html>", &base_options());
    assert!(base_font_names(&o.stdout)
        .iter()
        .any(|n| n.ends_with("Pacifico-Regular")));
    assert!(page_texts(&o.stdout)[0].contains("Texto"));

    // A document-level `html { font-family }` wins over the default: asking for a family that is not
    // registered leaves no usable font, which proves the default was not applied on top of it.
    let mut opts = base_options();
    opts["default_font"] = json!("Pacifico");
    let o = render_html(
        r#"<html><head><style>html{font-family:"Nonexistent"}</style></head><body><p>Texto</p></body></html>"#,
        &opts,
    );
    assert!(
        base_font_names(&o.stdout).is_empty(),
        "{:?}",
        base_font_names(&o.stdout)
    );
}

// Linux only: elsewhere the engine finds system fonts itself (CoreText on macOS) and the scan, with
// HTMLPDF_SYSTEM_FONT_DIRS, is not used.
#[cfg(target_os = "linux")]
#[test]
fn system_fonts_scans_the_font_directories_itself() {
    // The static binary cannot use fontconfig (it is dlopen-ed), so `system_fonts` walks the font
    // directories and registers what it finds. HTMLPDF_SYSTEM_FONT_DIRS points it at the fixtures.
    let opts = json!({"system_fonts": true, "default_font": "Pacifico", "default_fonts": false})
        .to_string();
    let dirs = fixture("assets");
    let o = run_env(
        &["render", "--options", &opts],
        Some(b"<html><body><p>Fonte do sistema</p></body></html>"),
        &[("HTMLPDF_SYSTEM_FONT_DIRS", dirs.to_str().unwrap())],
    );
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert!(!o.has_code("no_fonts"));
    assert!(base_font_names(&o.stdout)
        .iter()
        .any(|n| n.ends_with("Pacifico-Regular")));

    let empty = tempfile::tempdir().unwrap();
    let o = run_env(
        &["render", "--options", &opts],
        Some(b"<html><body><p>x</p></body></html>"),
        &[("HTMLPDF_SYSTEM_FONT_DIRS", empty.path().to_str().unwrap())],
    );
    assert_eq!(o.code, 0);
    let w = o
        .find("no_fonts")
        .expect("warned that nothing can draw text");
    assert!(w["message"]
        .as_str()
        .unwrap()
        .contains("system font directories"));
}
