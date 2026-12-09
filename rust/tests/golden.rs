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
    assert!(base_font_names(&o.stdout).is_empty(), "the alias does not match, so the text falls back to nothing");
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
