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
    assert!(
        text.contains("Relatório de Manutenção – São Paulo"),
        "{text:?}"
    );
    assert!(
        text.contains("Ação, coração, informação, avaliação, conceição."),
        "{text:?}"
    );
}

#[test]
fn custom_font_is_embedded_from_font_face_without_the_fonts_option() {
    let opts = json!({"base_path": fixtures().to_str().unwrap()});
    let o = render_html(&fixture_html("font-face.html"), &opts);
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert!(
        !o.has_code("no_fonts"),
        "the @font-face font counts as a registered font"
    );
    assert!(!o.has_code("font_family_mismatch"), "{}", o.stderr);
    let names = base_font_names(&o.stdout);
    assert!(
        names.iter().any(|n| n.ends_with("+Pacifico-Regular")),
        "subset font name expected, got {names:?}"
    );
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
    // Blitz 0.2 ignored the @font-face alias, so "Brand" fell back to DejaVu Sans. Blitz 0.3 draws with
    // the font file named by the rule for that alias (Chrome does the same); the mismatch
    // is still reported (htmlpdf registers the file under its own family name).
    let names = base_font_names(&o.stdout);
    assert!(
        names.iter().any(|n| n.contains("Pacifico")),
        "the @font-face alias draws with the Pacifico file: {names:?}"
    );
}

#[test]
fn custom_font_from_the_fonts_option_directory() {
    let mut opts = json!({"base_path": fixtures().to_str().unwrap(), "default_font": "Pacifico"});
    opts["fonts"] = json!([fixture("assets").to_str().unwrap()]);
    let pdf = rendered(
        "<html><body><p>Diretório de fontes</p></body></html>",
        &opts,
    );
    assert!(base_font_names(&pdf)
        .iter()
        .any(|n| n.ends_with("Pacifico-Regular")));
}

#[test]
fn images_png_jpeg_and_css_background_are_present() {
    let pdf = rendered(&fixture_html("images.html"), &base_options());
    assert_eq!(
        image_count(&pdf),
        2,
        "logo.png (used twice, one XObject) and photo.jpg"
    );
    let sizes = drawn_image_sizes(&pdf);
    assert_eq!(
        sizes.len(),
        3,
        "img logo, img photo, css background: {sizes:?}"
    );
    let jpeg = sizes
        .iter()
        .find(|(w, _)| (*w - 225.0).abs() < 1.0)
        .expect("photo.jpg is drawn at its CSS width of 300px = 225pt");
    assert!(
        jpeg.1.abs() > 100.0,
        "and it has a height (640x400 at 225pt wide is ~141pt): {sizes:?}"
    );
}

#[test]
fn linked_stylesheet_is_inlined_with_its_own_relative_urls() {
    let opts = json!({"base_path": fixtures().to_str().unwrap()});
    let o = render_html(&fixture_html("link.html"), &opts);
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert_eq!(
        image_count(&o.stdout),
        1,
        "the background from css/app.css (../assets/logo.png) is found"
    );
    assert!(
        base_font_names(&o.stdout)
            .iter()
            .any(|n| n.ends_with("Pacifico-Regular")),
        "and so is its @font-face font"
    );
    assert!(page_texts(&o.stdout)[0].contains("Folha de estilo externa"));
}

#[test]
fn data_uri_images_and_fonts_keep_working() {
    use base64::Engine as _;
    let b64 = |p: &str| {
        base64::engine::general_purpose::STANDARD.encode(std::fs::read(fixture(p)).unwrap())
    };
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
    assert!(base_font_names(&o.stdout)
        .iter()
        .any(|n| n.ends_with("Pacifico-Regular")));
    assert_eq!(image_count(&o.stdout), 2);
    assert_eq!(drawn_image_sizes(&o.stdout).len(), 3);
    assert!(
        drawn_image_sizes(&o.stdout)
            .iter()
            .all(|(_, h)| h.abs() > 1.0),
        "the data: JPEG with only a CSS width has a height too"
    );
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
        s.push_str(&format!(
            "<tr><td>OS-{i:04}</td><td>Troca de óleo e filtro, revisão geral do veículo</td></tr>"
        ));
    }
    s.push_str(
        "<tr><td>ÚLTIMA-LINHA</td><td>Fim da tabela</td></tr></tbody></table></body></html>",
    );
    s
}

#[test]
fn long_table_spans_pages_keeps_the_header_and_its_last_row() {
    let pdf = rendered(&table_html(200), &base_options());
    let pages = page_count(&pdf);
    assert!(pages >= 3, "200 rows must not fit on {pages} page(s)");
    let texts = page_texts(&pdf);
    assert!(texts[0].contains("OS-0001"));
    assert!(
        texts.last().unwrap().contains("ÚLTIMA-LINHA"),
        "last row is on the last page"
    );
    assert!(
        texts.iter().all(|t| t.contains("Descrição")),
        "thead repeats on every page"
    );
    let all = texts.join("\n");
    for i in [1, 57, 123, 200] {
        assert!(all.contains(&format!("OS-{i:04}")), "row {i} is present");
    }
}

/// Taffy's grid has at most 10,000 tracks and put every row past them into the last one: the last
/// page held all the remaining rows, drawn below the page. A table is now laid out in chunks of rows.
/// Rows of 16px (12 + 2 + 2) on A4 with 15mm margins: 63 to a page, 10,500 rows on 167 pages
/// (Chrome gives the same 167).
#[test]
fn a_table_of_more_rows_than_a_grid_has_tracks_paginates_every_row() {
    let rows = 10_500;
    let mut html = String::from(
        "<!DOCTYPE html><html><head><meta charset=\"utf-8\"><style>@page { size: A4; margin: 15mm } \
         body { margin: 0; font-size: 12px } table { border-collapse: collapse; width: 100% } \
         td { padding: 2px; line-height: 12px }</style></head><body><table>",
    );
    for i in 1..=rows {
        html.push_str(&format!("<tr><td>R{i:05}</td><td>x</td></tr>"));
    }
    html.push_str("</table></body></html>");
    let pdf = rendered(&html, &base_options());
    let texts = page_texts(&pdf);
    let per_page: Vec<usize> = texts.iter().map(|t| t.matches('R').count()).collect();
    assert_eq!(
        per_page.iter().sum::<usize>(),
        rows,
        "every row is drawn: {per_page:?}"
    );
    assert!(
        per_page.iter().all(|&n| n <= 63),
        "no page holds the rest of the table: {:?}",
        per_page.iter().max()
    );
    assert!(
        texts.last().unwrap().contains(&format!("R{rows:05}")),
        "the last row is on the last page"
    );
    assert_eq!(texts.len(), 167, "pages");
}

#[test]
fn margin_boxes_count_pages_with_counter_page_and_counter_pages() {
    let pdf = rendered(&fixture_html("margin-boxes.html"), &base_options());
    let n = page_count(&pdf);
    assert_eq!(n, 4);
    let texts = page_texts(&pdf);
    assert!(
        texts[1].contains(&format!("Página 2 de {n}")),
        "{:?}",
        texts[1]
    );
    assert!(
        texts[0].contains(&format!("Página 1 de {n}")),
        "{:?}",
        texts[0]
    );
    assert!(texts[n - 1].contains(&format!("Página {n} de {n}")));
    assert!(
        texts.iter().all(|t| t.contains("Relatório operacional")),
        "the top margin box is on every page"
    );
}

/// Regression guard for the JPEG workaround. If fulgur ever fixes the zero-height bug this test
/// fails: remove the workaround in `assets::fix_jpeg` and this test, and update README.md.
#[test]
fn fulgur_still_collapses_a_jpeg_that_only_has_a_css_width() {
    let mut bundle = fulgur::AssetBundle::new();
    bundle.add_image(
        "photo.jpg",
        std::fs::read(fixture("assets/photo.jpg")).unwrap(),
    );
    let engine = fulgur::Engine::builder()
        .system_fonts(false)
        .assets(bundle)
        .build();
    let pdf = engine
        .render(r#"<html><body><img src="photo.jpg" style="width:300px"></body></html>"#)
        .unwrap();
    assert_eq!(
        drawn_image_sizes(&pdf).len(),
        0,
        "upstream bug: the JPEG is not drawn"
    );

    // The same document through htmlpdf draws it.
    let o = render_html(
        r#"<html><body><img src="assets/photo.jpg" style="width:300px"></body></html>"#,
        &json!({"base_path": fixtures().to_str().unwrap()}),
    );
    let sizes = drawn_image_sizes(&o.stdout);
    assert_eq!(sizes.len(), 1);
    assert!(
        (sizes[0].0 - 225.0).abs() < 1.0 && sizes[0].1.abs() > 100.0,
        "{sizes:?}"
    );
}

#[test]
fn jpeg_with_author_dimensions_is_left_exactly_as_authored() {
    let html = r#"<html><body><img src="assets/photo.jpg" width="200" height="50"></body></html>"#;
    let pdf = rendered(html, &json!({"base_path": fixtures().to_str().unwrap()}));
    let sizes = drawn_image_sizes(&pdf);
    assert_eq!(sizes.len(), 1);
    assert!(
        (sizes[0].0 - 150.0).abs() < 0.5 && (sizes[0].1.abs() - 37.5).abs() < 0.5,
        "200x50 px = 150x37.5 pt: {sizes:?}"
    );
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
    base_font_names(pdf)
        .into_iter()
        .filter_map(|n| n.split_once('+').map(|(_, f)| f.to_string()))
        .collect()
}

#[test]
fn plain_html_without_any_font_configuration_renders_text_in_dejavu_sans() {
    let o = render_html("<html><body><h3><b>Relatório de Manutenção – São Paulo</b></h3><p>Texto <b>forte</b> e <i>inclinado</i>.</p></body></html>", &json!({}));
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert!(!o.has_code("no_fonts"), "{}", o.stderr);
    let text = page_texts(&o.stdout).join("\n");
    assert!(
        text.contains("Relatório de Manutenção – São Paulo"),
        "{text:?}"
    );
    assert!(
        text.contains("forte") && text.contains("inclinado"),
        "{text:?}"
    );
    let names = dejavu_names(&o.stdout);
    assert!(names.contains(&"DejaVuSans".to_string()), "{names:?}");
    assert!(
        names.contains(&"DejaVuSans-Bold".to_string()),
        "bold face for <b>/<h1>: {names:?}"
    );
    assert!(
        names.contains(&"DejaVuSans-Oblique".to_string()),
        "oblique face for <i>: {names:?}"
    );
    assert!(
        names.iter().all(|n| n.starts_with("DejaVuSans")),
        "nothing but DejaVu Sans: {names:?}"
    );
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
    for t in [
        "AAA", "BBB", "CCC", "DDD", "EEE", "FFF", "GGG", "HHH", "III", "JJJ",
    ] {
        assert!(text.contains(t), "{t} not drawn: {text:?}");
    }
    let names = dejavu_names(&o.stdout);
    for expected in [
        "DejaVuSans",
        "DejaVuSerif",
        "DejaVuSerif-Italic",
        "DejaVuSansMono",
    ] {
        assert!(
            names.contains(&expected.to_string()),
            "{expected} missing: {names:?}"
        );
    }
}

#[test]
fn each_generic_family_alone_uses_its_own_dejavu_face() {
    for (css, face) in [
        ("sans-serif", "DejaVuSans"),
        ("serif", "DejaVuSerif"),
        ("monospace", "DejaVuSansMono"),
        ("system-ui", "DejaVuSans"),
        ("ui-monospace", "DejaVuSansMono"),
    ] {
        let o = render_html(
            &format!("<html><body><p style=\"font-family: {css}\">texto</p></body></html>"),
            &json!({}),
        );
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
    assert!(
        names.contains(&"DejaVuSerif".to_string()) && names.contains(&"DejaVuSansMono".to_string()),
        "{names:?}"
    );
}

#[test]
fn author_fonts_and_the_fonts_option_win_over_the_embedded_set() {
    let mut opts = base_options();
    opts["default_fonts"] = json!(true);
    // Pacifico is named by the author (via the default_font option here and via font-family below).
    let o = render_html(
        r#"<html><body><p>Script</p><p style="font-family: Pacifico, sans-serif">Também script</p><p style="font-family: serif">Serifada</p></body></html>"#,
        &opts,
    );
    assert_eq!(o.code, 0, "{}", o.stderr);
    let names = base_font_names(&o.stdout);
    assert!(
        names.iter().any(|n| n.ends_with("Pacifico-Regular")),
        "{names:?}"
    );
    assert!(
        names.iter().any(|n| n.ends_with("DejaVuSerif")),
        "serif still maps to the embedded serif: {names:?}"
    );
    assert!(
        !names.iter().any(|n| n.ends_with("DejaVuSans")),
        "DejaVu Sans is not drawn: Pacifico is the default: {names:?}"
    );
}

#[test]
fn default_fonts_false_disables_the_embedded_set() {
    let o = render_html(
        "<html><body><p style=\"font-family: sans-serif\">Texto</p></body></html>",
        &json!({"default_fonts": false}),
    );
    assert_eq!(o.code, 0);
    assert!(base_font_names(&o.stdout).is_empty());
    assert!(o.has_code("no_fonts"));
}

#[test]
fn embedded_fonts_are_registered_by_need_and_keep_the_pdf_small() {
    let plain = render_html("<html><body><p>Texto</p></body></html>", &json!({}));
    assert!(
        plain.stdout.len() < 100_000,
        "only the used glyphs of DejaVu Sans are embedded: {} bytes",
        plain.stdout.len()
    );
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
        for op in content
            .operations
            .iter()
            .filter(|op| op.operator == "RG" && op.operands.len() == 3)
        {
            strokes.push([0, 1, 2].map(|i| op.operands[i].as_float().unwrap()));
        }
    }
    let has = |rgb: [f32; 3]| {
        strokes
            .iter()
            .any(|s| s.iter().zip(rgb).all(|(a, b)| (a - b).abs() < 0.01))
    };
    assert!(
        has([1.0, 0.533, 0.0]),
        "orange border stroke missing: {strokes:?}"
    );
    assert!(
        has([0.0, 0.502, 0.0]),
        "green top border stroke missing: {strokes:?}"
    );
    assert!(
        !has([0.0, 0.0, 0.502]),
        "navy (the text colour) was used for a border: {strokes:?}"
    );
}

/// Stroked sub-paths of page 1 that carry a dash pattern: `(dash array, chord, straight)` in CSS px,
/// where `chord` is the distance between the first and last point and `straight` tells whether the
/// path is one line segment. Same `cm`-flip assumption (0.75 pt per px) as `stroked_lines`.
fn dashed_strokes(pdf: &[u8]) -> Vec<(Vec<f32>, f32, bool)> {
    let doc = parse(pdf);
    let pid = *doc.get_pages().get(&1).expect("page 1 exists");
    let content = lopdf::content::Content::decode(&doc.get_page_content(pid)).unwrap();
    let (mut dash, mut path, mut curved) = (Vec::<f32>::new(), Vec::<(f32, f32)>::new(), false);
    let mut out = Vec::new();
    for op in &content.operations {
        let pt = |i: usize| num(&op.operands[i]) / 0.75;
        match op.operator.as_str() {
            "d" => {
                dash = op.operands[0]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|v| num(v) / 0.75)
                    .collect()
            }
            "m" => (path, curved) = (vec![(pt(0), pt(1))], false),
            "l" => path.push((pt(0), pt(1))),
            "c" => {
                curved = true;
                path.push((pt(4), pt(5)));
            }
            "S" if path.len() >= 2 && !dash.is_empty() => {
                let (a, b) = (path[0], *path.last().unwrap());
                let chord = ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt();
                out.push((dash.clone(), chord, !curved && path.len() == 2));
            }
            _ => {}
        }
    }
    out
}

/// Guards patches/fulgur-blitz `0010-fitted-dashes`: a dashed or dotted border is drawn per side with
/// the pattern fitted to the side and a half arc at each rounded corner, as dompdf does. Before, the
/// whole rounded path got one fixed `[3w, 3w]` pattern from the top left, so a 10px ring was two dashes.
#[test]
fn a_small_dashed_ring_is_drawn_as_a_whole_ring() {
    let html = r#"<html><head><style>
        body { margin: 0; }
        .ring { width: 6px; height: 6px; margin: 20px; border: 2px dashed #92400e; border-radius: 5px; background: #fffbeb; }
        </style></head><body><div class="ring"></div></body></html>"#;
    let strokes = dashed_strokes(&rendered(html, &json!({"default_fonts": false})));
    // 10px box, 2px border, radius 5: the centre line is a circle of radius 4 (perimeter 25.1px).
    // Every side is two 45-degree arcs shorter than one dash (6px), so each comes out solid.
    assert!(
        strokes.len() >= 8,
        "expected 8 arc strokes, got {strokes:?}"
    );
    let perimeter = 2.0 * std::f32::consts::PI * 4.0;
    let painted: f32 = strokes.iter().map(|(_, chord, _)| chord).sum();
    assert!(
        painted >= perimeter * 0.9,
        "the ring must be (almost) complete: {painted}px of {perimeter}px painted, {strokes:?}"
    );
    for (dash, chord, _) in &strokes {
        assert_eq!(dash.len(), 1, "dashed: one length for dash and gap");
        assert!(
            *chord < dash[0],
            "an arc shorter than the dash is solid: {chord} vs {dash:?}"
        );
    }
}

#[test]
fn a_small_dotted_ring_keeps_a_dot_on_every_arc() {
    let html = r#"<html><head><style>
        body { margin: 0; }
        .ring { width: 6px; height: 6px; margin: 20px; border: 2px dotted #92400e; border-radius: 5px; }
        </style></head><body><div class="ring"></div></body></html>"#;
    let strokes = dashed_strokes(&rendered(html, &json!({"default_fonts": false})));
    assert!(
        strokes.len() >= 8,
        "expected 8 arc strokes, got {strokes:?}"
    );
    for (dash, _, _) in &strokes {
        assert_eq!(dash.len(), 2, "dotted: [0, gap]");
        assert!(dash[0].abs() < 1e-3 && dash[1] >= 4.0 - 1e-3, "{dash:?}");
    }
}

#[test]
fn a_dashed_square_fits_an_odd_dash_count_to_each_side() {
    let html = r#"<html><head><style>
        body { margin: 0; }
        .sq { width: 28px; height: 28px; margin: 20px; border: 2px dashed #92400e; }
        </style></head><body><div class="sq"></div></body></html>"#;
    let strokes = dashed_strokes(&rendered(html, &json!({"default_fonts": false})));
    // One stroke per side, each as long as the whole side (32px) so the corners are filled.
    assert_eq!(strokes.len(), 4, "{strokes:?}");
    for (dash, chord, straight) in &strokes {
        assert!(*straight);
        assert!((chord - 32.0).abs() < 0.05, "side length {chord}");
        assert_eq!(dash.len(), 1, "{dash:?}");
        let count = chord / dash[0];
        assert!(
            (count - count.round()).abs() < 0.01 && count.round() as i32 % 2 == 1,
            "the side must hold an odd number of dash/gap units, got {count}: starts and ends with a dash"
        );
    }
}

/// Filled rectangles of one page (1-based): `(x, y, w, h)` in CSS px from the page's top left and the
/// fill colour, in painting order. Same `cm`-flip assumption as `stroked_lines`.
fn filled_rects(pdf: &[u8], page: usize) -> Vec<([f32; 4], [f32; 3])> {
    let doc = parse(pdf);
    let pid = *doc.get_pages().get(&(page as u32)).expect("page exists");
    let content = lopdf::content::Content::decode(&doc.get_page_content(pid)).unwrap();
    let (mut fill, mut path, mut out) = ([0.0f32; 3], Vec::<(f32, f32)>::new(), Vec::new());
    for op in &content.operations {
        let pt = |i: usize| num(&op.operands[i]) / 0.75;
        match op.operator.as_str() {
            "rg" => fill = [0, 1, 2].map(|i| num(&op.operands[i])),
            "m" => path = vec![(pt(0), pt(1))],
            "l" => path.push((pt(0), pt(1))),
            "re" => path = vec![(pt(0), pt(1)), (pt(0) + pt(2), pt(1) + pt(3))],
            "f" | "F" | "f*" => {
                let (x0, x1) = path
                    .iter()
                    .fold((f32::MAX, f32::MIN), |a, p| (a.0.min(p.0), a.1.max(p.0)));
                let (y0, y1) = path
                    .iter()
                    .fold((f32::MAX, f32::MIN), |a, p| (a.0.min(p.1), a.1.max(p.1)));
                if !path.is_empty() {
                    out.push(([x0, y0, x1 - x0, y1 - y0], fill));
                }
                path.clear();
            }
            "S" | "s" | "n" | "B" | "b" => path.clear(),
            _ => {}
        }
    }
    out
}

/// The stroked path segments of one page (1-based), in CSS px from the page's top left, sorted and
/// merged: the distinct x positions of vertical segments and the distinct y positions of horizontal
/// ones, plus every stroke colour. fulgur flips the page once with a `cm` in front of each shape, so
/// the coordinates in the content stream already run downwards.
fn stroked_lines(pdf: &[u8], page: usize) -> (Vec<f32>, Vec<f32>, Vec<[f32; 3]>) {
    let doc = parse(pdf);
    let pid = *doc.get_pages().get(&(page as u32)).expect("page exists");
    let content = lopdf::content::Content::decode(&doc.get_page_content(pid)).unwrap();
    let (mut xs, mut ys, mut colours) = (Vec::new(), Vec::new(), Vec::new());
    let mut path: Vec<(f32, f32)> = Vec::new();
    let mut closed = false;
    for op in &content.operations {
        let pt = |i: usize| num(&op.operands[i]) / 0.75;
        match op.operator.as_str() {
            "m" => (path, closed) = (vec![(pt(0), pt(1))], false),
            "l" => path.push((pt(0), pt(1))),
            "re" => {
                let (x, y, w, h) = (pt(0), pt(1), pt(2), pt(3));
                (path, closed) = (vec![(x, y), (x + w, y), (x + w, y + h), (x, y + h)], true);
            }
            "h" => closed = true,
            "RG" => colours.push([0, 1, 2].map(|i| num(&op.operands[i]))),
            "S" | "s" => {
                if closed || op.operator == "s" {
                    path.push(path[0]);
                }
                for w in path.windows(2) {
                    let ((x1, y1), (x2, y2)) = (w[0], w[1]);
                    if (x1 - x2).abs() < 0.01 && (y1 - y2).abs() > 0.01 {
                        xs.push(x1);
                    } else if (y1 - y2).abs() < 0.01 && (x1 - x2).abs() > 0.01 {
                        ys.push(y1);
                    }
                }
                path.clear();
            }
            "f" | "F" | "f*" | "n" | "B" | "b" => path.clear(),
            _ => {}
        }
    }
    let merge = |mut v: Vec<f32>| {
        v.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let mut out: Vec<f32> = Vec::new();
        for x in v {
            if out.last().is_none_or(|l| x - l > 0.2) {
                out.push(x);
            }
        }
        out
    };
    (merge(xs), merge(ys), colours)
}

/// The horizontal stroked lines of one page (1-based) that a fill painted after them covers, as
/// `(y, x0, x1)` in CSS px: a border a later background hides. Same `cm`-flip assumption as
/// `stroked_lines`; a line counts as hidden when a later fill spans its y strictly inside and covers
/// more than half of its length.
fn hidden_horizontal_lines(pdf: &[u8], page: usize) -> Vec<(f32, f32, f32)> {
    let doc = parse(pdf);
    let pid = *doc.get_pages().get(&(page as u32)).expect("page exists");
    let content = lopdf::content::Content::decode(&doc.get_page_content(pid)).unwrap();
    let mut path: Vec<(f32, f32)> = Vec::new();
    // (y, x0, x1, painting order) of strokes; (x0, y0, x1, y1, painting order) of fills.
    let (mut lines, mut fills) = (Vec::new(), Vec::new());
    for (order, op) in content.operations.iter().enumerate() {
        let pt = |i: usize| num(&op.operands[i]) / 0.75;
        match op.operator.as_str() {
            "m" => path = vec![(pt(0), pt(1))],
            "l" => path.push((pt(0), pt(1))),
            "re" => path = vec![(pt(0), pt(1)), (pt(0) + pt(2), pt(1) + pt(3))],
            "S" | "s" => {
                if path.len() == 2 && (path[0].1 - path[1].1).abs() < 0.01 {
                    lines.push((
                        path[0].1,
                        path[0].0.min(path[1].0),
                        path[0].0.max(path[1].0),
                        order,
                    ));
                }
                path.clear();
            }
            "f" | "F" | "f*" => {
                if !path.is_empty() {
                    let (x0, x1) = path
                        .iter()
                        .fold((f32::MAX, f32::MIN), |a, p| (a.0.min(p.0), a.1.max(p.0)));
                    let (y0, y1) = path
                        .iter()
                        .fold((f32::MAX, f32::MIN), |a, p| (a.0.min(p.1), a.1.max(p.1)));
                    fills.push((x0, y0, x1, y1, order));
                }
                path.clear();
            }
            "n" | "B" | "b" => path.clear(),
            _ => {}
        }
    }
    let mut hidden = Vec::new();
    for (y, x0, x1, at) in lines {
        let covered = fills.iter().any(|&(fx0, fy0, fx1, fy1, later)| {
            later > at
                && fy0 < y - 0.05
                && y + 0.05 < fy1
                && (fx1.min(x1) - fx0.max(x0)) > 0.5 * (x1 - x0)
        });
        if covered {
            hidden.push((y, x0, x1));
        }
    }
    hidden
}

fn near(a: &[f32], b: &[f32]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| (x - y).abs() < 0.3)
}

/// `border-collapse: collapse` draws one border per shared edge and lays the table out like Chrome:
/// 3 x 2 empty cells with a 1px border and `height: 20px` in a 184px table. Chrome (measured with
/// getBoundingClientRect) puts the table at 20,20 with size 184 x 43 and cells 61 x 21, so the
/// border lines are centred on x = 20.5, 81.5, 142.5, 203.5 and y = 20.5, 41.5, 62.5. Unpatched
/// fulgur drew every cell's own box: 6 vertical and 4 horizontal lines, pairs 1px apart.
#[test]
fn collapsed_borders_are_one_line_per_shared_edge() {
    let html = r#"<!DOCTYPE html><html><head><style>
        @page { margin: 0 } body { margin: 0 }
        table { border-collapse: collapse; margin: 20px; width: 184px }
        td { border: 1px solid #000; padding: 0; height: 20px }
        </style></head><body><table><tr><td></td><td></td><td></td></tr><tr><td></td><td></td><td></td></tr></table></body></html>"#;
    let (xs, ys, _) = stroked_lines(&rendered(html, &json!({"default_fonts": false})), 1);
    assert!(
        near(&xs, &[20.5, 81.5, 142.5, 203.5]),
        "vertical lines at {xs:?}"
    );
    assert!(near(&ys, &[20.5, 41.5, 62.5]), "horizontal lines at {ys:?}");
}

/// A border between two cells is settled as in CSS 2.1: the wider one wins, at equal width the
/// left / top cell's colour does, `hidden` removes the line, and the table's own border takes part
/// on the outer edges.
#[test]
fn collapsed_borders_resolve_conflicts() {
    let colours = |style: &str, cells: &str| {
        let html = format!(
            r#"<!DOCTYPE html><html><head><style>
            @page {{ margin: 0 }} body {{ margin: 0 }}
            table {{ border-collapse: collapse; margin: 20px; {style} }}
            td {{ border: 1px solid #0000ff; padding: 0; width: 40px; height: 20px }}
            </style></head><body><table><tr>{cells}</tr></table></body></html>"#
        );
        let (_, _, c) = stroked_lines(&rendered(&html, &json!({"default_fonts": false})), 1);
        let has = |rgb: [f32; 3]| {
            c.iter()
                .any(|s| s.iter().zip(rgb).all(|(a, b)| (a - b).abs() < 0.01))
        };
        (
            has([1.0, 0.0, 0.0]),
            has([0.0, 0.0, 1.0]),
            has([0.0, 0.502, 0.0]),
        )
    };
    // Wider wins: the 4px red right border beats the neighbour's 1px blue left border, and the
    // neighbour's other sides stay blue.
    let (red, blue, _) = colours(
        "",
        r#"<td style="border-right: 4px solid #f00"></td><td></td>"#,
    );
    assert!(red && blue);
    // Equal width: the left cell (green) wins the shared line, so the right cell's blue left
    // border is gone, and it has no other border.
    let (_, blue, green) = colours(
        "",
        r#"<td style="border: 1px solid #008000"></td><td style="border: 0; border-left: 1px solid #00f"></td>"#,
    );
    assert!(
        green && !blue,
        "the shared line is the left cell's green: green {green}, blue {blue}"
    );
    // `hidden` removes the shared line.
    let (red, blue, _) = colours(
        "",
        r#"<td style="border: 1px solid #f00"></td><td style="border: 0; border-left: 1px hidden #00f"></td>"#,
    );
    assert!(red && !blue, "the left cell keeps its other sides");
    // The table's border wins on the outer edge when it is wider.
    let (red, blue, _) = colours("border: 3px solid #f00", "<td></td><td></td>");
    assert!(
        red && blue,
        "red outside, blue on the line between the cells"
    );
}

/// A collapsed table that continues on a second page: the header repeats, and neither page has doubled
/// lines (every horizontal and vertical line is at least a row / column apart from the next).
#[test]
fn collapsed_borders_hold_across_a_page_break() {
    let pdf = rendered(
        &fixture_html("table-collapse-pages.html"),
        &json!({"base_path": fixtures().to_str().unwrap()}),
    );
    assert_eq!(page_count(&pdf), 2);
    for page in [1, 2] {
        let (xs, ys, _) = stroked_lines(&pdf, page);
        assert!(ys.len() > 10, "page {page} draws row lines: {ys:?}");
        // The 3px outer border is two strokes (the table's and the cell's half), so skip the two
        // outermost lines on each side.
        let inner = |v: &[f32]| {
            v[2..v.len() - 2]
                .windows(2)
                .map(|w| w[1] - w[0])
                .fold(f32::MAX, f32::min)
        };
        assert!(
            inner(&ys) > 15.0,
            "page {page}: horizontal lines {}px apart (doubled borders): {ys:?}",
            inner(&ys)
        );
        assert!(
            inner(&xs) > 15.0,
            "page {page}: vertical lines {}px apart (doubled borders): {xs:?}",
            inner(&xs)
        );
    }
    let texts = page_texts(&pdf);
    assert!(
        texts[0].contains("Item") && texts[1].contains("Item"),
        "the header repeats: {texts:?}"
    );
}

/// A table that continues on the next page keeps its closing border on the page it ends, and its
/// opening border on the continuation, when the row (or the repeated header) next to that edge has a
/// background: the table frame was painted first and the cell backgrounds, which reach the edge of the
/// fragment, covered it (the page showed a shaded row and no line under it). Tried with page heights
/// that end the first page on an even (shaded) and on an odd row; `collapse` and `separate` alike.
#[test]
fn a_split_table_keeps_its_border_over_the_background_of_the_edge_rows() {
    let rows: String = (1..=40)
        .map(|i| format!("<tr><td>row {i}</td><td>x</td></tr>"))
        .collect();
    let (mut even_end, mut odd_end) = (false, false);
    for collapse in ["collapse", "separate"] {
        for height in [200, 213, 226, 239] {
            let html = format!(
                r#"<!DOCTYPE html><html><head><style>@page {{ size: 400px {height}px; margin: 20px }}
                body {{ margin: 0; font-family: 'DejaVu Sans'; font-size: 10px }}
                table {{ width: 100%; border-collapse: {collapse}; border-spacing: 0; border: 1px solid #000 }}
                th, td {{ border: 1px solid #000; padding: 4px }}
                th {{ background: #dde }} tr:nth-child(even) td {{ background: #f4f7fa }}</style></head>
                <body><table><thead><tr><th>Item</th><th>Qty</th></tr></thead><tbody>{rows}</tbody></table></body></html>"#
            );
            let pdf = rendered(&html, &json!({}));
            let texts = page_texts(&pdf);
            assert!(
                texts.len() >= 3,
                "{collapse} {height}: {} pages",
                texts.len()
            );
            for (i, text) in texts.iter().enumerate().take(texts.len() - 1) {
                let last: u32 = text
                    .split("row ")
                    .last()
                    .and_then(|t| t.split_whitespace().next())
                    .and_then(|n| n.parse().ok())
                    .unwrap_or_else(|| panic!("{collapse} {height} page {}: {text:?}", i + 1));
                if last.is_multiple_of(2) {
                    even_end = true;
                } else {
                    odd_end = true;
                }
                let hidden = hidden_horizontal_lines(&pdf, i + 1);
                assert!(
                    hidden.is_empty(),
                    "{collapse} {height} page {} (ends on row {last}): borders under a background: {hidden:?}",
                    i + 1
                );
            }
            let hidden = hidden_horizontal_lines(&pdf, texts.len());
            assert!(
                hidden.is_empty(),
                "{collapse} {height} last page: {hidden:?}"
            );
        }
    }
    assert!(even_end && odd_end, "both kinds of page end were tried");
}

/// `border-spacing` in the separate-borders model: the gap between cells, and the same gap between the
/// outer cells and the table's edge. Chrome (getBoundingClientRect) puts the 3 x 2 cells of this table at
/// x = 30 / 82 / 134 (each 42 wide) and y = 26 / 52 (each 20 high), so the 1px borders are centred on
/// x = 30.5, 71.5, 82.5, 123.5, 134.5, 175.5 and y = 26.5, 45.5, 52.5, 71.5. Unpatched Blitz ignored
/// `border-spacing` and packed the cells edge to edge (x = 20.5, 61.5, 62.5, ...).
#[test]
fn border_spacing_separates_cells_and_insets_the_outer_edges() {
    let html = r#"<!DOCTYPE html><html><head><style>
        @page { margin: 0 } body { margin: 0 }
        table { border-spacing: 10px 6px; margin: 20px }
        td { border: 1px solid #000; padding: 0; box-sizing: border-box; width: 42px; height: 20px }
        </style></head><body><table><tr><td></td><td></td><td></td></tr><tr><td></td><td></td><td></td></tr></table></body></html>"#;
    let (xs, ys, _) = stroked_lines(&rendered(html, &json!({"default_fonts": false})), 1);
    assert!(
        near(&xs, &[30.5, 71.5, 82.5, 123.5, 134.5, 175.5]),
        "vertical lines at {xs:?}"
    );
    assert!(
        near(&ys, &[26.5, 45.5, 52.5, 71.5]),
        "horizontal lines at {ys:?}"
    );
}

/// The user-agent default (`table { border-spacing: 2px }`, as in Chrome) applies without any author
/// rule, and `border-collapse: collapse` ignores `border-spacing` completely (the collapsed lines are
/// the same as with no spacing at all).
#[test]
fn default_border_spacing_is_two_px_and_collapse_ignores_it() {
    let html = |style: &str| {
        format!(
            r#"<!DOCTYPE html><html><head><style>
            @page {{ margin: 0 }} body {{ margin: 0 }}
            table {{ margin: 20px; {style} }}
            td {{ border: 1px solid #000; padding: 0; box-sizing: border-box; width: 42px; height: 20px }}
            </style></head><body><table><tr><td></td><td></td></tr></table></body></html>"#
        )
    };
    let lines = |style: &str| {
        let (xs, ys, _) =
            stroked_lines(&rendered(&html(style), &json!({"default_fonts": false})), 1);
        (xs, ys)
    };
    // 2px all round: cells at x = 22..64 and 66..108, y = 22..42.
    let (xs, ys) = lines("");
    assert!(
        near(&xs, &[22.5, 63.5, 66.5, 107.5]),
        "default spacing, vertical lines at {xs:?}"
    );
    assert!(
        near(&ys, &[22.5, 41.5]),
        "default spacing, horizontal lines at {ys:?}"
    );
    // Collapsed: one shared line, spacing ignored.
    let (xs, ys) = lines("border-collapse: collapse; border-spacing: 30px 30px");
    let (xs0, ys0) = lines("border-collapse: collapse; border-spacing: 0");
    assert!(
        near(&xs, &xs0) && near(&ys, &ys0),
        "collapse + spacing {xs:?} {ys:?} vs {xs0:?} {ys0:?}"
    );
    assert!(
        near(&xs, &[20.5, 62.5, 104.5]),
        "collapsed vertical lines at {xs:?}"
    );
}

/// Vertical stroked segments of a page as `(x, y_top, y_bottom)` in CSS px, same geometry as
/// `stroked_lines`, without merging: a `rowspan` cell's side is one long segment.
fn vertical_segments(pdf: &[u8], page: usize) -> Vec<(f32, f32, f32)> {
    let doc = parse(pdf);
    let pid = *doc.get_pages().get(&(page as u32)).expect("page exists");
    let content = lopdf::content::Content::decode(&doc.get_page_content(pid)).unwrap();
    let mut out = Vec::new();
    let mut path: Vec<(f32, f32)> = Vec::new();
    let mut closed = false;
    for op in &content.operations {
        let pt = |i: usize| num(&op.operands[i]) / 0.75;
        match op.operator.as_str() {
            "m" => (path, closed) = (vec![(pt(0), pt(1))], false),
            "l" => path.push((pt(0), pt(1))),
            "re" => {
                let (x, y, w, h) = (pt(0), pt(1), pt(2), pt(3));
                (path, closed) = (vec![(x, y), (x + w, y), (x + w, y + h), (x, y + h)], true);
            }
            "h" => closed = true,
            "S" | "s" => {
                if closed || op.operator == "s" {
                    path.push(path[0]);
                }
                for w in path.windows(2) {
                    let ((x1, y1), (x2, y2)) = (w[0], w[1]);
                    if (x1 - x2).abs() < 0.01 && (y1 - y2).abs() > 0.01 {
                        out.push((x1, y1.min(y2), y1.max(y2)));
                    }
                }
                path.clear();
            }
            "f" | "F" | "f*" | "n" | "B" | "b" => path.clear(),
            _ => {}
        }
    }
    out
}

fn has_vertical(segs: &[(f32, f32, f32)], x: f32, y0: f32, y1: f32) -> bool {
    segs.iter()
        .any(|&(sx, a, b)| (sx - x).abs() < 0.3 && a <= y0 + 0.3 && b >= y1 - 0.3)
}

fn rowspan_html(table_style: &str, body: &str) -> String {
    format!(
        r#"<!DOCTYPE html><html><head><style>
        @page {{ margin: 0 }} body {{ margin: 0 }}
        table {{ {table_style}; margin: 20px }}
        td, th {{ border: 1px solid #000; padding: 0; box-sizing: border-box; width: 42px; height: 20px }}
        </style></head><body>{body}</body></html>"#
    )
}

const ROWSPAN_BODY: &str = "<table><tbody><tr><td rowspan=\"2\"></td><td></td><td></td></tr><tr><td></td><td></td></tr><tr><td></td><td></td><td></td></tr></tbody></table>";

/// `rowspan` in the separate model. Chrome: the first cell is 42 x 46 at (30, 26) (two rows plus the 6px
/// between them), the second row's two cells sit in columns 2 and 3 (x = 82 / 134), the third row has
/// three cells at y = 78. Unpatched Blitz gave every cell one row and put the second row's cells in
/// columns 1 and 2.
#[test]
fn rowspan_cell_spans_two_rows_and_pushes_the_next_row_right() {
    let pdf = rendered(
        &rowspan_html("border-spacing: 10px 6px", ROWSPAN_BODY),
        &json!({"default_fonts": false}),
    );
    let (xs, ys, _) = stroked_lines(&pdf, 1);
    assert!(
        near(&xs, &[30.5, 71.5, 82.5, 123.5, 134.5, 175.5]),
        "vertical lines at {xs:?}"
    );
    assert!(
        near(&ys, &[26.5, 45.5, 52.5, 71.5, 78.5, 97.5]),
        "horizontal lines at {ys:?}"
    );
    let v = vertical_segments(&pdf, 1);
    assert!(
        has_vertical(&v, 30.5, 26.5, 71.5),
        "the spanning cell's left side is one 46px line: {v:?}"
    );
    assert!(
        !has_vertical(&v, 30.5, 52.5, 97.5),
        "the third row's cell is separate: {v:?}"
    );
}

/// Same table collapsed. Chrome: cells at x = 20.5 / 62.5 / 104.5, rows every 20px (the first cell is 40px
/// tall), lines at x = 20.5 ... 146.5 and y = 20.5 ... 80.5.
#[test]
fn rowspan_in_a_collapsed_table_shares_its_lines() {
    let pdf = rendered(
        &rowspan_html("border-collapse: collapse", ROWSPAN_BODY),
        &json!({"default_fonts": false}),
    );
    let (xs, ys, _) = stroked_lines(&pdf, 1);
    assert!(
        near(&xs, &[20.5, 62.5, 104.5, 146.5]),
        "vertical lines at {xs:?}"
    );
    assert!(
        near(&ys, &[20.5, 40.5, 60.5, 80.5]),
        "horizontal lines at {ys:?}"
    );
    let v = vertical_segments(&pdf, 1);
    assert!(
        has_vertical(&v, 20.5, 20.0, 60.0),
        "the spanning cell's left side is one 40px line: {v:?}"
    );
    assert!(
        has_vertical(&v, 62.5, 20.0, 40.0) && has_vertical(&v, 62.5, 40.0, 60.0),
        "its right side is drawn once, by the two neighbours: {v:?}"
    );
}

/// `rowspan` larger than the row group is clamped to it, and `rowspan="0"` runs to the group's end. Chrome
/// (4px spacing): thead cells at (24, 24) and (70, 24), both 20 tall (the `rowspan="5"` stops at the
/// thead); the tbody's `rowspan="0"` cell is 42 x 44 at (24, 48) and its neighbours sit at (70, 48) and
/// (70, 72).
#[test]
fn rowspan_is_clamped_to_its_row_group_and_zero_runs_to_its_end() {
    let body = "<table><thead><tr><th rowspan=\"5\"></th><th></th></tr></thead><tbody><tr><td rowspan=\"0\"></td><td></td></tr><tr><td></td></tr></tbody></table>";
    let pdf = rendered(
        &rowspan_html("border-spacing: 4px", body),
        &json!({"default_fonts": false}),
    );
    let (xs, ys, _) = stroked_lines(&pdf, 1);
    assert!(
        near(&xs, &[24.5, 65.5, 70.5, 111.5]),
        "vertical lines at {xs:?}"
    );
    assert!(
        near(&ys, &[24.5, 43.5, 48.5, 67.5, 72.5, 91.5]),
        "horizontal lines at {ys:?}"
    );
    let v = vertical_segments(&pdf, 1);
    assert!(
        has_vertical(&v, 24.5, 48.5, 91.5),
        "rowspan=0 reaches the end of the tbody: {v:?}"
    );
    assert!(
        !has_vertical(&v, 24.5, 24.5, 48.5),
        "rowspan=5 stays inside the thead: {v:?}"
    );
}

/// A `rowspan` cell cut by a page break (page 130px, header repeated). Chrome splits the cell: its text is
/// on page 1 and the empty rest continues on page 2. Here the cell's text is printed once, on the first
/// page, every other cell lands on the right page and in the right column, and nothing is lost. Known
/// difference: the continuation of the spanning cell is not drawn on the later pages (no left border).
#[test]
fn rowspan_cell_cut_by_a_page_break_keeps_all_content_once() {
    let pdf = rendered(&fixture_html("table-rowspan-pages.html"), &json!({}));
    assert!(page_count(&pdf) >= 2);
    let texts = page_texts(&pdf);
    let all = texts.join(" ");
    assert_eq!(
        all.matches("SPANCELL").count(),
        1,
        "spanning cell text once: {texts:?}"
    );
    assert!(
        texts[0].contains("SPANCELL") && texts[0].contains("row1"),
        "{texts:?}"
    );
    for w in ["row1", "row2", "row3", "row4", "row5", "row6", "after"] {
        assert_eq!(all.matches(w).count(), 1, "{w} once: {texts:?}");
    }
    assert!(
        !texts[0].contains("after") && texts.last().unwrap().contains("after"),
        "{texts:?}"
    );
    // The header repeats on every page.
    assert!(texts.iter().all(|t| t.contains("H1")), "{texts:?}");
}

fn tfoot_html(table_style: &str, thead: &str, tfoot: &str, rows: usize) -> String {
    let body: String = (1..=rows)
        .map(|i| format!("<tr><td>r{i}</td><td>x</td></tr>"))
        .collect();
    format!(
        r#"<!DOCTYPE html><html><head><meta charset="utf-8"><style>
        @page {{ size: 300px 130px; margin: 10px }} body {{ margin: 0; font: 10px sans-serif }}
        table {{ width: 100%; {table_style} }}
        td, th {{ border: 1px solid #000; padding: 0 2px; height: 20px; box-sizing: border-box }}
        </style></head><body><table>{thead}<tbody>{body}</tbody>{tfoot}</table></body></html>"#
    )
}

const THEAD: &str = "<thead><tr><th>H1</th><th>H2</th></tr></thead>";
const TFOOT: &str = "<tfoot><tr><td>TOTAL</td><td>t</td></tr></tfoot>";

/// A table that continues onto more pages repeats its `tfoot` at the bottom of every page, directly
/// under the last row there (Chrome). Page 130px (110px of content), 20px rows, `thead` + `tfoot`:
/// Chrome gives 3 pages with rows 1-3 / 4-6 / 7-8, the footer under each page's last row
/// (5 rows on pages 1 and 2, 4 on page 3). Unpatched, the footer was printed once, after row 8.
#[test]
fn tfoot_repeats_at_the_bottom_of_every_page_of_a_table() {
    for style in [
        "border-collapse: collapse",
        "border-collapse: separate; border-spacing: 0",
    ] {
        let pdf = rendered(&tfoot_html(style, THEAD, TFOOT, 8), &json!({}));
        assert_eq!(page_count(&pdf), 3, "{style}");
        let texts = page_texts(&pdf);
        for (i, rows) in [
            ["r1", "r2", "r3"].as_slice(),
            ["r4", "r5", "r6"].as_slice(),
            ["r7", "r8"].as_slice(),
        ]
        .iter()
        .enumerate()
        {
            for r in *rows {
                assert!(
                    texts[i].contains(r),
                    "{style}: page {} has {r}: {texts:?}",
                    i + 1
                );
            }
            assert!(
                texts[i].contains("TOTAL") && texts[i].contains("H1"),
                "{style}: page {}: {texts:?}",
                i + 1
            );
            assert_eq!(
                texts[i].matches("TOTAL").count(),
                1,
                "{style}: footer once per page"
            );
        }
        // The footer's row is the last on each page and sits one row (20px) under the previous line.
        // (Separate borders draw two lines per edge, so only the collapsed table is measured.)
        for (page, lines) in [(1, 6), (2, 6), (3, 5)]
            .into_iter()
            .filter(|_| style == "border-collapse: collapse")
        {
            let (_, ys, _) = stroked_lines(&pdf, page);
            assert_eq!(
                ys.len(),
                lines,
                "{style}: page {page} horizontal lines {ys:?}"
            );
            assert!(
                ys.windows(2).all(|w| (w[1] - w[0] - 20.0).abs() < 1.1),
                "{style}: 20px rows on page {page}: {ys:?}"
            );
            assert!(
                *ys.last().unwrap() < 120.0,
                "{style}: footer inside the page: {ys:?}"
            );
        }
    }
}

/// With a `tfoot` and no `thead` the footer still repeats and the rows keep their place at the top of
/// each page (Chrome: rows 1-4 / 5-8, each page ending with the footer).
#[test]
fn tfoot_repeats_without_a_thead() {
    let pdf = rendered(
        &tfoot_html("border-collapse: collapse", "", TFOOT, 8),
        &json!({}),
    );
    assert_eq!(page_count(&pdf), 2);
    let texts = page_texts(&pdf);
    assert!(
        texts[0].contains("r4") && !texts[0].contains("r5") && texts[1].contains("r5"),
        "{texts:?}"
    );
    assert!(
        texts.iter().all(|t| t.matches("TOTAL").count() == 1),
        "{texts:?}"
    );
}

/// A table that fits on one page prints its `tfoot` once, after the last row.
#[test]
fn tfoot_is_printed_once_on_a_one_page_table() {
    let pdf = rendered(
        &tfoot_html("border-collapse: collapse", THEAD, TFOOT, 2),
        &json!({}),
    );
    assert_eq!(page_count(&pdf), 1);
    let t = &page_texts(&pdf)[0];
    assert!(
        t.matches("TOTAL").count() == 1 && t.matches("H1").count() == 1 && t.contains("r2"),
        "{t}"
    );
}

/// Chrome repeats a `tfoot` only while it takes at most a quarter of the page (measured: yes at 24%, no
/// at 26%). A two-row footer (40 of 110px), also with a `rowspan` cell, or one taller than the page,
/// is printed once, at the end, and the `thead` keeps repeating; nothing is lost and nothing loops.
#[test]
fn a_tall_tfoot_is_not_repeated_and_the_table_still_paginates() {
    let two_rows =
        "<tfoot><tr><td rowspan=\"2\">TOTAL</td><td>t1</td></tr><tr><td>t2</td></tr></tfoot>";
    let taller_than_page: String = format!(
        "<tfoot>{}</tfoot>",
        (1..=8)
            .map(|i| format!("<tr><td>F{i}</td><td>t</td></tr>"))
            .collect::<String>()
    );
    for (foot, marker) in [(two_rows, "TOTAL"), (taller_than_page.as_str(), "F8")] {
        let pdf = rendered(
            &tfoot_html("border-collapse: collapse", THEAD, foot, 8),
            &json!({}),
        );
        let texts = page_texts(&pdf);
        assert!(
            page_count(&pdf) >= 3 && page_count(&pdf) <= 4,
            "{marker}: {} pages",
            page_count(&pdf)
        );
        assert_eq!(
            texts.join(" ").matches(marker).count(),
            1,
            "{marker} once: {texts:?}"
        );
        assert!(
            texts.last().unwrap().contains(marker),
            "{marker} at the end: {texts:?}"
        );
        assert!(
            texts.iter().all(|t| t.contains("H1")),
            "the header repeats: {texts:?}"
        );
        assert!(
            texts[0].contains("r4") && texts[1].contains("r8"),
            "four rows per page: {texts:?}"
        );
    }
}

/// A `tfoot` written before the `tbody` is displayed after it (CSS 2.1 17.5.1) and, like any `tfoot`,
/// repeated at the bottom of every page: Chrome prints TOTAL once per page (checked with Chromium's
/// print-to-pdf: 3 pages, 3 TOTAL). Blitz 0.2 laid it out in place and htmlpdf then treated it as an
/// ordinary body group (one TOTAL); Blitz 0.3 reorders it, so this now matches Chrome. Every body
/// row still appears exactly once.
#[test]
fn a_tfoot_before_the_tbody_is_displayed_after_it_and_repeats_like_chrome() {
    let body: String = (1..=8)
        .map(|i| format!("<tr><td>r{i}</td><td>x</td></tr>"))
        .collect();
    let html = format!(
        r#"<!DOCTYPE html><html><head><meta charset="utf-8"><style>
        @page {{ size: 300px 130px; margin: 10px }} body {{ margin: 0; font: 10px sans-serif }}
        table {{ width: 100%; border-collapse: collapse }} td, th {{ border: 1px solid #000; padding: 0 2px; height: 20px; box-sizing: border-box }}
        </style></head><body><table>{THEAD}{TFOOT}<tbody>{body}</tbody></table></body></html>"#
    );
    let pdf = rendered(&html, &json!({}));
    let texts = page_texts(&pdf);
    assert_eq!(
        texts.join(" ").matches("TOTAL").count(),
        texts.len(),
        "TOTAL on every page: {texts:?}"
    );
    assert_eq!(texts.len(), 3, "{texts:?}");
    for i in 1..=8 {
        assert_eq!(
            texts.join(" ").matches(&format!("r{i}")).count(),
            1,
            "r{i} once: {texts:?}"
        );
    }
}

/// The invoice fixture (collapsed borders, `thead` + `tfoot`, 55 rows): the "Total" row ends both
/// pages, as in Chrome, with the same rows on each page (R001-R033 / R034-R055) and, on the last
/// page, the same distance (19.5pt) under the last row.
#[test]
fn invoice_tfoot_repeats_on_both_pages_with_the_collapsed_borders() {
    let pdf = rendered(
        &fixture_html("table-collapse-pages.html"),
        &json!({"base_path": fixtures().to_str().unwrap()}),
    );
    assert_eq!(page_count(&pdf), 2);
    let texts = page_texts(&pdf);
    assert!(
        texts[0].contains("R033") && !texts[0].contains("R034") && texts[1].contains("R034"),
        "{texts:?}"
    );
    for t in &texts {
        assert!(t.contains("750.00"), "footer on every page: {texts:?}");
    }
}

/// One text-showing operation on a page, in PDF user space with y measured from the page top.
#[derive(Debug)]
struct TextRun {
    x: f32,
    baseline_from_top: f32,
    width: f32,
}

fn num(o: &lopdf::Object) -> f32 {
    o.as_float()
        .unwrap_or_else(|_| panic!("number expected, got {o:?}"))
}

/// Glyph advances (1/1000 em) of a Type0/Identity-H font: `/DW` plus the `/W` array.
fn cid_widths(
    doc: &lopdf::Document,
    font: &lopdf::Dictionary,
) -> (f32, std::collections::HashMap<u32, f32>) {
    let desc = font.get(b"DescendantFonts").unwrap().as_array().unwrap()[0].clone();
    let desc = doc.dereference(&desc).unwrap().1.as_dict().unwrap().clone();
    let dw = desc.get(b"DW").map(num).unwrap_or(1000.0);
    let mut map = std::collections::HashMap::new();
    if let Ok(w) = desc.get(b"W") {
        let w = doc.dereference(w).unwrap().1.as_array().unwrap().clone();
        let mut i = 0;
        while i < w.len() {
            let first = num(&w[i]) as u32;
            match doc.dereference(&w[i + 1]).unwrap().1 {
                lopdf::Object::Array(list) => {
                    for (k, v) in list.iter().enumerate() {
                        map.insert(first + k as u32, num(v));
                    }
                    i += 2;
                }
                _ => {
                    let last = num(&w[i + 1]) as u32;
                    for c in first..=last {
                        map.insert(c, num(&w[i + 2]));
                    }
                    i += 3;
                }
            }
        }
    }
    (dw, map)
}

/// Every `TJ` on the first page, in drawing order: where its baseline starts, and how wide it is.
/// Handles the `cm` flip fulgur puts in front of each text object.
fn text_runs(pdf: &[u8]) -> Vec<TextRun> {
    let doc = parse(pdf);
    let (_, pid) = doc.get_pages().into_iter().next().unwrap();
    let page_h = {
        let mb = doc
            .get_object(pid)
            .unwrap()
            .as_dict()
            .unwrap()
            .get(b"MediaBox")
            .unwrap()
            .as_array()
            .unwrap()
            .clone();
        num(&mb[3]) - num(&mb[1])
    };
    let fonts = doc.get_page_fonts(pid).unwrap();
    let content = doc.get_and_decode_page_content(pid).unwrap();
    let (mut font, mut size, mut tm) = (Vec::new(), 0.0f32, [1.0f32, 0.0, 0.0, 1.0, 0.0, 0.0]);
    let mut cm = [1.0f32, 0.0, 0.0, 1.0, 0.0, 0.0];
    let mut tc = 0.0f32;
    let mut runs = Vec::new();
    for op in &content.operations {
        match op.operator.as_str() {
            "Tc" => tc = num(&op.operands[0]),
            "cm" => {
                for (i, o) in op.operands.iter().enumerate() {
                    cm[i] = num(o);
                }
            }
            "Tf" => {
                font = op.operands[0].as_name().unwrap().to_vec();
                size = num(&op.operands[1]);
            }
            "Tm" => {
                for (i, o) in op.operands.iter().enumerate() {
                    tm[i] = num(o);
                }
            }
            "TJ" => {
                let (dw, widths) =
                    cid_widths(&doc, fonts.get(&font).expect("font in page resources"));
                let mut w = 0.0f32;
                for item in op.operands[0].as_array().unwrap() {
                    match item {
                        lopdf::Object::String(bytes, _) => {
                            for ch in bytes.chunks(2) {
                                let cid = ch.iter().fold(0u32, |a, b| (a << 8) | *b as u32);
                                w += widths.get(&cid).copied().unwrap_or(dw) * size / 1000.0 + tc;
                            }
                        }
                        other => w -= num(other) * size / 1000.0,
                    }
                }
                // Text space -> user space: x' = tm.e * cm.a + cm.e ; y' = tm.f * cm.d + cm.f (a = 1, d = -1).
                let x = tm[4] * cm[0] + cm[4];
                let y_up = tm[5] * cm[3] + cm[5];
                runs.push(TextRun {
                    x,
                    baseline_from_top: page_h - y_up,
                    width: w,
                });
            }
            _ => {}
        }
    }
    runs
}

fn margin_box_html(size: &str, extra_rule: &str) -> String {
    format!(
        r#"<!DOCTYPE html><html><head><meta charset="utf-8"><style>
        @page {{ size: {size}; margin: 30mm 20mm;
          @top-left {{ content: "[[TL]]" }}
          @top-center {{ content: "[[TC]]" }}
          @top-right {{ content: "[[TR]]"; {extra_rule} }}
          @bottom-right {{ content: "[[BR]]" }} }}
        </style></head><body><p>corpo</p></body></html>"#
    )
}

/// Each margin box has a default alignment (CSS Paged Media 3): `top-center` centres its text,
/// `bottom-right` right-aligns it, `top-left` left-aligns it, and all top and bottom boxes centre
/// vertically in their margin. An author `vertical-align` replaces the vertical default.
#[test]
fn margin_boxes_use_their_default_alignment() {
    for (size, w, h) in [
        ("A5", 419.53f32, 595.28f32),
        ("100mm 150mm", 283.465, 425.197),
    ] {
        let mm30 = 85.039f32;
        let side = 56.693f32;
        let runs = text_runs(&rendered(
            &margin_box_html(size, "vertical-align: top"),
            &base_options(),
        ));
        // Drawing order: the body text, then the boxes in position order TL, TC, TR, BR.
        assert_eq!(runs.len(), 5, "{size}: {runs:?}");
        let (tl, tc, tr, br) = (&runs[1], &runs[2], &runs[3], &runs[4]);
        let centre = w / 2.0;
        assert!(
            (tl.x - side).abs() < 1.0,
            "{size}: top-left starts at the left content edge: {tl:?}"
        );
        assert!(
            (tc.x + tc.width / 2.0 - centre).abs() < 3.0,
            "{size}: top-center is centred on the page: {tc:?}"
        );
        assert!(
            (br.x + br.width - (w - side)).abs() < 3.0,
            "{size}: bottom-right ends at the right content edge: {br:?}"
        );
        assert!(
            (tr.x + tr.width - (w - side)).abs() < 3.0,
            "{size}: top-right ends at the right content edge: {tr:?}"
        );
        // Vertical: middle of the top margin (baseline a bit below the middle, within the 12pt line).
        for b in [tl, tc] {
            assert!(
                b.baseline_from_top > mm30 * 0.4 && b.baseline_from_top < mm30 * 0.7,
                "{size}: baseline in the middle of the top margin: {b:?}"
            );
        }
        assert!(
            br.baseline_from_top > h - mm30 + mm30 * 0.4
                && br.baseline_from_top < h - mm30 + mm30 * 0.7,
            "{size}: baseline in the middle of the bottom margin: {br:?}"
        );
        assert!(
            tr.baseline_from_top < 20.0,
            "{size}: an author `vertical-align: top` sits at the top edge: {tr:?}"
        );
        // Without the author declaration the same box is centred like its siblings.
        let plain = text_runs(&rendered(&margin_box_html(size, ""), &base_options()));
        assert!(
            (plain[3].baseline_from_top - tl.baseline_from_top).abs() < 0.5,
            "{size}: {plain:?}"
        );
    }
}

/// The dompdf idiom: a `position: fixed` footer whose `:before` prints `counter(page)` and
/// `counter(pages)`, selected with a descendant selector and the single-colon spelling.
fn fixed_footer_html(chapters: usize) -> String {
    let body: String = (1..=chapters)
        .map(|i| format!(r#"<h1 style="page-break-before: always">[[CH{i}]]</h1><p>texto do capítulo {i}</p>"#))
        .collect();
    format!(
        r#"<!DOCTYPE html><html><head><meta charset="utf-8"><style>
        @page {{ size: A4; margin: 28mm 18mm 24mm 18mm; }}
        header {{ position: fixed; top: -20mm; left: 0; right: 0; height: 12mm; }}
        footer {{ position: fixed; bottom: -16mm; left: 0; right: 0; height: 10mm; text-align: right; }}
        footer .pagenum:before {{ content: "Página " counter(page) " de " counter(pages); }}
        </style></head><body>
        <header>[[HEADER]]</header>
        <footer><span class="pagenum"></span></footer>
        {body}</body></html>"#
    )
}

/// `counter(page)` / `counter(pages)` used to resolve only inside `@page` margin boxes; in a fixed
/// block they printed nothing, so the footer read just "Página". Each page now gets its own number.
#[test]
fn fixed_footer_prints_the_page_number_and_total_on_every_page() {
    for chapters in [1usize, 4, 12] {
        let pdf = rendered(&fixed_footer_html(chapters), &base_options());
        let n = page_count(&pdf);
        assert_eq!(n, chapters, "one page per chapter");
        let texts = page_texts(&pdf);
        for (i, text) in texts.iter().enumerate() {
            assert!(
                text.contains(&format!("Página {} de {n}", i + 1)),
                "{chapters} chapters, page {}: {text:?}",
                i + 1
            );
            assert_eq!(
                text.matches("Página").count(),
                1,
                "exactly one footer on page {}: {text:?}",
                i + 1
            );
            assert!(
                text.contains("[[HEADER]]"),
                "the fixed header without counters still repeats: {text:?}"
            );
        }
    }
}

/// A rule with an ancestor (`footer .pagenum`) or the `:before` spelling is not a "simple selector"
/// to the GCPM parser, so its `counter()` content was never resolved. Outside a fixed block the page
/// counters stay 0, as before.
#[test]
fn descendant_selectors_and_single_colon_pseudo_elements_resolve_counters() {
    let html = r#"<!DOCTYPE html><html><head><meta charset="utf-8"><style>
        .card { counter-increment: item; }
        .list .card:before { content: "Item " counter(item) ": "; }
        .other .card:after { content: " (x)"; }
        </style></head><body>
        <div class="list"><div class="card">alfa</div><div class="card">beta</div></div>
        <div class="other"><div class="card">gama</div></div>
        </body></html>"#;
    let text = page_texts(&rendered(html, &base_options()))
        .join(" ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    assert!(
        text.contains("Item 1: alfa") && text.contains("Item 2: beta"),
        "{text:?}"
    );
    // A rule must not leak onto an element outside its ancestor.
    assert!(
        !text.contains("Item 3") && !text.contains("alfa (x)") && text.contains("gama (x)"),
        "{text:?}"
    );
}

/// Parley shapes `fi` / `fl` / `ff` into one ligature glyph whose cluster text range covers only the
/// first character. The ToUnicode CMap then said "f" and the "i" was lost in copy and search
/// ("Ofcina"). The range now spans the whole ligature.
#[test]
fn ligatures_keep_all_their_characters_in_the_extracted_text() {
    let html = r#"<!DOCTYPE html><html><head><meta charset="utf-8"></head><body>
        <p>Oficina fluxo affair efetivo</p><ul><li>fluxo fino</li></ul></body></html>"#;
    let text = page_texts(&rendered(html, &base_options())).join(" ");
    for word in ["Oficina", "fluxo", "affair", "efetivo", "fino"] {
        assert!(text.contains(word), "{word:?} missing from {text:?}");
    }
}

fn has_fill(rects: &[([f32; 4], [f32; 3])], rgb: [f32; 3], at: [f32; 4]) -> bool {
    rects.iter().any(|(r, c)| {
        c.iter().zip(rgb).all(|(a, b)| (a - b).abs() < 0.01)
            && r.iter().zip(at).all(|(a, b)| (a - b).abs() < 0.6)
    })
}

/// A `background` on `<tr>`, `<tbody>` and `<col>` is painted behind the cells (CSS 2.1 17.5.1: table,
/// column groups, columns, row groups, rows, cells). Blitz gives rows no box, so unpatched fulgur
/// painted nothing: white text on a white page. With `border-spacing` the colour is only under the
/// cells, not in the gaps; a cell with its own opaque background keeps it. Chrome
/// (getBoundingClientRect, `td { width: 40px; height: 20px; padding: 0 }`, `border-spacing: 10px 6px`,
/// margin 20px) puts the cells at x = 30 / 80, y = 26 / 52 (row 2), 40 x 20 each.
#[test]
fn row_group_and_column_backgrounds_are_painted_behind_their_cells() {
    let html = r#"<!DOCTYPE html><html><head><style>
        @page { margin: 0 } body { margin: 0 }
        table { border-spacing: 10px 6px; margin: 20px }
        td { width: 40px; height: 20px; padding: 0 }
        </style></head><body><table>
        <col style="background:#0000ff"><col>
        <tbody style="background:#00ff00">
        <tr style="background:#ff0000"><td></td><td></td></tr>
        <tr><td></td><td style="background:#ffff00"></td></tr>
        </tbody></table></body></html>"#;
    let rects = filled_rects(&rendered(html, &json!({"default_fonts": false})), 1);
    let (red, green, yellow) = ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [1.0, 1.0, 0.0]);
    assert!(
        has_fill(&rects, red, [30.0, 26.0, 40.0, 20.0]),
        "row colour under cell 1 of row 1: {rects:?}"
    );
    assert!(
        has_fill(&rects, red, [80.0, 26.0, 40.0, 20.0]),
        "row colour under cell 2 of row 1: {rects:?}"
    );
    assert!(
        has_fill(&rects, green, [30.0, 52.0, 40.0, 20.0]),
        "row group colour under row 2: {rects:?}"
    );
    assert!(
        has_fill(&rects, yellow, [80.0, 52.0, 40.0, 20.0]),
        "a cell's own colour wins: {rects:?}"
    );
    assert!(
        !rects.iter().any(|(r, _)| r[0] > 69.0 && r[0] < 79.0),
        "nothing is painted in the 10px gap: {rects:?}"
    );
}

/// A translucent row colour over an opaque row group colour is composited (red at 50% over green).
#[test]
fn translucent_row_colours_are_composited_over_their_group() {
    let html = r#"<!DOCTYPE html><html><head><style>
        @page { margin: 0 } body { margin: 0 }
        table { border-collapse: collapse; margin: 20px } td { width: 40px; height: 20px; padding: 0 }
        </style></head><body><table><tbody style="background:#00ff00">
        <tr style="background:rgba(255,0,0,.5)"><td></td></tr></tbody></table></body></html>"#;
    let rects = filled_rects(&rendered(html, &json!({"default_fonts": false})), 1);
    assert!(
        has_fill(&rects, [0.502, 0.502, 0.0], [20.0, 20.0, 40.0, 20.0]),
        "{rects:?}"
    );
}

/// Fill rectangles in the 20px band of table number `k` (tables are 30px apart), left to right, as
/// `(x, width)`.
fn band(rects: &[([f32; 4], [f32; 3])], k: usize, row: usize) -> Vec<(f32, f32)> {
    let y = 30.0 * k as f32 + 20.0 * row as f32;
    let mut v: Vec<(f32, f32)> = rects
        .iter()
        .filter(|(r, _)| (r[1] - y).abs() < 0.6)
        .map(|(r, _)| (r[0], r[2]))
        .collect();
    v.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
    v
}

fn widths_are(got: &[(f32, f32)], want: &[f32]) {
    let w: Vec<f32> = got.iter().map(|g| g.1).collect();
    // Blitz rounds every box to whole px (Chrome keeps fractions): allow 1px.
    assert!(
        w.len() == want.len() && w.iter().zip(want).all(|(a, b)| (a - b).abs() <= 1.0),
        "column widths {w:?}, Chrome has {want:?}"
    );
    let mut x = got[0].0;
    for (g, wd) in got.iter().zip(want) {
        assert!((g.0 - x).abs() <= 1.5, "columns are contiguous: {got:?}");
        x += wd;
    }
}

/// Auto and fixed table layout, column widths as Chrome computes them (getBoundingClientRect of each
/// `td`; blocks of a given width stand in for text so the min / max-content widths do not depend on a font;
/// `@page`, body margin, border-spacing and cell padding are 0):
///  1. `width=800`, columns 30% / 10% (holding a 150px block) / 20%: each column gets at least its
///     min-content width, and the surplus (800 - 240 - 150 - 160) is shared 3 : 1 : 2, like the percentages.
///     Unpatched Blitz made the columns the percentages of the first row only (the table kept its 800px
///     but the columns covered 60%, and a column narrower than its content overlapped the next).
///  2. A table without `width`: fixed `width: 100 / 60` and an auto column of 40.
///  3. `width: 200px` with a 190px unbreakable cell and a 20px one: the table grows to the 210px it needs.
///  4. `table-layout: fixed`, `width: 400px`: the first row decides (100px, then the rest in equal parts,
///     whatever the content).
///  5. 60% + 70%: the second one is cut to what is left (40%).
///  6. `width=800`, three auto columns of 64 / 400 / 15: the surplus is shared in proportion to max-content.
///  7. A `width=100` (px) column keeps it; the auto ones (80 / 30) share the rest in proportion.
///  8. A `colspan=2` cell of 500 over columns of 100 and 100: the columns grow to hold it.
#[test]
fn table_column_widths_follow_percentages_min_content_and_the_table_width() {
    let html = r#"<!DOCTYPE html><html><head><style>
        @page { margin: 0 } body { margin: 0 } table { border-spacing: 0; margin: 0 0 10px 0 } td { padding: 0; height: 20px }
        td:nth-child(1){background:#f00} td:nth-child(2){background:#0f0} td:nth-child(3){background:#00f}
        div { height: 20px }
        </style></head><body>
        <table width="800"><tr><td width="30%"></td><td width="10%"><div style="width:150px"></div></td><td width="20%"></td></tr></table>
        <table><tr><td style="width:100px"></td><td style="width:60px"></td><td><div style="width:40px"></div></td></tr></table>
        <table style="width:200px"><tr><td width="10%"><div style="width:190px"></div></td><td width="50%"><div style="width:20px"></div></td></tr></table>
        <table style="width:400px;table-layout:fixed"><tr><td style="width:100px"><div style="width:300px"></div></td><td></td><td></td></tr></table>
        <table width="800"><tr><td width="60%"></td><td width="70%"></td></tr></table>
        <table width="800"><tr><td><div style="width:64px"></div></td><td><div style="width:400px"></div></td><td><div style="width:15px"></div></td></tr></table>
        <table width="800"><tr><td width="100"></td><td><div style="width:80px"></div></td><td><div style="width:30px"></div></td></tr></table>
        <table width="800"><tr><td colspan="2"><div style="width:500px"></div></td><td><div style="width:100px"></div></td></tr>
        <tr><td><div style="width:100px"></div></td><td><div style="width:100px"></div></td><td></td></tr></table>
        </body></html>"#;
    let rects = filled_rects(&rendered(html, &json!({"default_fonts": false})), 1);
    widths_are(&band(&rects, 0, 0), &[365.0, 191.7, 243.3]);
    widths_are(&band(&rects, 1, 0), &[100.0, 60.0, 40.0]);
    widths_are(&band(&rects, 2, 0), &[190.0, 20.0]);
    widths_are(&band(&rects, 3, 0), &[100.0, 150.0, 150.0]);
    widths_are(&band(&rects, 4, 0), &[480.0, 320.0]);
    widths_are(&band(&rects, 5, 0), &[106.9, 668.0, 25.1]);
    widths_are(&band(&rects, 6, 0), &[100.0, 509.1, 190.9]);
    widths_are(&band(&rects, 7, 0), &[666.7, 133.3]);
    widths_are(&band(&rects, 7, 1), &[333.3, 333.3, 133.3]);
}

/// `min-width` on a table cell is a floor of its column (a typical estimate price column has
/// `min-width: 18rem`): without it the column was sized by its content and the cell then overflowed the
/// table to the right, past the page edge. Chrome (`getBoundingClientRect`, 600px tables, `@page` and body
/// margin 0, no spacing / padding): a 100px column next to a `min-width: 300px` one: 150 / 450 (the surplus is
/// shared in proportion to max-content); `min-width: 18rem` (288px) on the first of three columns holding
/// 10 / 50 / 150px: 354.1 / 61.5 / 184.4.
#[test]
fn a_cell_min_width_is_a_floor_of_its_column() {
    let html = r#"<!DOCTYPE html><html><head><style>
        @page { margin: 0 } body { margin: 0 } table { border-spacing: 0; margin: 0 0 10px 0 } td { padding: 0; height: 20px }
        td:nth-child(1){background:#f00} td:nth-child(2){background:#0f0} td:nth-child(3){background:#00f}
        div { height: 20px }
        </style></head><body>
        <table style="width:600px"><tr><td><div style="width:100px"></div></td><td style="min-width:300px"><div style="width:20px"></div></td></tr></table>
        <table style="width:600px"><tr><td style="min-width:18rem"><div style="width:10px"></div></td><td><div style="width:50px"></div></td><td><div style="width:150px"></div></td></tr></table>
        </body></html>"#;
    let rects = filled_rects(&rendered(html, &json!({"default_fonts": false})), 1);
    widths_are(&band(&rects, 0, 0), &[150.0, 450.0]);
    widths_are(&band(&rects, 1, 0), &[354.1, 61.5, 184.4]);
}

/// The last lines of a short paragraph at the end of a page: a block of 3 lines (`<br>` first) that does not
/// fit under the bottom margin cannot be split without breaking widows / orphans (2 + 2), so Chrome moves it
/// whole to the next page. It used to be drawn in place, its last line below the page end, where nothing is
/// painted (a trailing line was lost). A5, 10mm margins, 15px lines, a 711px filler.
#[test]
fn a_short_paragraph_that_does_not_fit_the_page_end_moves_whole_to_the_next_page() {
    let html = r#"<!DOCTYPE html><html><head><style>@page{size:A5;margin:10mm} body{margin:0;font:12px/15px Arial}</style></head>
        <body><div style="height:711px"></div><div style="margin-top:5px"><div><br>LINEa<br>LINEb</div></div><p>END</p></body></html>"#;
    let texts = page_texts(&rendered(html, &json!({})));
    assert_eq!(texts.len(), 2, "{texts:?}");
    for w in ["LINEa", "LINEb", "END"] {
        assert_eq!(texts.join(" ").matches(w).count(), 1, "{w} once: {texts:?}");
    }
    assert!(
        texts[1].contains("LINEa") && texts[1].contains("LINEb"),
        "moved whole (Chrome): {texts:?}"
    );
}

/// An element with `position: running(name)` is taken out of the flow (CSS GCPM): the text after it
/// starts where it would without it, and `@bottom-center` (the only margin box of that edge that has
/// content) gets the whole width between the page margins, so a 100%-wide table in it fills it
/// (css-page-3 5.3.2.2: with B generated and A, C not, B gets the available width). Chrome has no
/// `position: running`, so the reference for the first line is the same page without the element:
/// unpatched fulgur laid the running element out in the body as well and pushed the next block down by
/// its height (a 98mm stub moved a whole invoice down).
#[test]
fn running_element_takes_no_room_in_the_flow_and_its_margin_box_spans_the_width() {
    let page = |stub: &str| {
        format!(
            r#"<!DOCTYPE html><html><head><style>
            @page {{ size: letter; margin: 12mm 12mm 98mm 12mm }}
            #stub {{ position: running(spstub) }}
            @page:first {{ @bottom-center {{ content: element(spstub); vertical-align: top }} }}
            </style></head><body>{stub}<p>Body page one</p><p style="page-break-before:always">Body page two</p></body></html>"#
        )
    };
    let stub = r#"<div id="stub"><table width="100%" style="background:#ffd"><tr><td>STUB LEFT</td><td align="right">STUB RIGHT</td></tr></table></div>"#;
    let opts = json!({"default_fonts": true});
    let with = rendered(&page(stub), &opts);
    let without = rendered(&page(""), &opts);
    let top = |pdf: &[u8]| {
        text_runs(pdf)
            .iter()
            .map(|r| r.baseline_from_top)
            .fold(f32::MAX, f32::min)
    };
    assert!(
        (top(&with) - top(&without)).abs() < 0.5,
        "first body line at {} with the running element, {} without it",
        top(&with),
        top(&without)
    );
    let texts = page_texts(&with);
    assert!(
        texts[0].contains("STUB LEFT") && texts[0].contains("Body page one"),
        "{texts:?}"
    );
    assert!(!texts[1].contains("STUB"), "@page:first only: {texts:?}");
    // The table (width 100% of the margin box) fills the space between the 12mm side margins.
    let rects = filled_rects(&with, 1);
    let (r, _) = rects
        .iter()
        .find(|(_, c)| (c[2] - 0.867).abs() < 0.02 && c[0] > 0.99)
        .unwrap_or_else(|| panic!("stub table background in {rects:?}"));
    assert!(
        (r[0] - 45.35).abs() < 1.0 && (r[2] - 725.3).abs() < 1.5,
        "stub box at x={} width={}, wanted 45.35 / 725.3",
        r[0],
        r[2]
    );
}

/// `tr { page-break-inside: avoid }` (the legacy spelling dompdf documents; fulgur-blitz only knew
/// `break-inside`) keeps a row whole. In a 360px page the 4th row (4 text lines in the first cell, one in
/// the others, all cells stretched to 75px) straddles the page end: its first cell's text fits, so it stayed on
/// page 1 while the single-line cells of the same row were pushed to page 2 (the real dompdf app,
/// `benchmarks/fixtures/real/vehicle-maintenance.html`, page 5: "Velas de ignição" lost its Quantidade / Preço /
/// Total). Every row must now have its cells on one page.
#[test]
fn a_table_row_with_page_break_inside_avoid_keeps_all_its_cells_on_one_page() {
    let rows: String = (1..=9)
        .map(|i| format!("<tr><td><strong>Item {i}</strong><br>d1<br>d2<br>d3</td><td>{i}x</td><td>R$ {i}</td><td><strong>T{i}</strong></td></tr>"))
        .collect();
    let html = format!(
        r#"<html><head><style>@page{{size:300px 360px;margin:20px}}
        table{{width:100%;border-collapse:collapse;font-size:9pt}} th,td{{padding:8px;border:1px solid #888}}
        .keep tr{{page-break-inside:avoid}}</style></head><body>
        <table class="keep"><thead><tr><th>Item</th><th>Q</th><th>P</th><th>T</th></tr></thead><tbody>{rows}</tbody></table></body></html>"#
    );
    let texts = page_texts(&rendered(&html, &json!({"default_fonts": true})));
    assert!(texts.len() >= 2, "{texts:?}");
    let mut seen = 0;
    for (n, t) in texts.iter().enumerate() {
        for i in 1..=9 {
            let (item, total) = (
                t.contains(&format!("Item {i}")),
                t.contains(&format!("T{i}")),
            );
            assert_eq!(
                item,
                total,
                "row {i}: its first and last cells are on different pages (page {}): {texts:?}",
                n + 1
            );
            assert_eq!(
                item,
                t.contains(&format!("{i}x")),
                "row {i}: quantity cell on another page than the item: {texts:?}"
            );
            seen += item as usize;
        }
    }
    assert_eq!(seen, 9, "every row is printed exactly once: {texts:?}");
}

/// A single-line `inline-block` (a badge such as "SERVICE DESCRIPTIONS") that does not fit
/// the rest of the page used to vanish: its line box was cut at the page end and its atomic child moved
/// to the next page, so the text was drawn nowhere. Chrome moves the badge, green box included, to page 2.
/// Also covers the same badge as the first child of a wrapper (the wrapper moves as a whole, and leaves no
/// border sliver at the end of page 1), and `page-break-inside: avoid` on that wrapper.
#[test]
fn an_inline_block_that_does_not_fit_moves_to_the_next_page_instead_of_vanishing() {
    let page = |body: &str| {
        format!(
            r#"<!DOCTYPE html><html><head><style>
            @page {{ size: letter; margin: 12mm }}
            .sh {{ background: #0be440; color: #fff; padding: 10px 12px; margin: 20px 0 10px; display: inline-block; line-height: 1.4 }}
            </style></head><body><div style="height:950px;background:#eee">filler</div>{body}</body></html>"#
        )
    };
    let green = [0.043, 0.894, 0.251];
    for body in [
        r#"<div class="sh">BADGE TEXT</div><div>after badge</div>"#,
        r#"<div style="border:2px solid red"><div class="sh">BADGE TEXT</div><div>after badge</div></div>"#,
        r#"<div style="page-break-inside:avoid"><div class="sh">BADGE TEXT</div><div>after badge</div></div>"#,
    ] {
        let pdf = rendered(&page(body), &json!({}));
        let texts = page_texts(&pdf);
        assert_eq!(texts.len(), 2, "{body}: {texts:?}");
        assert!(
            !texts[0].contains("BADGE"),
            "{body}: the badge is not left in the margin of page 1: {texts:?}"
        );
        assert!(
            texts[1].contains("BADGE TEXT") && texts[1].contains("after badge"),
            "{body}: {texts:?}"
        );
        let rects = filled_rects(&pdf, 2);
        assert!(
            rects.iter().any(
                |(r, c)| c.iter().zip(green).all(|(a, b)| (a - b).abs() < 0.01)
                    && r[1] < 100.0
                    && r[2] > 100.0
            ),
            "{body}: the green badge box is on page 2: {rects:?}"
        );
        assert!(
            !filled_rects(&pdf, 1)
                .iter()
                .any(|(_, c)| c.iter().zip(green).all(|(a, b)| (a - b).abs() < 0.01)),
            "{body}"
        );
    }
}

/// A raster that only exists in the asset bundle (every `data:` URI) has no intrinsic size for the engine,
/// so an `<img>` that depends on it collapsed to zero height and was not drawn: typical invoices lost the
/// stamp and the logos (`.logo { width: 150px; height: auto !important; max-height: 100px !important }`,
/// or no size at all). Chrome uses the intrinsic size, or the ratio when only one side is given.
/// `logo.png` is 480 x 160 px.
#[test]
fn data_uri_images_without_both_dimensions_use_their_intrinsic_size_and_ratio() {
    use base64::Engine as _;
    let png = base64::engine::general_purpose::STANDARD
        .encode(std::fs::read(fixture("assets/logo.png")).unwrap());
    let jpg = base64::engine::general_purpose::STANDARD
        .encode(std::fs::read(fixture("assets/photo.jpg")).unwrap());
    let page = |css: &str, img: &str| {
        format!(
            r#"<!DOCTYPE html><html><head><style>@page {{ margin: 12mm }} {css}</style></head><body><p>before</p>{img}</body></html>"#
        )
    };
    let pngsrc = format!("data:image/png;base64,{png}");
    // (css, <img> markup, expected drawn width pt, expected drawn height pt) - 1 CSS px = 0.75pt.
    let cases: Vec<(&str, String, f32, f32)> = vec![
        ("", format!(r#"<img src="{pngsrc}">"#), 360.0, 120.0),
        (
            ".logo{width:150px;height:auto!important;max-height:100px!important}",
            format!(r#"<img class="logo" src="{pngsrc}">"#),
            112.5,
            37.5,
        ),
        (
            "",
            format!(r#"<img src="{pngsrc}" style="width:240px">"#),
            180.0,
            60.0,
        ),
        (
            "",
            format!(r#"<img src="{pngsrc}" width="240">"#),
            180.0,
            60.0,
        ),
        (
            "",
            format!(r#"<img src="{pngsrc}" height="60">"#),
            135.0,
            45.0,
        ),
        (
            "img{max-width:100px}",
            format!(r#"<img src="{pngsrc}">"#),
            75.0,
            25.0,
        ),
        (
            "",
            format!(r#"<img src="{pngsrc}" width="100" height="100">"#),
            75.0,
            75.0,
        ),
        (
            "",
            format!(r#"<img src="data:image/jpeg;base64,{jpg}" style="width:100px">"#),
            75.0,
            f32::NAN,
        ),
    ];
    for (css, img, w, h) in cases {
        let pdf = rendered(&page(css, &img), &json!({}));
        let sizes = drawn_image_sizes(&pdf);
        assert_eq!(sizes.len(), 1, "{img:.80}: drawn once: {sizes:?}");
        let (dw, dh) = (sizes[0].0.abs(), sizes[0].1.abs());
        if w.is_finite() {
            assert!(
                (dw - w).abs() < 1.0,
                "{css} {img:.60}: width {dw}, Chrome has {w}"
            );
        }
        if h.is_finite() {
            assert!(
                (dh - h).abs() < 1.0,
                "{css} {img:.60}: height {dh}, Chrome has {h}"
            );
        } else {
            assert!(dh > 10.0, "{css} {img:.60}: has a height, {dh}");
        }
    }
    // A file inside the chroot but outside the base path is not read by the engine from disk either:
    // it has to get the same treatment as a `data:` image (it vanished without a size).
    let tmp = tempfile::tempdir().unwrap();
    let outside = tmp.path().to_path_buf();
    std::fs::copy(fixture("assets/logo.png"), outside.join("logo.png")).unwrap();
    let opts = json!({
        "base_path": fixtures().to_str().unwrap(),
        "chroot": [fixtures().to_str().unwrap(), outside.to_str().unwrap()],
    });
    let src = outside.join("logo.png");
    for (css, w, h) in [
        ("", 360.0, 120.0),
        ("img{max-width:100px}", 75.0, 25.0),
        (
            ".logo{width:150px;height:auto!important;max-height:100px!important}",
            112.5,
            37.5,
        ),
        ("img{width:240px}", 180.0, 60.0),
    ] {
        let html = format!(
            r#"<html><head><style>{css}</style></head><body><img class="logo" src="{}"></body></html>"#,
            src.display()
        );
        let pdf = rendered(&html, &opts);
        let s = drawn_image_sizes(&pdf);
        assert!(
            s.len() == 1 && (s[0].0 - w).abs() < 1.0 && (s[0].1.abs() - h).abs() < 1.0,
            "outside the base path {css}: {s:?}, Chrome has {w} x {h}"
        );
    }
    // A file with only a CSS width behaves the same.
    let pdf = rendered(
        r#"<html><body><img src="assets/logo.png" style="width:240px"></body></html>"#,
        &json!({"base_path": fixtures().to_str().unwrap()}),
    );
    let s = drawn_image_sizes(&pdf);
    assert!(
        s.len() == 1 && (s[0].0 - 180.0).abs() < 1.0 && (s[0].1.abs() - 60.0).abs() < 1.0,
        "{s:?}"
    );
}

/// A row that straddles the page end moves to the next page whole, with all its cells (dompdf never
/// splits a row that fits a page). Before, the tall cell was cut at a line edge and the short cells
/// stayed with its first lines (Chrome's behaviour); a cell was also once pushed below the remainder of
/// the cut cell, and the last line of the cut cell was dropped.
#[test]
fn a_row_that_straddles_the_page_end_keeps_its_cells_together() {
    let page = |row: &str| {
        format!(
            r#"<!DOCTYPE html><html><head><style>
            @page {{ size: letter; margin: 12mm }} body {{ margin: 0 }}
            table {{ border-collapse: collapse; width: 100% }} td {{ border: 1px solid #888; padding: 4px; vertical-align: top }}
            </style></head><body><div style="height:880px;background:#eee">filler</div>
            <table>{row}<tr><td>next row</td><td>x</td><td>y</td></tr></table></body></html>"#
        )
    };
    let tall = "<td>A line1<br>A line2<br>A line3<br>A line4<br>A line5<br>A line6</td>";
    for (name, row) in [
        (
            "tall cell first",
            format!("<tr>{tall}<td>B single</td><td>C single</td></tr>"),
        ),
        (
            "tall cell last",
            format!("<tr><td>B single</td><td>C single</td>{tall}</tr>"),
        ),
        (
            "empty cell",
            format!("<tr>{tall}<td>B single</td><td></td></tr>"),
        ),
    ] {
        let pdf = rendered(&page(&row), &json!({"paper": "letter", "margin": 12}));
        let texts = page_texts(&pdf);
        assert_eq!(texts.len(), 2, "{name}: {texts:?}");
        assert!(texts[0].contains("filler"), "{name}: {texts:?}");
        for w in [
            "A line1", "A line2", "A line3", "A line4", "A line5", "A line6", "B single",
            "next row",
        ] {
            assert!(texts[1].contains(w), "{name}: {w} on page 2: {texts:?}");
            assert!(
                !texts[0].contains(w),
                "{name}: {w} not on page 1: {texts:?}"
            );
        }
        if !name.contains("empty") {
            assert!(texts[1].contains("C single"), "{name}: {texts:?}");
        }
    }
}

/// Text must never fall off the page. With the global `tr { page-break-inside: avoid }` of a typical invoice
/// template, the totals block (an outer table row holding a nested table whose last row has an
/// inline-block "Pay Online" button) that did not fit the end of page 1 stayed there, with its lower rows
/// below the page end where nothing is drawn: "Dolor at saepe ..." and "Pay Online" were missing from
/// the PDF (batch 1 of 2026-12-13; v0.2.0 printed them). Chrome moves the block to page 2.
#[test]
fn an_avoid_row_that_does_not_fit_in_a_nested_table_is_never_lost() {
    let html = r#"<!DOCTYPE html><html><head><style>
        @page { size: letter; margin: 12mm } body { margin: 0 }
        table { border-collapse: collapse; width: 100% } td { padding: 5px; vertical-align: top }
        tr { page-break-inside: avoid }
        </style></head><body><div class="container"><div style="height:800px;background:#eee">filler</div>
        <table><tr><td style="width:33%">PAIDSTAMP</td><td style="width:67%">
          <table><tr><td>SUBTOTAL</td><td>$ 3,175.13</td></tr>
          <tr><td style="height:60px">PAYMENT ( Check ) - Payment info1</td><td>- $ 3,175.13</td></tr>
          <tr><td>Due Upon Receipt</td><td>$ 0.00</td></tr>
          <tr><td>Dolor at saepe quisquam dolore.</td><td><a style="display:inline-block;padding:6px 12px;background:#47a447;color:#fff">Pay Online</a></td></tr></table>
        </td></tr></table></div></body></html>"#;
    let pdf = rendered(html, &json!({"paper": "letter", "margin": 12}));
    let texts = page_texts(&pdf);
    // Nothing is drawn below the bottom margin (12mm = 34pt of 792pt) of page 1.
    let low: Vec<_> = text_runs(&pdf)
        .into_iter()
        .filter(|r| r.baseline_from_top > 758.0)
        .collect();
    assert!(low.is_empty(), "text below the page end: {low:?}");
    let all = texts.join(" ");
    for w in [
        "PAIDSTAMP",
        "SUBTOTAL",
        "PAYMENT",
        "Due Upon Receipt",
        "Dolor at saepe",
        "Pay Online",
    ] {
        assert!(all.contains(w), "{w} is lost: {texts:?}");
    }
    assert!(
        texts[0].contains("filler") && !texts[0].contains("Dolor"),
        "the block moves whole to the next page: {texts:?}"
    );
}

/// A `<br>` that ends a block or a table cell does not start a new line (`a<br>` is one line, `a<br><br>`
/// two). Every address cell of a typical invoice ends with one, so each row was a line too tall and
/// documents ran onto extra pages. Chrome (line-height 20px): the baselines of `a`, `b` and `c` are 20px = 15pt
/// apart; `d` after `<br><br>` keeps its empty line. (A block that holds only a `<br>` still gets two lines, Chrome one; not changed.)
#[test]
fn a_trailing_br_does_not_add_an_empty_line() {
    let html = r#"<!DOCTYPE html><html><head><style>
        @page { size: A5; margin: 0 } body { margin: 0; line-height: 20px }
        </style></head><body>
        <div>aaa<br>bbb<br></div><div>ccc<br><br></div><div>ddd</div><div>eee</div>
        <table><tr><td>fff<br>ggg<br></td><td>xxx</td></tr></table><div>hhh</div>
        </body></html>"#;
    let pdf = rendered(html, &json!({}));
    let runs = text_runs(&pdf);
    let base: Vec<f32> = runs.iter().map(|r| r.baseline_from_top).collect();
    // a b c d e f g h and the cell's x: 9 runs
    assert!(base.len() >= 8, "{base:?}");
    let gap = |i: usize, j: usize| ((base[j] - base[i]) / 0.75).round();
    assert_eq!(gap(0, 1), 20.0, "a -> b: {base:?}");
    assert_eq!(
        gap(1, 2),
        20.0,
        "b -> c: the trailing br of `a<br>b<br>` adds no line: {base:?}"
    );
    assert_eq!(
        gap(2, 3),
        40.0,
        "c -> d: `c<br><br>` keeps one empty line: {base:?}"
    );
}

/// `text-transform` is applied to the shaped text, so the PDF text layer holds the transformed text like
/// Chrome's (`pdftotext` of Chrome's PDF: "TR UPPERCASE CELL", "Pre-Emergent Fertilizer Don't (Grub)
/// 2nd-Step", "shout mixed", "STRASSE"). Typical invoices set it on `<tr>` (`style="text-transform:
/// uppercase"`) and on the section headers; it is inherited by the cells.
#[test]
fn text_transform_changes_the_text_that_is_drawn_and_extracted() {
    let html = r#"<!DOCTYPE html><html><body>
        <table><tr style="text-transform:uppercase"><td>tr uppercase cell</td></tr></table>
        <table style="text-transform:uppercase"><tr><td>table uppercase cell</td></tr></table>
        <div style="text-transform:uppercase">div uppercase &amp; more</div>
        <div style="text-transform:uppercase; border:1px solid"><strong>Fertilizer &amp; Pre-Emergent</strong></div>
        <p style="text-transform:capitalize">pre-emergent fertilizer don't (grub) 2nd-step</p>
        <p style="text-transform:lowercase">SHOUT Mixed</p>
        <p style="text-transform:uppercase">straße</p>
        <p>untouched Text</p></body></html>"#;
    let text = page_texts(&rendered(html, &json!({}))).join("\n");
    for want in [
        "TR UPPERCASE CELL",
        "TABLE UPPERCASE CELL",
        "DIV UPPERCASE & MORE",
        "FERTILIZER & PRE-EMERGENT",
        "Pre-Emergent Fertilizer Don't (Grub) 2nd-Step",
        "shout mixed",
        "STRASSE",
        "untouched Text",
    ] {
        assert!(text.contains(want), "{want:?} in {text:?}");
    }
}

/// An `inline-block` with text sits on the baseline of its last line (CSS 2.1 10.8.1), so the line is as
/// tall as its margin box and the next block starts below it. Parley put the whole box above the baseline
/// while the painter moved it down to its own baseline: the badge ("BILLING TYPE:") hung over the next
/// block. Chrome (16px DejaVu Sans, badge `padding: 10px 12px; line-height: 1.4`), distance in pt from the
/// badge text to the text of the next block: plain 23.25, `margin-top: 20px` 24.0, `margin-bottom: 20px`
/// 38.25, `margin: 20px 0 10px; vertical-align: middle` 31.5.
#[test]
fn an_inline_block_badge_makes_room_for_its_margin_box() {
    let html = r#"<!DOCTYPE html><html><head><style>
        @page { size: A5; margin: 0 } body { margin: 0; font-size: 16px }
        .sh { background: #0be440; color: #fff; padding: 10px 12px; font-weight: bold; display: inline-block; line-height: 1.4 }
        </style></head><body>
        <div class="sh">PLAIN</div><div>next1</div>
        <div class="sh" style="margin-top:20px">MTOP</div><div>next2</div>
        <div class="sh" style="margin-bottom:20px">MBOT</div><div>next3</div>
        <div class="sh" style="margin:20px 0 10px;vertical-align:middle">MID</div><div>next4</div>
        </body></html>"#;
    let runs = text_runs(&rendered(html, &json!({})));
    // Drawing order is text first, then the inline boxes: sort into reading order.
    let mut b: Vec<f32> = runs.iter().map(|r| r.baseline_from_top).collect();
    b.sort_by(|x, y| x.partial_cmp(y).unwrap());
    assert_eq!(b.len(), 8, "{b:?}");
    for (i, want) in [(0, 23.25), (2, 24.0), (4, 38.25), (6, 31.5)] {
        let got = b[i + 1] - b[i];
        // Within 1.5pt: the badge and its text round to whole px.
        assert!(
            (got - want).abs() < 1.5,
            "badge {i}: next block {got}pt below the badge text, Chrome has {want}: {b:?}"
        );
    }
}

/// A `table-row-group` (or header / footer group) that is not inside a real table, or whose children are
/// not rows, gets one anonymous row and ONE anonymous cell around its consecutive children (CSS 2.1
/// 17.2.1): they stack. Taffy has no such display and laid them out side by side, each as a column: the
/// "Good" / "Better" / "Best" package cards (`.inner { display: table-row-group }`
/// holding a header and a content block) had the header beside the list. Chrome: the header is above the
/// content, both at the cell's left edge.
#[test]
fn children_of_a_table_row_group_outside_a_table_stack_in_one_cell() {
    let html = r#"<!DOCTYPE html><html><head><style>
        @page { size: A5; margin: 10px } body { margin: 0 }
        .cell { display: table-cell; width: 50%; border: 1px solid #888 }
        .inner { display: table-row-group }
        </style></head><body>
        <div style="display:table;width:100%;table-layout:fixed">
        <div class="cell"><div class="inner"><div>HEADERONE</div><div>CONTENTONE words</div></div></div>
        <div class="cell"><div class="inner"><div>HEADERTWO</div><div>CONTENTTWO</div></div></div>
        </div></body></html>"#;
    let mut runs = text_runs(&rendered(html, &json!({})));
    assert_eq!(runs.len(), 4, "{runs:?}");
    runs.sort_by(|a, b| {
        (a.x.round(), a.baseline_from_top)
            .partial_cmp(&(b.x.round(), b.baseline_from_top))
            .unwrap()
    });
    // Left column: header, then content, same x. Right column the same.
    for col in [&runs[0..2], &runs[2..4]] {
        assert!(
            (col[0].x - col[1].x).abs() < 1.0,
            "header and content share the cell's left edge: {runs:?}"
        );
        assert!(
            col[1].baseline_from_top - col[0].baseline_from_top > 8.0,
            "content below the header: {runs:?}"
        );
    }
    assert!(
        runs[2].x > runs[0].x + 100.0,
        "two cells side by side: {runs:?}"
    );
}

/// `Helvetica`, `Arial` and `Helvetica Neue` are drawn with the embedded Liberation Sans (metric
/// compatible with Helvetica / Arial, SIL OFL), so text takes about the width it has in wkhtmltopdf (Nimbus Sans)
/// and Chrome on Linux (Liberation Sans). `sans-serif` alone is still DejaVu Sans. Width of
/// "office.greenway@example.com" at 13px: 136.0pt in Liberation Sans, 153pt in DejaVu Sans (Nimbus Sans in
/// wkhtmltopdf, which also rounds its zoom, measured 142pt).
#[test]
fn helvetica_and_arial_use_liberation_sans_with_helvetica_metrics() {
    let text = "office.greenway@example.com";
    let doc = |family: &str| {
        format!(
            r#"<html><head><style>@page{{margin:0}}body{{margin:0}}p{{margin:0;font:13px {family}}}</style></head><body><p>{text}</p></body></html>"#
        )
    };
    for family in [
        "Helvetica",
        "Arial",
        "\"Helvetica Neue\", Helvetica, Arial, sans-serif",
        "Helvetica, Verdana, Arial, sans-serif",
    ] {
        let pdf = rendered(&doc(family), &json!({}));
        let names = base_font_names(&pdf);
        assert!(
            names.iter().any(|n| n.ends_with("LiberationSans")),
            "{family}: {names:?}"
        );
        let w = text_runs(&pdf)[0].width;
        assert!(
            (w - 136.0).abs() < 1.5,
            "{family}: width {w}pt, Liberation Sans has 136.0pt (DejaVu Sans 153)"
        );
    }
    let pdf = rendered(&doc("sans-serif"), &json!({}));
    assert!(
        base_font_names(&pdf)
            .iter()
            .all(|n| !n.contains("Liberation")),
        "{:?}",
        base_font_names(&pdf)
    );
    assert!((text_runs(&pdf)[0].width - 153.0).abs() < 1.5);
}

/// `width: 100%` (or `width="100%"`) of a table is relative to the content box of its container, and
/// `max-width` has no effect on a table cell. In the Bootstrap invoices the tables sit in a `.container`
/// with `padding: 0 15px` and `box-sizing: border-box`: they were as wide as the container's border box
/// (30px past the right edge) and `.notes-column { max-width: 50% }` made the 50% column half as wide.
/// Chrome (getBoundingClientRect, container 725px, padding 15px): table x = 15, width 695; cells
/// 243.3 / 104.2 / 347.5, the last at x = 362.5.
#[test]
fn a_full_width_table_fills_the_content_box_of_a_padded_container_and_cells_ignore_max_width() {
    let html = r#"<!DOCTYPE html><html><head><style>
        @page { margin: 0 } * { box-sizing: border-box } body { margin: 0 }
        .c { padding: 0 15px; width: 725px } table { border-collapse: collapse } td { padding: 0; height: 20px }
        td:nth-child(1){background:#f00} td:nth-child(2){background:#0f0} td:nth-child(3){background:#00f}
        </style></head><body><div class="c">
        <table width="100%"><tr><td width="35%"></td><td width="15%"></td><td width="50%" style="max-width:50%"></td></tr></table>
        </div></body></html>"#;
    let rects = filled_rects(&rendered(html, &json!({"default_fonts": false})), 1);
    let cells = band(&rects, 0, 0);
    widths_are(&cells, &[243.3, 104.2, 347.5]);
    assert!(
        (cells[0].0 - 15.0).abs() < 1.5,
        "table starts at the content edge: {cells:?}"
    );
}

/// `table-layout: fixed` with columns that ask for less than the table (a preview bar: two cells of
/// 40% and 40% in a `width: 100%` table, so the green `tr` bar was 80% wide): the surplus goes to the fixed
/// columns in proportion, percentages keep their share, or, with only percentages, to those in proportion.
/// Chrome (800px table): 40% + 40% gives 400 / 400; 30% + 100px gives 240 / 560; 200px + 100px + auto gives
/// 200 / 100 / 500; 20% + 50px + 50px gives 160 / 320 / 320.
#[test]
fn a_fixed_layout_table_shares_the_surplus_like_chrome() {
    let html = r#"<!DOCTYPE html><html><head><style>
        @page { margin: 0 } body { margin: 0 } table { table-layout: fixed; border-collapse: collapse; width: 800px; margin: 0 0 10px 0 }
        td { padding: 0; height: 20px } td:nth-child(1){background:#f00} td:nth-child(2){background:#0f0} td:nth-child(3){background:#00f}
        </style></head><body>
        <table><tr><td style="width:40%"></td><td style="width:40%"></td></tr></table>
        <table><tr><td style="width:30%"></td><td style="width:100px"></td></tr></table>
        <table><tr><td style="width:200px"></td><td style="width:100px"></td><td></td></tr></table>
        <table><tr><td style="width:20%"></td><td style="width:50px"></td><td style="width:50px"></td></tr></table>
        </body></html>"#;
    let rects = filled_rects(&rendered(html, &json!({"default_fonts": false})), 1);
    widths_are(&band(&rects, 0, 0), &[400.0, 400.0]);
    widths_are(&band(&rects, 1, 0), &[240.0, 560.0]);
    widths_are(&band(&rects, 2, 0), &[200.0, 100.0, 500.0]);
    widths_are(&band(&rects, 3, 0), &[160.0, 320.0, 320.0]);
}

/// A block that is split by a page break and whose last child ends on the new page keeps its own bottom
/// padding and border, and its next sibling keeps the margin between them. A typical service
/// descriptions (`.service-description-item { margin-bottom: 8px; padding-bottom: 6px; border-bottom: 1px
/// solid }`) lost 7px + 8px at the break: "Winterizer" sat on the separator line of the item above.
/// Chrome: boxes 49px tall (title 20 + 3 margin + 19 + 6 padding + 1 border) 57px apart.
#[test]
fn items_after_a_page_break_keep_their_padding_border_and_margin() {
    // `page-break-inside: avoid !important` (a common spelling; `!important` made it be dropped) keeps
    // every item whole; without it the item on the break is cut and the next one must still be 57px on.
    for inside in ["page-break-inside: avoid !important", "color: #000"] {
        let html = format!(
            r#"<!DOCTYPE html><html><head><style>
        @page {{ size: letter; margin: 0 }} body {{ margin: 0 }}
        .item {{ margin-bottom: 8px; padding-bottom: 6px; border-bottom: 1px solid #000; background: #0f0; {inside} }}
        .t {{ height: 20px; margin-bottom: 3px }} .p {{ height: 19px }}
        </style></head><body><div style="height:960px"></div>
        <div class="section"><div class="item"><div class="t"></div><div class="p"></div></div>
        <div class="item"><div class="t"></div><div class="p"></div></div>
        <div class="item"><div class="t"></div><div class="p"></div></div>
        <div class="item"><div class="t"></div><div class="p"></div></div></div></body></html>"#
        );
        let pdf = rendered(&html, &json!({"default_fonts": false}));
        let mut ys: Vec<(f32, f32)> = filled_rects(&pdf, 2)
            .into_iter()
            .filter(|(_, c)| (c[1] - 1.0).abs() < 0.01 && c[0] < 0.01)
            .map(|(r, _)| (r[1], r[3]))
            .filter(|(_, h)| *h > 47.0)
            .collect();
        ys.sort_by(|a, b| a.partial_cmp(b).unwrap());
        assert!(ys.len() >= 2, "{inside}: whole items on page 2: {ys:?}");
        // Chrome: each box is 49px (the border is stroked over the last px), 57px apart.
        for w in ys.windows(2) {
            assert!(
                (w[1].0 - w[0].0 - 57.0).abs() < 1.5,
                "{inside}: 57px between the boxes: {ys:?}"
            );
        }
        if inside.starts_with("page-break") {
            assert!(
                (ys[0].0 - 0.0).abs() < 1.0,
                "{inside}: the first item on page 2 starts at the top: {ys:?}"
            );
        }
    }
}

fn float_page(body: &str) -> String {
    format!(
        r#"<!DOCTYPE html><html><head><style>
        @page {{ size: A5; margin: 0 }} body {{ margin: 0; font: 12px Arial }}
        </style></head><body>{body}</body></html>"#
    )
}

/// Runs sorted top to bottom, then left to right (baselines rounded so one line sorts by x).
fn runs_in_reading_order(pdf: &[u8]) -> Vec<TextRun> {
    let mut runs = text_runs(pdf);
    runs.sort_by(|a, b| {
        (a.baseline_from_top.round(), a.x)
            .partial_cmp(&(b.baseline_from_top.round(), b.x))
            .unwrap()
    });
    runs
}

/// `<td>name <span style="float: right">$price</span></td>` (package comparison cards): the price is on the
/// right edge of the cell and on the line of the name. Blitz has no float layout, so it used to be laid
/// out as a block under the name. Chrome (300px table, 12px Arial): the span ends at x = 300 and its top
/// is the cell's padding-top (4px), the same top as the name.
#[test]
fn a_float_right_price_sits_on_the_line_of_the_name_at_the_right_edge() {
    let html = float_page(
        r#"<table cellpadding="0" cellspacing="0" style="width:300px;border-collapse:collapse">
        <tr><td style="padding:4px 0;border-bottom:1px solid #eee">Fertilizer &amp; Pre-Emergent <span style="float:right;font-weight:600">$671.00</span></td></tr>
        <tr><td style="padding:4px 0;border-bottom:1px solid #eee">Grub <span style="float:right">$7.00</span></td></tr></table>"#,
    );
    let runs = runs_in_reading_order(&rendered(&html, &json!({})));
    assert_eq!(runs.len(), 4, "{runs:?}");
    // Rows: [name, price] twice; 300px = 225pt.
    for (name, price) in [(&runs[0], &runs[1]), (&runs[2], &runs[3])] {
        assert!(name.x < 1.0, "the name starts at the left edge: {runs:?}");
        assert!(
            (price.baseline_from_top - name.baseline_from_top).abs() < 1.0,
            "price on the line of the name: {runs:?}"
        );
        assert!(
            (price.x + price.width - 225.0).abs() < 1.5,
            "price ends at the right edge (225pt): {runs:?}"
        );
        assert!(
            price.x > name.x + name.width,
            "price right of the name: {runs:?}"
        );
    }
    // The second row is one line below the first, not two.
    assert!(
        runs[2].baseline_from_top - runs[0].baseline_from_top < 30.0,
        "rows are one line each: {runs:?}"
    );
}

/// A `float: left` box (a package-card checkbox) beside a `display: block; overflow: hidden`
/// title: the title is on the box's right, not under it. Chrome: margin box 4 + 20 + 8 = 32px, so the
/// title starts at 12px padding + 32px = 44px. (A floated checkbox is a border box, 20px wide as in
/// Chrome; Blitz's `input` rule would make it 26px.)
#[test]
fn a_float_left_box_has_its_block_neighbour_on_its_right() {
    let html = float_page(
        r#"<div style="width:300px;padding:12px;line-height:1.4;font-size:16px;font-weight:bold">
        <input type="checkbox" style="float:left;margin:2px 8px 0 4px;width:20px;height:20px">
        <span style="display:block;overflow:hidden;line-height:1.4">Good</span></div>
        <div style="padding:0 12px">Next</div>"#,
    );
    let runs = runs_in_reading_order(&rendered(&html, &json!({})));
    assert_eq!(runs.len(), 2, "{runs:?}");
    assert!(
        (runs[0].x - 33.0).abs() < 1.5,
        "title at 44px = 33pt: {runs:?}"
    );
    // Chrome: the header is 24 + 22.4px tall: "Next" is below one line, not below box + line.
    assert!(
        runs[1].baseline_from_top - runs[0].baseline_from_top < 24.0,
        "{runs:?}"
    );
}

/// Left floats first, right floats at the end (the first in the source is the outermost), in-flow text
/// between them on the same line. Chrome (300px): L at 0, R1 right edge 300, R2 right edge at R1's left.
/// (Real float layout since Blitz 0.3: the text before and after the left float are two runs.)
#[test]
fn left_and_right_floats_and_the_text_between_them_share_a_line() {
    let html = float_page(
        r#"<div style="width:300px">mid text <span style="float:left;width:40px">LEFT</span> more <span style="float:right">R1</span><span style="float:right">R2</span></div>"#,
    );
    let runs = runs_in_reading_order(&rendered(&html, &json!({})));
    assert_eq!(runs.len(), 5, "{runs:?}");
    let base = runs[0].baseline_from_top;
    assert!(
        runs.iter()
            .all(|r| (r.baseline_from_top - base).abs() < 1.0),
        "one line: {runs:?}"
    );
    // Left to right: L, "mid text", "more", R2, R1.
    assert!(runs[0].x < 1.0, "L at the left edge: {runs:?}");
    assert!(
        (runs[1].x - 30.0).abs() < 1.0,
        "the text starts after the 40px (30pt) float: {runs:?}"
    );
    let (r2, r1) = (&runs[3], &runs[4]);
    assert!(
        (r1.x + r1.width - 225.0).abs() < 1.5,
        "R1 ends at the right edge: {runs:?}"
    );
    assert!(
        (r2.x + r2.width - r1.x).abs() < 3.0,
        "R2 touches R1's left side: {runs:?}"
    );
}

/// The dompdf header idiom: a `position: fixed` bar with `left: 0; right: 0` holding a `float: right`
/// text and the title. fulgur lays fixed boxes out as roots, where a block fills the width but a flex
/// container shrinks to its content, so the row must fill it itself: the right text ends at the right
/// edge of the page (A5 = 419.5pt) and the title starts at the left one.
#[test]
fn a_position_fixed_header_with_a_float_right_text_spans_the_page() {
    let html = float_page(
        r#"<style>header { position: fixed; top: 0; left: 0; right: 0; height: 20px; border-bottom: 1px solid #000 }</style>
        <header><span style="float:right">RIGHT TEXT</span><strong>LEFT TITLE</strong></header><p style="margin-top:60px">body</p>"#,
    );
    let runs = runs_in_reading_order(&rendered(&html, &json!({})));
    let right = runs
        .iter()
        .find(|r| r.x > 100.0 && r.baseline_from_top < 20.0)
        .unwrap_or_else(|| panic!("{runs:?}"));
    let left = runs
        .iter()
        .find(|r| r.x < 1.0 && r.baseline_from_top < 20.0)
        .unwrap_or_else(|| panic!("{runs:?}"));
    assert!(
        (right.x + right.width - 419.5).abs() < 1.5,
        "right text ends at the page's right edge: {runs:?}"
    );
    assert!(
        (right.baseline_from_top - left.baseline_from_top).abs() < 1.0,
        "same line: {runs:?}"
    );
}

/// A `display: table-row-group` has no margin, border or padding (package cards set `padding: 25px`
/// on one inside a table cell). Chrome (300px table, 4px spacing, cell 292px): the group is as wide as the
/// cell and starts at its top-left corner, so the first child's text starts at 4 + 12px padding = 16px
/// = 12pt, 12px from the top. With the 25px padding applied it started at x 36pt.
#[test]
fn a_row_group_outside_a_table_ignores_its_padding_border_and_margin() {
    let html = float_page(
        r#"<div style="display:table;width:300px;table-layout:fixed;border-spacing:4px 0"><div style="display:table-cell;width:100%"><div style="display:table-row-group;padding:25px;border:3px solid red;margin:7px"><div style="padding:12px 0 0 12px">HEAD</div><div style="padding-left:12px">BODY</div></div></div></div>"#,
    );
    let runs = runs_in_reading_order(&rendered(&html, &json!({})));
    assert_eq!(runs.len(), 2, "{runs:?}");
    assert!(
        (runs[0].x - 12.0).abs() < 1.0,
        "HEAD at 16px = 12pt: {runs:?}"
    );
    assert!(
        runs[0].baseline_from_top < 22.0,
        "HEAD 12px down, not 37px: {runs:?}"
    );
    assert!((runs[1].x - 12.0).abs() < 1.0, "BODY under HEAD: {runs:?}");
}

/// Floats that do not fit beside each other wrap to the next line, and `clear` moves a block below them.
/// Chrome (`pdftotext -layout`): line 1 `WIDE1 ... text`, line 2 `WIDE2 ... RIGHT`, line 3 `CLEARED`. The second
/// container starts at the top again (the floats of the first one do not give it height), so its text
/// flows beside WIDE1 (x = 150pt) and its right float cannot go above WIDE2.
#[test]
fn floats_that_do_not_fit_one_row_wrap_and_clear_moves_below() {
    let html = float_page(
        r#"<div style="width:300px"><div style="float:left;width:200px">WIDE1</div><div style="float:left;width:200px">WIDE2</div></div>
        <div style="width:300px"><span style="float:right">RIGHT</span>text<div style="clear:both">CLEARED</div></div>"#,
    );
    let runs = runs_in_reading_order(&rendered(&html, &json!({})));
    assert_eq!(runs.len(), 5, "{runs:?}");
    let (wide1, text, wide2, right, cleared) = (&runs[0], &runs[1], &runs[2], &runs[3], &runs[4]);
    assert!(
        wide1.x < 1.0 && wide2.x < 1.0 && cleared.x < 1.0,
        "{runs:?}"
    );
    assert!(
        (text.baseline_from_top - wide1.baseline_from_top).abs() < 1.0
            && (text.x - 150.0).abs() < 1.5,
        "text beside WIDE1: {runs:?}"
    );
    assert!(
        (wide2.baseline_from_top - wide1.baseline_from_top - 10.5).abs() < 1.5,
        "WIDE2 one line (14px) below WIDE1: {runs:?}"
    );
    assert!(
        (right.baseline_from_top - wide2.baseline_from_top).abs() < 1.0
            && (right.x + right.width - 225.0).abs() < 1.5,
        "RIGHT on WIDE2's line at the right edge: {runs:?}"
    );
    assert!(
        cleared.baseline_from_top > wide2.baseline_from_top + 8.0,
        "CLEARED below the floats: {runs:?}"
    );
}

/// Float pages measured against Chromium (`pdftotext -bbox` of its print-to-pdf, A5, 12px/15px Arial,
/// `<br>`-separated lines so the line breaks do not depend on font widths). Lines are 11.25pt apart.
fn float_lines_page(body: &str) -> String {
    format!(
        r#"<!DOCTYPE html><html><head><meta charset="utf-8"><style>
        @page {{ size: A5; margin: 0 }} body {{ margin: 0; font: 12px/15px Arial }} p {{ margin: 0 }}
        </style></head><body>{body}</body></html>"#
    )
}

fn float_img(side: &str, h: u32, margin: &str) -> String {
    format!(
        r#"<img src="assets/logo.png" style="float:{side};width:60px;height:{h}px;margin:{margin}">"#
    )
}

fn float_lines(prefix: &str, n: u32) -> String {
    (1..=n)
        .map(|i| format!("{prefix}{i}"))
        .collect::<Vec<_>>()
        .join("<br>")
}

fn float_opts() -> serde_json::Value {
    json!({"base_path": fixtures().to_str().unwrap()})
}

fn assert_steps(runs: &[TextRun], from: usize, to: usize, step: f32) {
    for w in runs[from..=to].windows(2) {
        assert!(
            (w[1].baseline_from_top - w[0].baseline_from_top - step).abs() < 0.8,
            "line step {step}: {runs:?}"
        );
    }
}

/// A paragraph beside a `float: left` image: the lines next to it (the image and its margin are 45px = 3
/// lines tall) start after the float's margin box (70px = 52.5pt), the rest start at the left edge. Chrome:
/// x 52.5 for LA1-LA3, 0 for LA4-LA7 and AFTER.
#[test]
fn text_wraps_around_a_left_float_and_resumes_below_it() {
    let html = float_lines_page(&format!(
        r#"<div style="width:300px">{}<p>{}</p></div><p>AFTER</p>"#,
        float_img("left", 40, "0 10px 5px 0"),
        float_lines("LA", 7)
    ));
    let pdf = rendered(&html, &float_opts());
    assert_eq!(image_count(&pdf), 1);
    let runs = runs_in_reading_order(&pdf);
    assert_eq!(runs.len(), 8, "{runs:?}");
    for (i, r) in runs.iter().enumerate() {
        let want = if i < 3 { 52.5 } else { 0.0 };
        assert!(
            (r.x - want).abs() < 1.0,
            "line {i} starts at {want}: {runs:?}"
        );
    }
    assert_steps(&runs, 0, 7, 11.25);
}

/// The same with `float: right` and right-aligned text: the lines beside the image end at 230px (172.5pt),
/// the others at the right edge of the 300px column (225pt). Chrome: 172.5 / 225.
#[test]
fn text_wraps_around_a_right_float_and_resumes_below_it() {
    let html = float_lines_page(&format!(
        r#"<div style="width:300px;text-align:right">{}<p>{}</p></div><p>AFTER</p>"#,
        float_img("right", 40, "0 0 5px 10px"),
        float_lines("RB", 7)
    ));
    let runs = runs_in_reading_order(&rendered(&html, &float_opts()));
    assert_eq!(runs.len(), 8, "{runs:?}");
    for (i, r) in runs.iter().take(7).enumerate() {
        let want = if i < 3 { 172.5 } else { 225.0 };
        assert!(
            (r.x + r.width - want).abs() < 1.0,
            "line {i} ends at {want}: {runs:?}"
        );
    }
    assert!(runs[7].x < 1.0, "AFTER at the left edge: {runs:?}");
    assert_steps(&runs, 0, 7, 11.25);
}

/// `clear: both` puts the paragraph below the float even when the float is taller than the text before
/// it (2 lines beside a 40px = 30pt image). Chrome: LC1/LC2 at x 52.5, CLEARED 18.75pt under LC2 (the
/// float's bottom), LAST one line further.
#[test]
fn clear_moves_a_block_below_the_float() {
    let html = float_lines_page(&format!(
        r#"<div style="width:300px">{}<p>{}</p><p style="clear:both">CLEARED</p><p>LAST</p></div>"#,
        float_img("left", 40, "0 10px 0 0"),
        float_lines("LC", 2)
    ));
    let runs = runs_in_reading_order(&rendered(&html, &float_opts()));
    assert_eq!(runs.len(), 4, "{runs:?}");
    assert!(
        (runs[0].x - 52.5).abs() < 1.0 && (runs[1].x - 52.5).abs() < 1.0,
        "{runs:?}"
    );
    assert!(runs[2].x < 1.0 && runs[3].x < 1.0, "{runs:?}");
    assert!(
        (runs[2].baseline_from_top - runs[1].baseline_from_top - 18.75).abs() < 1.0,
        "CLEARED at the float's bottom: {runs:?}"
    );
    assert!(
        (runs[3].baseline_from_top - runs[2].baseline_from_top - 11.25).abs() < 0.8,
        "{runs:?}"
    );
}

/// Four 90px floats in a 300px column: three fit in a row (x = 0 / 67.5 / 135pt), the fourth wraps below
/// the row (20px = 15pt lower) and `clear: both` text follows it. Chrome: rows 15pt apart.
#[test]
fn floats_in_a_row_wrap_to_the_next_row_when_they_do_not_fit() {
    let boxes: String = (1..=4)
        .map(|i| {
            format!(r#"<div style="float:left;width:90px;height:20px;background:#ccc">F{i}</div>"#)
        })
        .collect();
    let html = float_lines_page(&format!(
        r#"<div style="width:300px">{boxes}<p style="clear:both">AFTERROW</p></div>"#
    ));
    let runs = runs_in_reading_order(&rendered(&html, &json!({})));
    assert_eq!(runs.len(), 5, "{runs:?}");
    for (r, x) in runs.iter().zip([0.0, 67.5, 135.0]) {
        assert!(
            (r.x - x).abs() < 1.0 && (r.baseline_from_top - runs[0].baseline_from_top).abs() < 0.8,
            "row 1: {runs:?}"
        );
    }
    assert!(
        runs[3].x < 1.0
            && (runs[3].baseline_from_top - runs[0].baseline_from_top - 15.0).abs() < 1.0,
        "F4 wraps: {runs:?}"
    );
    assert!(
        runs[4].x < 1.0
            && (runs[4].baseline_from_top - runs[3].baseline_from_top - 15.0).abs() < 1.0,
        "AFTERROW below F4: {runs:?}"
    );
}

/// A float taller (100px = 75pt) than the paragraph it sits in: the following block keeps flowing beside
/// it until the float ends (6 lines after SHORT), then returns to the left edge. Chrome: x 52.5 for SHORT
/// and NB1-NB6, 0 for NB7 and NB8.
#[test]
fn a_float_taller_than_its_paragraph_pushes_the_next_block_aside() {
    let html = float_lines_page(&format!(
        r#"<div style="width:300px">{}<p>SHORT</p></div><p>{}</p>"#,
        float_img("left", 100, "0 10px 0 0"),
        float_lines("NB", 8)
    ));
    let runs = runs_in_reading_order(&rendered(&html, &float_opts()));
    assert_eq!(runs.len(), 9, "{runs:?}");
    for (i, r) in runs.iter().enumerate() {
        let want = if i < 7 { 52.5 } else { 0.0 };
        assert!(
            (r.x - want).abs() < 1.0,
            "line {i} starts at {want}: {runs:?}"
        );
    }
    assert_steps(&runs, 0, 8, 11.25);
}

/// Floats inside table cells: a `float: left` image in the first cell (46px = 34.5pt wide float + margin: the
/// lines beside it start at 49.5pt, the line below it at the cell's left edge) and a `float: right` price in
/// the second cell that ends at the right edge. Chrome: C1-C3 at x 49.5, C4 at 0, price right edge 225,
/// the table is as tall as the cell with the 4 lines.
#[test]
fn floats_inside_table_cells_wrap_text_and_stay_in_their_cell() {
    let html = float_lines_page(&format!(
        r#"<table cellspacing="0" cellpadding="0" style="width:300px"><tr><td style="width:150px;vertical-align:top">{}{}</td><td style="vertical-align:top"><span style="float:right">$9.00</span>cell two name</td></tr></table><p>AFTERTABLE</p>"#,
        float_img("left", 40, "0 6px 0 0"),
        float_lines("C", 4)
    ));
    let runs = runs_in_reading_order(&rendered(&html, &float_opts()));
    assert_eq!(runs.len(), 7, "{runs:?}");
    // First line: C1, "cell two name", "$9.00" (sorted by x: C1 first, price last).
    assert!(
        (runs[0].x - 49.5).abs() < 1.0,
        "C1 beside the float: {runs:?}"
    );
    let price = runs
        .iter()
        .take(3)
        .max_by(|a, b| a.x.partial_cmp(&b.x).unwrap())
        .unwrap();
    assert!(
        (price.x + price.width - 225.0).abs() < 1.5,
        "price at the right edge: {runs:?}"
    );
    assert!(
        (runs[3].x - 49.5).abs() < 1.0 && (runs[4].x - 49.5).abs() < 1.0,
        "C2 and C3 beside the float: {runs:?}"
    );
    assert!(
        runs[5].x < 1.0,
        "C4 below the float at the cell's left edge: {runs:?}"
    );
    assert!(
        (runs[6].baseline_from_top - runs[5].baseline_from_top - 11.25).abs() < 0.8
            && runs[6].x < 1.0,
        "AFTERTABLE: {runs:?}"
    );
}

/// A float that is a sibling of the paragraph (not inside it), near the page end. Chrome fragments the paragraph (PB1-PB6 on page 1) and moves the
/// float to page 2, where PB7-PB12 flow beside it. fulgur's paginator treats a paragraph that holds a
/// float as one unit: the whole paragraph (with its float) moves to page 2, so page 1 is empty. Known
/// difference; what is checked is that nothing is lost, the lines beside the float are indented by it
/// (8 lines = 120px) and the text after the block follows on page 2.
#[test]
fn a_float_near_the_page_end_moves_with_its_paragraph_to_the_next_page() {
    let html = float_lines_page(&format!(
        r#"<div style="height:700px"></div><div style="width:300px">{}<p>{}</p></div><p>AFTERBREAK</p>"#,
        float_img("left", 120, "0 10px 0 0"),
        float_lines("PB", 12)
    ));
    let pdf = rendered(&html, &float_opts());
    assert_eq!(image_count(&pdf), 1);
    let texts = page_texts(&pdf);
    assert_eq!(texts.len(), 2, "{texts:?}");
    for i in 1..=12 {
        assert_eq!(
            texts.join(" ").matches(&format!("PB{i} ")).count(),
            1,
            "PB{i} once: {texts:?}"
        );
    }
    assert!(
        texts[0].trim().is_empty(),
        "known difference: page 1 stays empty: {texts:?}"
    );
    assert!(
        texts[1].contains("PB12") && texts[1].contains("AFTERBREAK"),
        "{texts:?}"
    );
}

/// A paragraph that holds a float is split at the page end like any other paragraph (Chrome: the same line count per
/// page as without the float, the float drawn once on page 1). It used to be one unit: a paragraph taller than a page lost
/// its float and, shorter, moved whole. A float that sits across the page end goes to the next page with the
/// line it is anchored to (Chrome also keeps the lines after the float on page 1; here they follow it).
#[test]
fn a_paragraph_holding_a_float_splits_at_the_page_end() {
    let html = float_lines_page(&format!(
        r#"<div style="width:300px"><p>{}{}</p></div><p>AFTERBREAK</p>"#,
        float_img("left", 120, "0 10px 0 0"),
        float_lines("PB", 100)
    ));
    let pdf = rendered(&html, &float_opts());
    assert_eq!(image_count(&pdf), 1, "the float is drawn");
    let texts = page_texts(&pdf);
    assert_eq!(texts.len(), 2, "{texts:?}");
    for i in 1..=100 {
        assert_eq!(
            texts
                .join(" ")
                .split_whitespace()
                .filter(|w| *w == format!("PB{i}"))
                .count(),
            1,
            "PB{i} once"
        );
    }
    assert!(
        texts[0].contains("PB1 ") && texts[0].contains("PB52 ") && !texts[0].contains("PB53 "),
        "{texts:?}"
    );
    assert!(
        texts[1].contains("PB100") && texts[1].contains("AFTERBREAK"),
        "{texts:?}"
    );

    let html = float_lines_page(&format!(
        r#"<div style="width:300px"><p>{}{}{}</p></div><p>AFTERBREAK</p>"#,
        float_lines("PB", 44),
        float_img("left", 120, "0 10px 0 0"),
        float_lines("PC", 26)
    ));
    let pdf = rendered(&html, &float_opts());
    assert_eq!(image_count(&pdf), 1, "the float is drawn once");
    let texts = page_texts(&pdf);
    assert_eq!(texts.len(), 2, "{texts:?}");
    let all = texts.join(" ");
    for i in 1..=44 {
        assert_eq!(
            all.split_whitespace()
                .filter(|w| *w == format!("PB{i}"))
                .count(),
            1,
            "PB{i} once: {texts:?}"
        );
    }
    for i in 1..=26 {
        assert_eq!(
            all.split_whitespace()
                .filter(|w| *w == format!("PC{i}"))
                .count(),
            1,
            "PC{i} once: {texts:?}"
        );
    }
    assert!(
        texts[0].contains("PB1 "),
        "the paragraph starts on page 1: {texts:?}"
    );
    assert!(texts[1].contains("AFTERBREAK"), "{texts:?}");
}

/// Inline images are placed even when none of the document's font families resolves to a font (Blitz 0.3 shapes
/// text, and so places inline boxes, only with a font; fulgur-blitz registers a blank last-resort font for
/// that case and never draws runs set in it): no font registered at all, or only Pacifico registered while the
/// document asks for another family. The text of such a document is still not drawn and no font reaches the
/// PDF, as in v0.3.0.
#[test]
fn inline_images_are_placed_when_no_font_family_resolves() {
    let html = r#"<html><body style="font-family: Nonexistent"><p>Texto</p><img src="assets/logo.png" width="40" height="20"> <img src="assets/photo.jpg" width="40" height="20"></body></html>"#;
    for opts in [
        json!({"base_path": fixtures().to_str().unwrap(), "default_fonts": false}),
        json!({"base_path": fixtures().to_str().unwrap(), "default_fonts": false, "fonts": [fixture("assets/Pacifico-Regular.ttf").to_str().unwrap()]}),
    ] {
        let pdf = rendered(html, &opts);
        assert_eq!(image_count(&pdf), 2, "both inline images are drawn: {opts}");
        assert!(
            base_font_names(&pdf).is_empty(),
            "no font is embedded: {:?}",
            base_font_names(&pdf)
        );
    }
}

/// `<p>` blocks around the `page-break-pdf` div: an empty block with a forced break both
/// before and after. `nested` puts everything inside a wrapper `<div>`, which takes the fragmenter
/// through its nested walk instead of the body-level one.
fn break_pdf_html(between: &str, nested: bool) -> String {
    let (open, close) = if nested {
        ("<div>", "</div>")
    } else {
        ("", "")
    };
    format!(
        r#"<!DOCTYPE html><html><head><style>
        @page {{ size: letter; margin: 0 }} body {{ margin: 0 }}
        .brk {{ page-break-before: always; page-break-after: always }}
        </style></head><body>{open}<p>FIRST</p>{between}<p>SECOND</p>{close}</body></html>"#
    )
}

fn break_opts(collapse: Option<bool>) -> serde_json::Value {
    let mut o = base_options();
    if let Some(c) = collapse {
        o["collapse_adjacent_breaks"] = json!(c);
    }
    o
}

#[test]
fn collapse_adjacent_breaks_is_off_by_default_and_keeps_the_blank_page() {
    for opts in [break_opts(None), break_opts(Some(false))] {
        for nested in [false, true] {
            let pdf = rendered(&break_pdf_html(r#"<div class="brk"></div>"#, nested), &opts);
            assert_eq!(
                page_count(&pdf),
                3,
                "before and after each start a page: FIRST, blank, SECOND (nested: {nested})"
            );
        }
    }
}

#[test]
fn collapse_adjacent_breaks_merges_the_two_breaks_of_an_empty_block() {
    for nested in [false, true] {
        let pdf = rendered(
            &break_pdf_html(r#"<div class="brk"></div>"#, nested),
            &break_opts(Some(true)),
        );
        assert_eq!(page_count(&pdf), 2, "nested: {nested}");
        let texts = page_texts(&pdf);
        assert!(
            texts[0].contains("FIRST") && !texts[0].contains("SECOND"),
            "{texts:?}"
        );
        assert!(texts[1].contains("SECOND"), "{texts:?}");
    }
}

#[test]
fn collapse_adjacent_breaks_collapses_a_run_of_empty_breaking_blocks() {
    for nested in [false, true] {
        let html = break_pdf_html(
            r#"<div class="brk"></div><div class="brk"></div><div class="brk"></div>"#,
            nested,
        );
        assert_eq!(
            page_count(&rendered(&html, &break_opts(Some(true)))),
            2,
            "nested: {nested}"
        );
        assert_eq!(
            page_count(&rendered(&html, &break_opts(None))),
            5,
            "off keeps every blank page (nested: {nested})"
        );
    }
}

#[test]
fn collapse_adjacent_breaks_keeps_a_break_that_has_content_in_between() {
    for nested in [false, true] {
        let html = break_pdf_html(
            r#"<div class="brk"></div><p>MIDDLE</p><div class="brk"></div>"#,
            nested,
        );
        let pdf = rendered(&html, &break_opts(Some(true)));
        assert_eq!(
            page_count(&pdf),
            3,
            "FIRST, MIDDLE, SECOND (nested: {nested})"
        );
        let texts = page_texts(&pdf);
        assert!(texts[1].contains("MIDDLE"), "{texts:?}");
    }
}

/// Baseline distances between the rows of a three-row table.
fn row_steps(doctype: &str, table_rule: &str) -> Vec<f32> {
    let html = format!(
        r#"{doctype}<html><head><style>@page {{ size: letter; margin: 0 }} body {{ margin: 0; font-size: 14px; line-height: 3 }}
        table {{ font-size: 13px; {table_rule} }}</style></head><body>
        <table><tr><td>T1</td></tr><tr><td>T2</td></tr><tr><td>T3</td></tr></table></body></html>"#
    );
    let pdf = rendered(&html, &base_options());
    let ys: Vec<f32> = text_runs(&pdf)
        .iter()
        .map(|r| r.baseline_from_top)
        .collect();
    ys.windows(2).map(|w| w[1] - w[0]).collect()
}

#[test]
fn tables_of_a_document_without_a_doctype_do_not_inherit_the_line_height() {
    // Chrome (quirks mode): the rows are 14.2pt apart with `body { line-height: 2 }`, i.e. `line-height: normal`
    // inside the table; with a doctype the table inherits the 2. (The body line-height is 3 here: Pacifico's
    // `normal` is about 1.8 em with the real font metrics Blitz 0.3 uses, so 2 no longer separated the two.)
    let quirks = row_steps("", "");
    let standards = row_steps("<!DOCTYPE html>", "");
    let normal = row_steps("<!DOCTYPE html>", "line-height: normal");
    assert_eq!(quirks.len(), 2);
    assert!(
        quirks
            .iter()
            .zip(&normal)
            .all(|(a, b)| (a - b).abs() < 0.05),
        "quirks {quirks:?} == normal {normal:?}"
    );
    assert!(
        quirks[0] + 3.0 < standards[0],
        "quirks {quirks:?} standards {standards:?}"
    );
    // The author's own rule still wins in quirks mode.
    let own = row_steps("", "line-height: 3");
    assert!(
        (own[0] - standards[0]).abs() < 0.05,
        "{own:?} {standards:?}"
    );
}

#[test]
fn collapse_adjacent_breaks_drops_the_empty_page_a_trailing_break_opens() {
    let html = r#"<!DOCTYPE html><html><head><style>@page { size: letter; margin: 0 } body { margin: 0 }
        .brk { page-break-before: always; page-break-after: always }</style></head><body><p>FIRST</p><div class="brk"></div></body></html>"#;
    // Chrome prints the empty page (2 pages); wkhtmltopdf does not.
    assert_eq!(page_count(&rendered(html, &break_opts(None))), 2);
    assert_eq!(page_count(&rendered(html, &break_opts(Some(true)))), 1);
}

/// Baselines (pt from the page top) of every text run of the first page, in drawing order.
fn baselines(html: &str, opts: &serde_json::Value) -> Vec<f32> {
    text_runs(&rendered(html, opts))
        .iter()
        .map(|r| r.baseline_from_top)
        .collect()
}

fn valign_html(first_cell_style: &str, second_cell_style: &str) -> String {
    format!(
        r#"<!DOCTYPE html><html><head><style>@page {{ margin: 0 }} body {{ margin: 0; font-size: 9pt }}
        table {{ border-spacing: 0 }} td {{ padding: 6px }}</style></head><body>
        <table><tr><td style="{first_cell_style}">AAA<br>BBB</td><td style="{second_cell_style}">4x</td></tr></table></body></html>"#
    )
}

/// A table cell takes the `vertical-align` of its row group (UA sheet: `middle`); `top` and `bottom`
/// are honoured. 9pt DejaVu is a 14px = 10.5pt line, so in a row of two lines a one-line cell has
/// 10.5pt to spare: `middle` moves its text down by half, `bottom` by all of it (Chrome and dompdf).
#[test]
fn table_cell_content_follows_vertical_align_middle_top_and_bottom() {
    let opts = json!({"margin": 0});
    for (style, shift) in [
        ("", 5.25f32),
        ("vertical-align: middle", 5.25),
        ("vertical-align: top", 0.0),
        ("vertical-align: bottom", 10.5),
        ("vertical-align: baseline", 0.0),
    ] {
        let b = baselines(&valign_html("", style), &opts);
        assert_eq!(b.len(), 3, "{style}: {b:?}");
        assert!(
            (b[2] - b[0] - shift).abs() < 0.3,
            "{style:?}: the one-line cell sits {shift}pt below the first line, got {b:?}"
        );
    }
    // Inherited from the row, and the `valign` attribute.
    let row = valign_html("", "").replace("<tr>", "<tr style=\"vertical-align: bottom\">");
    let b = baselines(&row, &opts);
    assert!((b[2] - b[0] - 10.5).abs() < 0.3, "{b:?}");
    let attr =
        valign_html("", "").replace("<td style=\"\">AAA", "<td valign=\"top\" style=\"\">AAA");
    let attr = attr.replace("<td style=\"\">4x", "<td valign=\"bottom\" style=\"\">4x");
    let b = baselines(&attr, &opts);
    assert!((b[2] - b[0] - 10.5).abs() < 0.3, "{b:?}");
}

#[test]
fn table_cell_blocks_and_rowspan_cells_are_aligned_in_their_row() {
    let opts = json!({"margin": 0});
    let blocks = r#"<!DOCTYPE html><html><head><style>@page { margin: 0 } body { margin: 0; font-size: 9pt }
        table { border-spacing: 0 } td { padding: 6px }</style></head><body>
        <table><tr><td><div>AAA</div><div>BBB</div></td><td><div>4x</div></td></tr></table></body></html>"#;
    let b = baselines(blocks, &opts);
    assert!(
        (b[2] - b[0] - 5.25).abs() < 0.3,
        "block children are centred: {b:?}"
    );

    let span = r#"<!DOCTYPE html><html><head><style>@page { margin: 0 } body { margin: 0; font-size: 9pt }
        table { border-spacing: 0 } td { padding: 6px }</style></head><body>
        <table><tr><td>R1</td><td rowspan="2">SPAN</td></tr><tr><td>R2</td></tr></table></body></html>"#;
    let b = baselines(span, &opts);
    // Drawing order: R1, SPAN, R2.
    let pitch = b[2] - b[0];
    assert!(
        (b[1] - b[0] - pitch / 2.0).abs() < 0.3,
        "a rowspan cell is centred over both rows: {b:?}"
    );
}

#[test]
fn a_collapsed_table_cell_is_centred_too() {
    let html =
        valign_html("", "").replace("<table>", "<table style=\"border-collapse: collapse\">");
    let b = baselines(&html, &json!({"margin": 0}));
    assert!((b[2] - b[0] - 5.25).abs() < 0.5, "{b:?}");
}

fn lines_html(style: &str) -> String {
    format!(
        r#"<!DOCTYPE html><html><head><style>@page {{ margin: 0 }} body {{ margin: 0; font-family: 'DejaVu Sans' }}
        div {{ background: #c00; {style} }}</style></head><body><div>aaa<br>bbb<br>ccc</div></body></html>"#
    )
}

/// `line_height: "dompdf"` sizes lines like dompdf 3.1.4: `line-height: normal` is 1.2 times the
/// font size, times the font's ascent + descent (DejaVu 1.164) times `fontHeightRatio` 1.1, so 9pt
/// lines are 13.83pt apart (browser: 14px = 10.5pt); the default stays the browser's.
#[test]
fn line_height_dompdf_gives_the_dompdf_line_box_and_css_stays_the_default() {
    let css = |opts: serde_json::Value, style: &str| {
        let b = baselines(&lines_html(style), &opts);
        assert_eq!(b.len(), 3, "{b:?}");
        (b[1] - b[0], b[2] - b[1])
    };
    let dompdf = json!({"margin": 0, "line_height": "dompdf"});
    let pitch = |opts: &serde_json::Value, style: &str| css(opts.clone(), style).0;
    let near = |a: f32, b: f32| assert!((a - b).abs() < 0.05, "{a} != {b}");

    near(pitch(&json!({"margin": 0}), "font-size: 9pt"), 10.5);
    near(
        pitch(
            &json!({"margin": 0, "line_height": "css"}),
            "font-size: 9pt",
        ),
        10.5,
    );
    near(pitch(&dompdf, "font-size: 9pt"), 13.83);
    near(pitch(&dompdf, "font-size: 10pt"), 15.37);
    near(pitch(&dompdf, "font-size: 20pt; line-height: 1.2"), 30.73);
    near(pitch(&dompdf, "font-size: 10pt; line-height: 2"), 25.61);
    // 30px = 22.5pt of a 10pt font: 22.5 / 10 * 12.80
    near(pitch(&dompdf, "font-size: 10pt; line-height: 30px"), 28.81);
    // The default mode is untouched by a line-height (26.67px, rounded to whole pixels: 27px).
    near(
        pitch(&json!({"margin": 0}), "font-size: 10pt; line-height: 2"),
        20.25,
    );
}

/// dompdf draws a line's text on a baseline 0.8 of the line box below its top.
#[test]
fn line_height_dompdf_puts_the_baseline_at_four_fifths_of_the_line_box() {
    let pdf = rendered(
        &lines_html("font-size: 10pt"),
        &json!({"margin": 0, "line_height": "dompdf"}),
    );
    let top = filled_rects(&pdf, 1)
        .iter()
        .find(|(_, c)| c[0] > 0.7 && c[1] < 0.1)
        .expect("the red box")
        .0[1]
        * 0.75;
    let first = text_runs(&pdf)[0].baseline_from_top;
    assert!(
        (first - top - 12.29).abs() < 0.6,
        "baseline {first} is 0.8 * 15.37pt = 12.29pt below the box top {top}"
    );
}

/// The `[x, y, width, height]` (CSS px) of the red (`#c00`) box a test draws.
fn red_box(pdf: &[u8]) -> [f32; 4] {
    filled_rects(pdf, 1)
        .iter()
        .find(|(_, c)| c[0] > 0.7 && c[1] < 0.1 && c[2] < 0.1)
        .expect("the red box")
        .0
}

fn near_px(a: f32, b: f32) {
    assert!((a - b).abs() < 0.6, "{a} != {b}");
}

/// A table is `box-sizing: border-box` in dompdf 3.1.4 whatever the stylesheet says: `width: 100%`
/// and `width: 300px` are the outer width, borders (and padding) included, for
/// `border-collapse: collapse` and for `separate` alike (measured). The content-box rule that
/// `box_sizing: dompdf` applies to every other box made a collapsed table overflow its container by
/// half the sum of its side borders, and a separate one by the whole of its borders and padding.
/// `box_sizing: css` has always laid tables out border-box, so it is the reference.
#[test]
fn box_sizing_dompdf_keeps_tables_border_box() {
    let page = |table_css: &str| {
        format!(
            r#"<!DOCTYPE html><html><head><style>@page {{ margin: 0 }} * {{ margin: 0; padding: 0 }}
            body {{ padding: 20px }} table {{ {table_css} }} td {{ background: #c00 }}</style></head>
            <body><table><tr><td>a</td><td>c</td></tr></table></body></html>"#
        )
    };
    // The right edge of the painted red (cells; the table's own background for separate tables).
    let widest = |table_css: &str, mode: &str| {
        let pdf = rendered(&page(table_css), &json!({"margin": 0, "box_sizing": mode}));
        filled_rects(&pdf, 1)
            .iter()
            .filter(|(_, c)| c[0] > 0.7 && c[1] < 0.1 && c[2] < 0.1)
            .map(|(r, _)| r[0] + r[2])
            .fold(0.0f32, f32::max)
    };
    let collapsed = "width: 100%; border-collapse: collapse;";
    let separate = "width: 100%; border-collapse: separate; border-spacing: 0; border: 4px solid #c00; padding: 6px; background: #c00;";
    let cases = [
        // (table css, expected right edge in px: the container's 774 minus the unpainted outer half
        // of a collapsed border)
        (format!("{collapsed} border-left: 4px solid #c00; border-right: 1px solid #c00"), 772.0),
        (format!("{collapsed} border-left: 8px solid #c00"), 773.0),
        (format!("{collapsed} border-right: 4px solid #c00"), 771.0),
        (separate.to_string(), 773.7),
        (
            "width: 300px; border-collapse: separate; border-spacing: 0; border: 4px solid #c00; padding: 6px; background: #c00;".to_string(),
            320.0,
        ),
    ];
    for (css, want) in cases {
        for mode in ["css", "dompdf"] {
            let edge = widest(&css, mode);
            assert!((edge - want).abs() < 0.9, "{mode} {css}: {edge} != {want}");
        }
    }
}

/// dompdf 3.1.4 does not implement `box-sizing`: every box is content-box, even under
/// `* { box-sizing: border-box }`. `box_sizing: "dompdf"` does the same; `"css"` honours it.
#[test]
fn box_sizing_dompdf_makes_every_box_content_box_and_css_honours_it() {
    let html = r#"<!DOCTYPE html><html><head><style>@page { margin: 0 } * { box-sizing: border-box }
        body { margin: 0 } div { width: 200px; height: 100px; padding: 10px; border: 5px solid #000; background: #c00 }
        </style></head><body><div></div></body></html>"#;
    let css = red_box(&rendered(html, &json!({"margin": 0, "box_sizing": "css"})));
    near_px(css[2], 200.0);
    near_px(css[3], 100.0);
    // The default is the css behaviour of 0.6.
    let default = red_box(&rendered(html, &json!({"margin": 0})));
    near_px(default[2], 200.0);
    near_px(default[3], 100.0);
    // 200 + 2 * 10 + 2 * 5 by 100 + 2 * 10 + 2 * 5
    let dompdf = red_box(&rendered(
        html,
        &json!({"margin": 0, "box_sizing": "dompdf"}),
    ));
    near_px(dompdf[2], 230.0);
    near_px(dompdf[3], 130.0);
    // An inline `box-sizing` is ignored too, and so is the table default.
    let inline = r#"<!DOCTYPE html><html><head><style>@page { margin: 0 } body { margin: 0 }</style></head>
        <body><div style="box-sizing: border-box; width: 200px; height: 100px; padding: 10px; background: #c00"></div></body></html>"#;
    near_px(
        red_box(&rendered(
            inline,
            &json!({"margin": 0, "box_sizing": "dompdf"}),
        ))[2],
        220.0,
    );
    near_px(
        red_box(&rendered(
            inline,
            &json!({"margin": 0, "box_sizing": "css"}),
        ))[2],
        200.0,
    );
}

fn image_data_uri() -> String {
    use base64::Engine as _;
    let png = base64::engine::general_purpose::STANDARD
        .encode(std::fs::read(fixture("assets/logo.png")).unwrap());
    format!("data:image/png;base64,{png}")
}

fn strut_html(inner: &str, style: &str) -> String {
    let inner = inner.replace(
        "IMG",
        &format!(
            r#"<img src="{}" style="width: 40px; height: 40px">"#,
            image_data_uri()
        ),
    );
    format!(
        r#"<!DOCTYPE html><html><head><style>@page {{ margin: 0 }} body {{ margin: 0; font-family: 'DejaVu Sans' }}
        div {{ background: #c00; {style} }}</style></head><body><div>{inner}</div></body></html>"#
    )
}

/// dompdf has no strut: a line box is as tall as its tallest item, so a padded div holding only an
/// image is the image plus the padding. The browser adds the strut's descent below the image.
#[test]
fn dompdf_line_height_has_no_strut_for_an_image_only_line() {
    let html = strut_html("IMG", "padding: 10px; font-size: 16px");
    let dompdf = red_box(&rendered(
        &html,
        &json!({"margin": 0, "line_height": "dompdf"}),
    ));
    near_px(dompdf[3], 60.0);
    let css = red_box(&rendered(
        &html,
        &json!({"margin": 0, "line_height": "css"}),
    ));
    assert!(css[3] > 63.0, "the css line keeps the strut: {css:?}");
    let default = red_box(&rendered(&html, &json!({"margin": 0})));
    near_px(default[3], css[3]);
}

/// `[x, y, width, height]` (CSS px from the page's top left) of every image a page draws, from the
/// `cm` that precedes each `Do` with the transforms in force (`q` / `Q` / `cm`) applied.
fn drawn_image_boxes(pdf: &[u8], page: usize) -> Vec<[f32; 4]> {
    type M = [f32; 6];
    fn mul(a: M, b: M) -> M {
        // a applied first, then b (PDF row-vector convention).
        [
            a[0] * b[0] + a[1] * b[2],
            a[0] * b[1] + a[1] * b[3],
            a[2] * b[0] + a[3] * b[2],
            a[2] * b[1] + a[3] * b[3],
            a[4] * b[0] + a[5] * b[2] + b[4],
            a[4] * b[1] + a[5] * b[3] + b[5],
        ]
    }
    let doc = parse(pdf);
    let pid = *doc.get_pages().get(&(page as u32)).expect("page exists");
    let page_h = doc
        .get_object(pid)
        .and_then(|o| o.as_dict())
        .ok()
        .and_then(|d| d.get(b"MediaBox").ok())
        .and_then(|o| o.as_array().ok())
        .map(|a| num(&a[3]))
        .expect("MediaBox");
    let content = lopdf::content::Content::decode(&doc.get_page_content(pid)).unwrap();
    let (mut ctm, mut stack, mut out): (M, Vec<M>, Vec<[f32; 4]>) =
        ([1.0, 0.0, 0.0, 1.0, 0.0, 0.0], Vec::new(), Vec::new());
    for op in &content.operations {
        match op.operator.as_str() {
            "q" => stack.push(ctm),
            "Q" => ctm = stack.pop().unwrap_or(ctm),
            "cm" if op.operands.len() == 6 => {
                let m = [0, 1, 2, 3, 4, 5].map(|i| num(&op.operands[i]));
                ctm = mul(m, ctm);
            }
            "Do" => {
                let xs = [0.0f32, 1.0].map(|u| [0.0f32, 1.0].map(|v| (u, v)));
                let pts: Vec<(f32, f32)> = xs
                    .iter()
                    .flatten()
                    .map(|&(u, v)| {
                        (
                            u * ctm[0] + v * ctm[2] + ctm[4],
                            u * ctm[1] + v * ctm[3] + ctm[5],
                        )
                    })
                    .collect();
                let (x0, x1) = pts
                    .iter()
                    .fold((f32::MAX, f32::MIN), |a, p| (a.0.min(p.0), a.1.max(p.0)));
                let (y0, y1) = pts
                    .iter()
                    .fold((f32::MAX, f32::MIN), |a, p| (a.0.min(p.1), a.1.max(p.1)));
                out.push([
                    x0 / 0.75,
                    (page_h - y1) / 0.75,
                    (x1 - x0) / 0.75,
                    (y1 - y0) / 0.75,
                ]);
            }
            _ => {}
        }
    }
    out
}

/// `strut_html` with a second kind of image: `IMG` is 40px, `@BIG@` 80px.
fn mixed_html(inner: &str, style: &str) -> String {
    let big = format!(
        r#"<img src="{}" style="width: 80px; height: 80px">"#,
        image_data_uri()
    );
    strut_html(inner, style).replace("@BIG@", &big)
}

/// dompdf (`FrameReflower\Block::vertical_align`) leaves an inline box alone when it is the only
/// thing on its line (white space and `<br>` do not count): measured with dompdf 3.1.4, a 48px image
/// in a div with 14px of padding is drawn at y = 14, not at 0.8 * the line box minus its height.
/// With the baseline shift applied to it too, the image rose 0.2 * its height out of the box.
#[test]
fn dompdf_line_height_leaves_a_lone_image_where_it_sits() {
    let dompdf = json!({"margin": 0, "line_height": "dompdf"});
    for inner in ["IMG", " IMG ", "\n  IMG\n", "IMG<br>"] {
        let html = strut_html(inner, "padding: 14px 0; font-size: 16px");
        let pdf = rendered(&html, &dompdf);
        let (b, img) = (red_box(&pdf), drawn_image_boxes(&pdf, 1));
        assert_eq!(img.len(), 1, "{inner:?}");
        near_px(img[0][1] - b[1], 14.0);
        near_px(img[0][3], 40.0);
    }
    // The css modes put the image on the line's top too (the strut only adds below it).
    for opts in [
        json!({"margin": 0, "line_height": "css"}),
        json!({"margin": 0}),
    ] {
        let pdf = rendered(
            &strut_html("IMG", "padding: 14px 0; font-size: 16px"),
            &opts,
        );
        near_px(drawn_image_boxes(&pdf, 1)[0][1] - red_box(&pdf)[1], 14.0);
    }
}

/// An image in a cell beside a taller one, `vertical-align: middle`: centred in the row.
#[test]
fn dompdf_line_height_centres_a_lone_image_in_its_cell() {
    let html = strut_html(
        r#"<table style="border-collapse: separate; border-spacing: 0; background: #c00"><tr>
        <td style="vertical-align: middle; padding: 0">IMG</td>
        <td style="padding: 0"><div style="height: 100px; background: #fff"></div></td></tr></table>"#,
        "background: none; font-size: 16px",
    );
    let pdf = rendered(&html, &json!({"margin": 0, "line_height": "dompdf"}));
    let (b, img) = (red_box(&pdf), drawn_image_boxes(&pdf, 1));
    near_px(b[3], 100.0);
    // (100 - 40) / 2
    near_px(img[0][1] - b[1], 30.0);
}

/// With text (or another box) on the line, dompdf puts the baseline 0.8 of the line box below its
/// top and the image's bottom on it, whether the image is shorter or taller than the text. (Measured
/// with dompdf 3.1.4: a 20px image beside 16px text bottoms at 29.7 for a line of 24.6; an 80px one
/// beside the same text bottoms at 64 for a line of 80, so it sticks out above the box.)
#[test]
fn dompdf_line_height_puts_an_image_that_shares_its_line_on_the_baseline() {
    let dompdf = json!({"margin": 0, "line_height": "dompdf"});
    for inner in ["IMG HHH", "@BIG@ HHH", "IMG IMG", "HHH IMG"] {
        let html = mixed_html(inner, "padding: 10px 0; font-size: 16px");
        let pdf = rendered(&html, &dompdf);
        let (b, imgs) = (red_box(&pdf), drawn_image_boxes(&pdf, 1));
        let line = b[3] - 20.0;
        for img in imgs {
            let bottom = img[1] + img[3] - b[1] - 10.0;
            assert!(
                (bottom - 0.8 * line).abs() < 0.6,
                "{inner:?}: the image bottom is at {bottom}, 0.8 of the {line}px line is {}",
                0.8 * line
            );
        }
    }
}

/// White space between two items is not an item: it does not make the line taller either.
#[test]
fn dompdf_line_height_white_space_between_items_does_not_add_height() {
    let html = strut_html("\n  IMG \n  IMG\n", "padding: 10px; font-size: 16px");
    let dompdf = red_box(&rendered(
        &html,
        &json!({"margin": 0, "line_height": "dompdf"}),
    ));
    near_px(dompdf[3], 60.0);
    assert!(dompdf[2] > 0.0);
}

/// The text of a line is sized by its own runs, not by the parent's font: two 10px lines inside a
/// 20px div are two 10px dompdf lines (1.1 * 1.2 * 1.164 * 10px = 15.37px each), not two 20px ones,
/// and the white space between two spans adds nothing. The default css mode keeps the strut.
#[test]
fn dompdf_line_height_lines_come_from_their_runs_not_from_the_parent() {
    let dompdf = json!({"margin": 0, "line_height": "dompdf"});
    let two = strut_html(
        r#"<span style="font-size: 10px">aaa<br>bbb</span>"#,
        "font-size: 20px",
    );
    near_px(red_box(&rendered(&two, &dompdf))[3], 30.73);
    let spaced = strut_html(
        r#"<span style="font-size: 10px">aaa</span> <span style="font-size: 10px">bbb</span>"#,
        "font-size: 20px",
    );
    near_px(red_box(&rendered(&spaced, &dompdf))[3], 15.37);
    // Text straight in the div still has the div's line height.
    let plain = strut_html("aaa<br>bbb", "font-size: 20px");
    near_px(red_box(&rendered(&plain, &dompdf))[3], 61.46);
    // css mode: the 20px strut (24px) on every line.
    let css = red_box(&rendered(&two, &json!({"margin": 0, "line_height": "css"})));
    near_px(css[3], 48.0);
}

/// Every `TJ` on the first page with the character spacing (`Tc`) in force when it is drawn, the
/// strings' glyph count and the numeric adjustments (1/1000 em) between the glyphs.
fn tj_runs(pdf: &[u8]) -> Vec<(f32, usize, Vec<f32>)> {
    let doc = parse(pdf);
    let (_, pid) = doc.get_pages().into_iter().next().unwrap();
    let content = doc.get_and_decode_page_content(pid).unwrap();
    let mut tc = 0.0f32;
    let mut out = Vec::new();
    for op in &content.operations {
        match op.operator.as_str() {
            "Tc" => tc = num(&op.operands[0]),
            "TJ" => {
                let (mut glyphs, mut adj) = (0, Vec::new());
                for item in op.operands[0].as_array().unwrap() {
                    match item {
                        lopdf::Object::String(bytes, _) => glyphs += bytes.len() / 2,
                        other => adj.push(num(other)),
                    }
                }
                out.push((tc, glyphs, adj));
            }
            _ => {}
        }
    }
    out
}

fn spaced_html(style: &str, text: &str) -> String {
    format!(
        r#"<!DOCTYPE html><html><body style="font-size: 12pt; margin: 0"><p style="{style}">{text}</p></body></html>"#
    )
}

/// Letter-spacing is the PDF character spacing (`Tc`), not a gap after every glyph in the `TJ`
/// array: text extractors that read a large negative `TJ` number as a space turned "VEREDITO"
/// into "V E R E D I T O". krilla 0.7 wrote the gaps; `patches/krilla` writes `Tc` instead.
#[test]
fn letter_spacing_is_character_spacing_not_tj_gaps() {
    let opts = json!({"margin": 0, "default_font": "Pacifico", "default_fonts": false,
        "fonts": [fixture("assets/Pacifico-Regular.ttf").to_str().unwrap()]});
    let pdf = rendered(&spaced_html("letter-spacing: 2px", "VEREDITO"), &opts);
    let runs = tj_runs(&pdf);
    assert_eq!(runs.len(), 1, "{runs:?}");
    let (tc, glyphs, adj) = &runs[0];
    assert_eq!(*glyphs, 8);
    // 2px of a 12pt (16px) font, in user space (points): 2 * 0.75
    assert!((tc - 1.5).abs() < 0.001, "Tc = {tc}");
    // Before: every gap was -125 (2px / 16px * 1000) plus the kerning. Now only the kerning is left.
    assert!(
        adj.iter().all(|a| (a + 125.0).abs() > 50.0),
        "TJ still carries letter-spacing gaps: {adj:?}"
    );
    assert!(adj.iter().all(|a| a.abs() < 125.0), "{adj:?}");
    // Tc is text state: it is back to 0 after the run, whatever is drawn next.
    let doc = parse(&pdf);
    let (_, pid) = doc.get_pages().into_iter().next().unwrap();
    let ops = doc.get_and_decode_page_content(pid).unwrap().operations;
    let last_tc = ops.iter().rev().find(|o| o.operator == "Tc").unwrap();
    assert_eq!(num(&last_tc.operands[0]), 0.0);
    assert_eq!(page_texts(&pdf)[0].trim(), "VEREDITO");
}

/// The text keeps its width: the run is as wide as the same run without letter-spacing plus
/// `Tc` after every glyph, and word-spacing still adds its extra on the space glyphs.
#[test]
fn letter_and_word_spacing_keep_the_width_of_the_run() {
    let opts = json!({"margin": 0, "default_font": "Pacifico", "default_fonts": false,
        "fonts": [fixture("assets/Pacifico-Regular.ttf").to_str().unwrap()]});
    let width = |style: &str| {
        let pdf = rendered(&spaced_html(style, "AB CD"), &opts);
        let runs = text_runs(&pdf);
        assert_eq!(runs.len(), 1);
        (runs[0].width, tj_runs(&pdf))
    };
    let (plain, plain_tj) = width("");
    let (spaced, spaced_tj) = width("letter-spacing: 2px");
    let (both, both_tj) = width("letter-spacing: 2px; word-spacing: 10px");
    assert!(plain_tj[0].0 == 0.0, "{plain_tj:?}");
    assert!((spaced_tj[0].0 - 1.5).abs() < 0.001, "{spaced_tj:?}");
    assert!((both_tj[0].0 - 1.5).abs() < 0.001, "{both_tj:?}");
    // 5 glyphs of 1.5pt
    assert!((spaced - plain - 7.5).abs() < 0.01, "{plain} {spaced}");
    // plus 10px = 7.5pt on the one space
    assert!((both - spaced - 7.5).abs() < 0.01, "{spaced} {both}");
    // Only the space differs from the character spacing: -(10px / 16px * 1000) = -625 left in the array.
    assert!(
        both_tj[0].2.iter().any(|a| (a + 625.0).abs() < 1.0),
        "{:?}",
        both_tj[0].2
    );
}

/// Text without letter-spacing is written as before: no `Tc`, kerning stays in the `TJ`.
#[test]
fn text_without_letter_spacing_has_no_character_spacing() {
    let opts = json!({"margin": 0, "default_font": "Pacifico", "default_fonts": false,
        "fonts": [fixture("assets/Pacifico-Regular.ttf").to_str().unwrap()]});
    let pdf = rendered(&spaced_html("", "Veredito da vistoria"), &opts);
    let doc = parse(&pdf);
    let (_, pid) = doc.get_pages().into_iter().next().unwrap();
    let ops = doc.get_and_decode_page_content(pid).unwrap().operations;
    assert!(ops.iter().all(|o| o.operator != "Tc"), "{ops:?}");
    assert_eq!(page_texts(&pdf)[0].trim(), "Veredito da vistoria");
}

/// Parentheses inside the strings of the page's content stream (raw bytes, escapes intact) that
/// are not escaped. pdf-writer leaves balanced `(` `)` bare, and extractors that end a string at
/// the first `)` (smalot/pdfparser) then lose the rest of the line.
fn unescaped_parens_in_strings(pdf: &[u8]) -> usize {
    let doc = parse(pdf);
    let (_, pid) = doc.get_pages().into_iter().next().unwrap();
    let raw = doc.get_page_content(pid);
    let (mut found, mut in_str, mut i) = (0, false, 0);
    while i < raw.len() {
        match (in_str, raw[i]) {
            (_, b'\\') if in_str => i += 1,
            (false, b'(') => in_str = true,
            (true, b'(') => found += 1,
            (true, b')') => in_str = false,
            _ => {}
        }
        i += 1;
    }
    found
}

/// A subset font numbers its glyphs in order of first use, so after 39 other letters the glyphs
/// 40 and 41 (the codes 00 28 and 00 29, `(` and `)`) stand side by side in one string.
#[test]
fn glyph_strings_never_carry_unescaped_parentheses() {
    let opts = json!({"margin": 0});
    let text = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
    for style in ["", "letter-spacing: 2px"] {
        let pdf = rendered(&spaced_html(style, text), &opts);
        assert_eq!(unescaped_parens_in_strings(&pdf), 0, "style {style:?}");
        assert_eq!(page_texts(&pdf)[0].trim(), text, "style {style:?}");
    }
}

/// dompdf never splits a table row that fits a page: the row moves to the next page whole. A row of
/// two stacked blocks (a dot, then a date) used to be cut between them at the page end, with the dots
/// at the bottom of one page and the dates at the top of the next.
#[test]
fn a_one_row_table_with_stacked_blocks_never_splits_across_a_page_break() {
    let teal = [0.059, 0.463, 0.431];
    let cell = |d: &str| {
        format!(
            r#"<td style="text-align:center;padding:0 2px;vertical-align:top"><div style="width:10px;height:10px;margin:0 auto;background:#0f766e"></div><div style="font-size:6.5pt;margin-top:3px;white-space:nowrap">{d}</div></td>"#
        )
    };
    let cells: String = ["01/26", "02/26", "03/26"]
        .iter()
        .map(|d| cell(d))
        .collect();
    let tables: String = (0..30)
        .map(|_| format!(r#"<table style="border-collapse:collapse;margin-top:12px" cellpadding="0" cellspacing="0"><tr>{cells}</tr></table>"#))
        .collect();
    // Several page heights, so that some page end falls between the dot and the date.
    for height in (200..260).step_by(3) {
        let html = format!(
            "<html><head><style>@page{{size:300px {height}px;margin:20px}}</style></head><body>{tables}</body></html>"
        );
        let pdf = rendered(&html, &json!({"default_fonts": true}));
        let texts = page_texts(&pdf);
        assert!(texts.len() >= 3, "{texts:?}");
        let (mut dots_total, mut dates_total) = (0, 0);
        for (n, t) in texts.iter().enumerate() {
            let dots = filled_rects(&pdf, n + 1)
                .iter()
                .filter(|(r, c)| near(c, &teal) && r[2] > 8.0 && r[2] < 12.0)
                .count();
            let dates = t.matches("01/26").count() * 3;
            assert_eq!(
                dots,
                dates,
                "height {height}, page {}: dots and dates are not together: {texts:?}",
                n + 1
            );
            dots_total += dots;
            dates_total += dates;
        }
        assert_eq!((dots_total, dates_total), (90, 90), "height {height}");
    }
}

/// A row of a multi-row table that does not fit the rest of the page moves, with all its cells, to the
/// next page.
#[test]
fn a_row_that_straddles_the_page_end_moves_whole_to_the_next_page() {
    let rows: String = (1..=12)
        .map(|i| format!(r#"<tr><td style="vertical-align:top"><div>R{i}a</div><div>R{i}b</div><div>R{i}c</div></td><td style="vertical-align:top"><div>R{i}d</div><div>R{i}e</div></td></tr>"#))
        .collect();
    let html = format!(
        "<html><head><style>@page{{size:300px 200px;margin:20px}} td{{padding:3px}}</style></head><body><table>{rows}</table></body></html>"
    );
    let texts = page_texts(&rendered(&html, &json!({"default_fonts": true})));
    assert!(texts.len() >= 2, "{texts:?}");
    let mut seen = 0;
    for (n, t) in texts.iter().enumerate() {
        for i in 1..=12 {
            let parts: Vec<bool> = ["a", "b", "c", "d", "e"]
                .iter()
                .map(|s| t.contains(&format!("R{i}{s}")))
                .collect();
            assert!(
                parts.iter().all(|&p| p == parts[0]),
                "row {i} is split on page {}: {texts:?}",
                n + 1
            );
            seen += parts[0] as usize;
        }
    }
    assert_eq!(seen, 12, "{texts:?}");
}

/// A row taller than a whole page is still cut: nothing is lost and it terminates.
#[test]
fn a_row_taller_than_a_page_still_splits_and_keeps_all_its_content() {
    let lines: String = (1..=40).map(|i| format!("<div>Line{i}</div>")).collect();
    let html = format!(
        "<html><head><style>@page{{size:300px 150px;margin:20px}}</style></head><body><table><tr><td>{lines}</td></tr><tr><td>After</td></tr></table></body></html>"
    );
    let texts = page_texts(&rendered(&html, &json!({"default_fonts": true})));
    assert!(texts.len() >= 3, "{texts:?}");
    let all = texts.join(" ");
    for i in 1..=40 {
        assert!(all.contains(&format!("Line{i}")), "Line{i} lost: {texts:?}");
    }
    assert!(all.contains("After"));
}

// ---- default_margin: the margin of a document that sets none ----

/// First text run of a one-line page: (x, baseline from the top) in pt.
fn first_run_origin(page_css: &str, opts: &serde_json::Value) -> (f32, f32) {
    let html = format!(
        "<!DOCTYPE html><html><head><meta charset=\"utf-8\"><style>{page_css} body {{ margin: 0 }} p {{ margin: 0 }}</style></head><body><p>Linha</p></body></html>"
    );
    let r = text_runs(&rendered(&html, opts));
    (r[0].x, r[0].baseline_from_top)
}

fn with(key: &str, value: &str) -> serde_json::Value {
    let mut o = base_options();
    o[key] = json!(value);
    o
}

const MM_20: f32 = 56.693;
const MM_12: f32 = 34.016;

#[test]
fn default_margin_applies_when_the_document_sets_no_page_margin_and_omitted_keeps_20mm() {
    let (x, y) = first_run_origin("", &with("default_margin", "12mm"));
    let (x20, y20) = first_run_origin("", &base_options());
    assert!((x - MM_12).abs() < 0.1, "left edge at 12 mm, got {x}");
    assert!(
        (x20 - MM_20).abs() < 0.1,
        "omitted: fulgur's 20 mm, got {x20}"
    );
    assert!(
        (y20 - y - (MM_20 - MM_12)).abs() < 0.1,
        "top margin too: {y20} vs {y}"
    );
}

#[test]
fn default_margin_takes_the_same_syntax_as_margin() {
    let (x, y) = first_run_origin("", &with("default_margin", "10mm 30mm"));
    let (_, y10) = first_run_origin("", &with("default_margin", "10mm"));
    assert!((x - 30.0 * 72.0 / 25.4).abs() < 0.1, "left 30 mm, got {x}");
    assert!((y - y10).abs() < 0.1, "top 10 mm in both");
}

#[test]
fn an_author_page_margin_wins_over_default_margin() {
    let (x, _) = first_run_origin("@page { margin: 15mm }", &with("default_margin", "12mm"));
    assert!((x - 15.0 * 72.0 / 25.4).abs() < 0.1, "got {x}");
}

#[test]
fn default_margin_fills_the_sides_an_author_page_rule_leaves_unset() {
    // dompdf: its user-agent `@page { margin: 1.2cm }` stays under `@page { margin-top: 30mm }`.
    let (x, y) = first_run_origin(
        "@page { margin-top: 30mm }",
        &with("default_margin", "12mm"),
    );
    let (_, y12) = first_run_origin("", &with("default_margin", "12mm"));
    assert!(
        (x - MM_12).abs() < 0.1,
        "left side from default_margin, got {x}"
    );
    assert!(
        (y - y12 - (30.0 - 12.0) * 72.0 / 25.4).abs() < 0.1,
        "top side from the author rule: {y} vs {y12}"
    );
    // The same, the other way round: an author left margin leaves the top at the default.
    let (x, y) = first_run_origin(
        "@page { margin-left: 25mm }",
        &with("default_margin", "12mm"),
    );
    assert!((x - 25.0 * 72.0 / 25.4).abs() < 0.1, "got {x}");
    assert!(
        (y - y12).abs() < 0.1,
        "top from default_margin: {y} vs {y12}"
    );
}

#[test]
fn the_margin_option_wins_over_default_margin_and_the_page_rule() {
    let mut o = with("default_margin", "12mm");
    o["margin"] = json!("25mm");
    let want = 25.0 * 72.0 / 25.4;
    let (x, _) = first_run_origin("", &o);
    assert!((x - want).abs() < 0.1, "no @page: got {x}");
    let (x, _) = first_run_origin("@page { margin: 15mm }", &o);
    assert!((x - want).abs() < 0.1, "with @page: got {x}");
}

// ---- box_sizing: dompdf also gives the body no margin, like dompdf's stylesheet ----

fn body_origin(style: &str, box_sizing: &str) -> f32 {
    let html = format!(
        "<!DOCTYPE html><html><head><meta charset=\"utf-8\"><style>{style} p {{ margin: 0 }}</style></head><body><p>Linha</p></body></html>"
    );
    let mut o = with("default_margin", "1.2cm");
    o["box_sizing"] = json!(box_sizing);
    text_runs(&rendered(&html, &o))[0].x
}

#[test]
fn box_sizing_dompdf_has_no_body_margin_and_an_author_body_margin_wins() {
    let x = body_origin("", "dompdf");
    assert!((x - MM_12).abs() < 0.1, "text at the page margin, got {x}");
    let x = body_origin("body { margin: 20px }", "dompdf");
    assert!(
        (x - MM_12 - 15.0).abs() < 0.1,
        "author body margin (20px = 15pt) wins, got {x}"
    );
}

#[test]
fn box_sizing_css_keeps_the_8px_body_margin() {
    let x = body_origin("", "css");
    assert!((x - MM_12 - 6.0).abs() < 0.1, "8px = 6pt, got {x}");
}
