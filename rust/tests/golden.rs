//! Golden tests: fixture HTML in, PDF out, then text, fonts, images and page counts checked.

mod common;
use common::*;
use serde_json::json;

fn rendered(html: &str, opts: &serde_json::Value) -> Vec<u8> {
    let o = render_html(html, opts);
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert!(o.is_pdf());
    o.diagnostics();
    o.stdout
}

#[test]
fn accents_survive_end_to_end() {
    let pdf = rendered(&fixture_html("accents.html"), &base_options());
    assert_eq!(page_count(&pdf), 1);
    let text = page_texts(&pdf).join("\n");
    assert!(text.contains("Relatório de Manutenção – São Paulo"), "{text:?}");
    assert!(text.contains("Ação, coração, informação, avaliação, conceição."), "{text:?}");
}

#[test]
fn custom_font_is_embedded_from_font_face_without_the_fonts_option() {
    let opts = json!({"base_path": fixtures().to_str().unwrap()});
    let o = render_html(&fixture_html("font-face.html"), &opts);
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert!(!o.has_code("no_fonts"), "the @font-face font counts as a registered font");
    assert!(!o.has_code("font_family_mismatch"), "{}", o.stderr);
    let names = base_font_names(&o.stdout);
    assert!(names.iter().any(|n| n.ends_with("+Pacifico-Regular")), "subset font name expected, got {names:?}");
    assert!(page_texts(&o.stdout)[0].contains("Relatório de Manutenção"));
}

#[test]
fn font_face_family_that_differs_from_the_font_file_name_is_reported() {
    let opts = json!({"base_path": fixtures().to_str().unwrap()});
    let o = render_html(&fixture_html("font-alias.html"), &opts);
    assert_eq!(o.code, 0, "{}", o.stderr);
    let d = o.find("font_family_mismatch").expect("mismatch reported");
    assert_eq!(d["declared"], "Brand");
    assert_eq!(d["actual"][0], "Pacifico");
    let names = base_font_names(&o.stdout);
    assert!(!names.iter().any(|n| n.contains("Pacifico")), "the alias does not match the Pacifico file: {names:?}");
    assert!(names.iter().any(|n| n.ends_with("DejaVuSans")), "so the text falls back to the embedded DejaVu Sans: {names:?}");
}

#[test]
fn custom_font_from_the_fonts_option_directory() {
    let mut opts = json!({"base_path": fixtures().to_str().unwrap(), "default_font": "Pacifico"});
    opts["fonts"] = json!([fixture("assets").to_str().unwrap()]);
    let pdf = rendered("<html><body><p>Diretório de fontes</p></body></html>", &opts);
    assert!(base_font_names(&pdf).iter().any(|n| n.ends_with("Pacifico-Regular")));
}

#[test]
fn images_png_jpeg_and_css_background_are_present() {
    let pdf = rendered(&fixture_html("images.html"), &base_options());
    assert_eq!(image_count(&pdf), 2, "logo.png (used twice, one XObject) and photo.jpg");
    let sizes = drawn_image_sizes(&pdf);
    assert_eq!(sizes.len(), 3, "img logo, img photo, css background: {sizes:?}");
    let jpeg = sizes.iter().find(|(w, _)| (*w - 225.0).abs() < 1.0).expect("photo.jpg is drawn at its CSS width of 300px = 225pt");
    assert!(jpeg.1.abs() > 100.0, "and it has a height (640x400 at 225pt wide is ~141pt): {sizes:?}");
}

#[test]
fn linked_stylesheet_is_inlined_with_its_own_relative_urls() {
    let opts = json!({"base_path": fixtures().to_str().unwrap()});
    let o = render_html(&fixture_html("link.html"), &opts);
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert_eq!(image_count(&o.stdout), 1, "the background from css/app.css (../assets/logo.png) is found");
    assert!(base_font_names(&o.stdout).iter().any(|n| n.ends_with("Pacifico-Regular")), "and so is its @font-face font");
    assert!(page_texts(&o.stdout)[0].contains("Folha de estilo externa"));
}

#[test]
fn data_uri_images_and_fonts_keep_working() {
    use base64::Engine as _;
    let b64 = |p: &str| base64::engine::general_purpose::STANDARD.encode(std::fs::read(fixture(p)).unwrap());
    let html = format!(
        r#"<html><head><style>
            @font-face {{ font-family: "Pacifico"; src: url(data:font/ttf;base64,{font}) format("truetype"); }}
            body {{ font-family: "Pacifico"; }}
            .bg {{ width: 60px; height: 20px; background: url("data:image/png;base64,{png}") no-repeat; background-size: 60px 20px; }}
        </style></head>
        <body><p>Data URI</p><img src="data:image/png;base64,{png}" width="60" height="20"><div class="bg"></div>
        <img src="data:image/jpeg;base64,{jpg}" style="width:100px"></body></html>"#,
        font = b64("assets/Pacifico-Regular.ttf"),
        png = b64("assets/logo.png"),
        jpg = b64("assets/photo.jpg"),
    );
    let o = render_html(&html, &json!({}));
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert!(base_font_names(&o.stdout).iter().any(|n| n.ends_with("Pacifico-Regular")));
    assert_eq!(image_count(&o.stdout), 2);
    assert_eq!(drawn_image_sizes(&o.stdout).len(), 3);
    assert!(drawn_image_sizes(&o.stdout).iter().all(|(_, h)| h.abs() > 1.0), "the data: JPEG with only a CSS width has a height too");
}

fn table_html(rows: usize) -> String {
    let mut s = String::from(
        r#"<!DOCTYPE html><html><head><meta charset="utf-8"><style>
        @page { size: A4; margin: 15mm; }
        body { font-size: 12px; }
        table { width: 100%; }
        th, td { padding: 4px; text-align: left; }
        </style></head><body><h1>Manutenções</h1><table><thead><tr><th>Código</th><th>Descrição</th></tr></thead><tbody>"#,
    );
    for i in 1..=rows {
        s.push_str(&format!("<tr><td>OS-{i:04}</td><td>Troca de óleo e filtro, revisão geral do veículo</td></tr>"));
    }
    s.push_str("<tr><td>ÚLTIMA-LINHA</td><td>Fim da tabela</td></tr></tbody></table></body></html>");
    s
}

#[test]
fn long_table_spans_pages_keeps_the_header_and_its_last_row() {
    let pdf = rendered(&table_html(200), &base_options());
    let pages = page_count(&pdf);
    assert!(pages >= 3, "200 rows must not fit on {pages} page(s)");
    let texts = page_texts(&pdf);
    assert!(texts[0].contains("OS-0001"));
    assert!(texts.last().unwrap().contains("ÚLTIMA-LINHA"), "last row is on the last page");
    assert!(texts.iter().all(|t| t.contains("Descrição")), "thead repeats on every page");
    let all = texts.join("\n");
    for i in [1, 57, 123, 200] {
        assert!(all.contains(&format!("OS-{i:04}")), "row {i} is present");
    }
}

#[test]
fn margin_boxes_count_pages_with_counter_page_and_counter_pages() {
    let pdf = rendered(&fixture_html("margin-boxes.html"), &base_options());
    let n = page_count(&pdf);
    assert_eq!(n, 4);
    let texts = page_texts(&pdf);
    assert!(texts[1].contains(&format!("Página 2 de {n}")), "{:?}", texts[1]);
    assert!(texts[0].contains(&format!("Página 1 de {n}")), "{:?}", texts[0]);
    assert!(texts[n - 1].contains(&format!("Página {n} de {n}")));
    assert!(texts.iter().all(|t| t.contains("Relatório operacional")), "the top margin box is on every page");
}

/// Regression guard for the JPEG workaround. If fulgur ever fixes the zero-height bug this test
/// fails: remove the workaround in `assets::fix_jpeg` and this test, and update README.md.
#[test]
fn fulgur_still_collapses_a_jpeg_that_only_has_a_css_width() {
    let mut bundle = fulgur::AssetBundle::new();
    bundle.add_image("photo.jpg", std::fs::read(fixture("assets/photo.jpg")).unwrap());
    let engine = fulgur::Engine::builder().system_fonts(false).assets(bundle).build();
    let pdf = engine.render(r#"<html><body><img src="photo.jpg" style="width:300px"></body></html>"#).unwrap();
    assert_eq!(drawn_image_sizes(&pdf).len(), 0, "upstream bug: the JPEG is not drawn");

    // The same document through htmlpdf draws it.
    let o = render_html(
        r#"<html><body><img src="assets/photo.jpg" style="width:300px"></body></html>"#,
        &json!({"base_path": fixtures().to_str().unwrap()}),
    );
    let sizes = drawn_image_sizes(&o.stdout);
    assert_eq!(sizes.len(), 1);
    assert!((sizes[0].0 - 225.0).abs() < 1.0 && sizes[0].1.abs() > 100.0, "{sizes:?}");
}

#[test]
fn jpeg_with_author_dimensions_is_left_exactly_as_authored() {
    let html = r#"<html><body><img src="assets/photo.jpg" width="200" height="50"></body></html>"#;
    let pdf = rendered(html, &json!({"base_path": fixtures().to_str().unwrap()}));
    let sizes = drawn_image_sizes(&pdf);
    assert_eq!(sizes.len(), 1);
    assert!((sizes[0].0 - 150.0).abs() < 0.5 && (sizes[0].1.abs() - 37.5).abs() < 0.5, "200x50 px = 150x37.5 pt: {sizes:?}");
}

#[test]
fn document_text_without_assets_is_not_rewritten_or_slowed() {
    // No <img>, url() or <link>: the HTML goes to the engine untouched, with no asset diagnostics at all.
    let o = render_html(&table_html(30), &base_options());
    assert_eq!(o.code, 0);
    assert_eq!(o.stderr, "");
}

// ---- embedded default fonts (DejaVu) ---------------------------------------------------------------

fn dejavu_names(pdf: &[u8]) -> Vec<String> {
    base_font_names(pdf).into_iter().filter_map(|n| n.split_once('+').map(|(_, f)| f.to_string())).collect()
}

#[test]
fn plain_html_without_any_font_configuration_renders_text_in_dejavu_sans() {
    let o = render_html("<html><body><h3><b>Relatório de Manutenção – São Paulo</b></h3><p>Texto <b>forte</b> e <i>inclinado</i>.</p></body></html>", &json!({}));
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert!(!o.has_code("no_fonts"), "{}", o.stderr);
    let text = page_texts(&o.stdout).join("\n");
    assert!(text.contains("Relatório de Manutenção – São Paulo"), "{text:?}");
    assert!(text.contains("forte") && text.contains("inclinado"), "{text:?}");
    let names = dejavu_names(&o.stdout);
    assert!(names.contains(&"DejaVuSans".to_string()), "{names:?}");
    assert!(names.contains(&"DejaVuSans-Bold".to_string()), "bold face for <b>/<h1>: {names:?}");
    assert!(names.contains(&"DejaVuSans-Oblique".to_string()), "oblique face for <i>: {names:?}");
    assert!(names.iter().all(|n| n.starts_with("DejaVuSans")), "nothing but DejaVu Sans: {names:?}");
}

#[test]
fn generic_families_map_to_dejavu_sans_serif_and_mono() {
    let html = r#"<html><head><style>
        .a { font-family: sans-serif } .b { font-family: serif } .c { font-family: monospace }
        .d { font-family: Arial, Helvetica, sans-serif } .e { font-family: Georgia, "Times New Roman", serif }
        .f { font-family: "Courier New", monospace } .g { font-family: Verdana } .h { font: italic 14px/1.2 serif }
        </style></head><body>
        <p class="a">AAA</p><p class="b">BBB</p><p class="c">CCC</p><p class="d">DDD</p><p class="e">EEE</p>
        <p class="f">FFF</p><p class="g">GGG</p><p class="h">HHH</p><p style="font-family: serif">III</p>
        <pre>JJJ</pre></body></html>"#;
    let o = render_html(html, &json!({}));
    assert_eq!(o.code, 0, "{}", o.stderr);
    let text = page_texts(&o.stdout).join("\n");
    for t in ["AAA", "BBB", "CCC", "DDD", "EEE", "FFF", "GGG", "HHH", "III", "JJJ"] {
        assert!(text.contains(t), "{t} not drawn: {text:?}");
    }
    let names = dejavu_names(&o.stdout);
    for expected in ["DejaVuSans", "DejaVuSerif", "DejaVuSerif-Italic", "DejaVuSansMono"] {
        assert!(names.contains(&expected.to_string()), "{expected} missing: {names:?}");
    }
}

#[test]
fn each_generic_family_alone_uses_its_own_dejavu_face() {
    for (css, face) in [("sans-serif", "DejaVuSans"), ("serif", "DejaVuSerif"), ("monospace", "DejaVuSansMono"), ("system-ui", "DejaVuSans"), ("ui-monospace", "DejaVuSansMono")] {
        let o = render_html(&format!("<html><body><p style=\"font-family: {css}\">texto</p></body></html>"), &json!({}));
        assert_eq!(o.code, 0, "{}", o.stderr);
        assert_eq!(dejavu_names(&o.stdout), vec![face.to_string()], "{css}");
    }
}

#[test]
fn generic_families_in_a_linked_stylesheet_and_css_variables_are_mapped() {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("app.css"), ":root{--font-body: ui-serif, Georgia, serif} body{font-family: var(--font-body)} code{font-family: ui-monospace, monospace}").unwrap();
    let html = r#"<html><head><link rel="stylesheet" href="app.css"></head><body><p>Serifada</p><code>mono</code></body></html>"#;
    let o = render_html(html, &json!({"base_path": d.path().to_str().unwrap()}));
    assert_eq!(o.code, 0, "{}", o.stderr);
    let names = dejavu_names(&o.stdout);
    assert!(names.contains(&"DejaVuSerif".to_string()) && names.contains(&"DejaVuSansMono".to_string()), "{names:?}");
}

#[test]
fn author_fonts_and_the_fonts_option_win_over_the_embedded_set() {
    let mut opts = base_options();
    opts["default_fonts"] = json!(true);
    // Pacifico is named by the author (via the default_font option here and via font-family below).
    let o = render_html(r#"<html><body><p>Script</p><p style="font-family: Pacifico, sans-serif">Também script</p><p style="font-family: serif">Serifada</p></body></html>"#, &opts);
    assert_eq!(o.code, 0, "{}", o.stderr);
    let names = base_font_names(&o.stdout);
    assert!(names.iter().any(|n| n.ends_with("Pacifico-Regular")), "{names:?}");
    assert!(names.iter().any(|n| n.ends_with("DejaVuSerif")), "serif still maps to the embedded serif: {names:?}");
    assert!(!names.iter().any(|n| n.ends_with("DejaVuSans")), "DejaVu Sans is not drawn: Pacifico is the default: {names:?}");
}

#[test]
fn default_fonts_false_disables_the_embedded_set() {
    let o = render_html("<html><body><p style=\"font-family: sans-serif\">Texto</p></body></html>", &json!({"default_fonts": false}));
    assert_eq!(o.code, 0);
    assert!(base_font_names(&o.stdout).is_empty());
    assert!(o.has_code("no_fonts"));
}

#[test]
fn embedded_fonts_are_registered_by_need_and_keep_the_pdf_small() {
    let plain = render_html("<html><body><p>Texto</p></body></html>", &json!({}));
    assert!(plain.stdout.len() < 100_000, "only the used glyphs of DejaVu Sans are embedded: {} bytes", plain.stdout.len());
}

/// Guards patches/fulgur-blitz: upstream painted every border side with the top colour (fulgur-rs/fulgur#906).
#[test]
fn border_sides_are_stroked_in_their_own_colours() {
    let html = r#"<html><head><style>
        div { margin: 10px; }
        .a { color: navy; border-bottom: 4px solid #ff8800; }
        .f { border-left: 6px solid #ff8800; border-top: 4px solid #008000; }
        </style></head><body><div class="a">A</div><div class="f">F</div></body></html>"#;
    let pdf = rendered(html, &json!({"default_fonts": false}));
    let doc = parse(&pdf);
    let mut strokes: Vec<[f32; 3]> = Vec::new();
    for (_, id) in doc.get_pages() {
        let content = lopdf::content::Content::decode(&doc.get_page_content(id)).unwrap();
        for op in content.operations.iter().filter(|op| op.operator == "RG" && op.operands.len() == 3) {
            strokes.push([0, 1, 2].map(|i| op.operands[i].as_float().unwrap()));
        }
    }
    let has = |rgb: [f32; 3]| strokes.iter().any(|s| s.iter().zip(rgb).all(|(a, b)| (a - b).abs() < 0.01));
    assert!(has([1.0, 0.533, 0.0]), "orange border stroke missing: {strokes:?}");
    assert!(has([0.0, 0.502, 0.0]), "green top border stroke missing: {strokes:?}");
    assert!(!has([0.0, 0.0, 0.502]), "navy (the text colour) was used for a border: {strokes:?}");
}
