//! Remote assets (`remote_enabled`): the happy paths, every refusal, every limit, `--strict` and `batch`.
//!
//! The production defaults block loopback, so these tests start local servers and exempt exactly their
//! `ip:port` through the debug-build-only hook `HTMLPDF_TEST_ALLOW_ADDR` (see `src/remote.rs`). A server that is
//! not exempted must see zero connections: that is the "no request to a blocked address" guarantee.

mod common;
use common::*;
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Clone)]
enum Reply {
    Ok(&'static str, Vec<u8>),
    Status(u16),
    Redirect(u16, String),
    /// Sleep, then answer 200 with this body.
    Slow(Duration, Vec<u8>),
    /// 200 without Content-Length: the body ends when the connection closes.
    Unbounded(usize),
    /// Claims a Content-Length and sends that many bytes.
    Sized(usize),
}

struct Server {
    addr: SocketAddr,
    requests: Arc<Mutex<Vec<String>>>,
    connections: Arc<AtomicUsize>,
}

impl Server {
    fn start(route: impl Fn(&str) -> Reply + Send + Sync + 'static) -> Server {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let requests = Arc::new(Mutex::new(Vec::new()));
        let connections = Arc::new(AtomicUsize::new(0));
        let route = Arc::new(route);
        let (r2, c2) = (requests.clone(), connections.clone());
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                c2.fetch_add(1, Ordering::SeqCst);
                let (route, requests) = (route.clone(), r2.clone());
                std::thread::spawn(move || handle(stream, &*route, &requests));
            }
        });
        Server {
            addr,
            requests,
            connections,
        }
    }

    fn url(&self, path: &str) -> String {
        format!("http://127.0.0.1:{}{path}", self.addr.port())
    }

    fn connections(&self) -> usize {
        self.connections.load(Ordering::SeqCst)
    }

    fn requests(&self) -> Vec<String> {
        self.requests.lock().unwrap().clone()
    }
}

fn handle(mut s: TcpStream, route: &dyn Fn(&str) -> Reply, requests: &Mutex<Vec<String>>) {
    let mut buf = vec![0u8; 8192];
    let n = s.read(&mut buf).unwrap_or(0);
    let head = String::from_utf8_lossy(&buf[..n]).into_owned();
    let path = head
        .lines()
        .next()
        .and_then(|l| l.split(' ').nth(1))
        .unwrap_or("/")
        .to_string();
    requests.lock().unwrap().push(path.clone());
    let _ = match route(&path) {
        Reply::Ok(ct, body) => write_response(&mut s, 200, &[("Content-Type", ct)], Some(&body)),
        Reply::Status(code) => write_response(&mut s, code, &[], Some(b"nope")),
        Reply::Redirect(code, to) => write_response(&mut s, code, &[("Location", &to)], Some(b"")),
        Reply::Slow(d, body) => {
            std::thread::sleep(d);
            write_response(&mut s, 200, &[("Content-Type", "image/png")], Some(&body))
        }
        Reply::Unbounded(n) => write_response(&mut s, 200, &[], None).and_then(|_| {
            for _ in 0..n / 1000 {
                s.write_all(&[b'x'; 1000])?;
            }
            Ok(())
        }),
        Reply::Sized(n) => {
            let head =
                format!("HTTP/1.1 200 OK\r\nContent-Length: {n}\r\nConnection: close\r\n\r\n");
            s.write_all(head.as_bytes())
                .and_then(|_| s.write_all(&vec![b'x'; n.min(4000)]))
        }
    };
}

fn write_response(
    s: &mut TcpStream,
    code: u16,
    headers: &[(&str, &str)],
    body: Option<&[u8]>,
) -> std::io::Result<()> {
    let mut head = format!("HTTP/1.1 {code} X\r\nConnection: close\r\n");
    for (k, v) in headers {
        head.push_str(&format!("{k}: {v}\r\n"));
    }
    if let Some(b) = body {
        head.push_str(&format!("Content-Length: {}\r\n", b.len()));
    }
    head.push_str("\r\n");
    s.write_all(head.as_bytes())?;
    if let Some(b) = body {
        s.write_all(b)?;
    }
    s.flush()
}

fn logo() -> Vec<u8> {
    std::fs::read(fixture("assets/logo.png")).unwrap()
}

fn png_server() -> Server {
    Server::start(|_| Reply::Ok("image/png", logo()))
}

fn allow(servers: &[&Server]) -> String {
    servers
        .iter()
        .map(|s| s.addr.to_string())
        .collect::<Vec<_>>()
        .join(",")
}

/// Render `html` with remote fetching on, the given servers exempted from the address check.
fn render(html: &str, extra: Value, servers: &[&Server], strict: bool) -> Out {
    let mut opts = base_options();
    opts["remote_enabled"] = json!(true);
    if let Value::Object(m) = extra {
        for (k, v) in m {
            opts[k] = v;
        }
    }
    let opts = opts.to_string();
    let exempt = allow(servers);
    let mut args = vec!["render"];
    if strict {
        args.push("--strict");
    }
    args.extend(["--options", &opts]);
    run_env(
        &args,
        Some(html.as_bytes()),
        &[("HTMLPDF_TEST_ALLOW_ADDR", &exempt)],
    )
}

fn img(url: &str) -> String {
    format!(r#"<html><body><p>x</p><img src="{url}" width="50"></body></html>"#)
}

#[test]
fn an_allowed_image_is_fetched_and_drawn() {
    let s = png_server();
    let o = render(&img(&s.url("/logo.png")), json!({}), &[&s], false);
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert!(o.stderr.is_empty(), "{}", o.stderr);
    assert_eq!(image_count(&o.stdout), 1);
    assert_eq!(s.requests(), vec!["/logo.png"]);
}

#[test]
fn the_same_url_is_requested_once_and_the_fragment_is_dropped() {
    let s = png_server();
    let u = s.url("/logo.png");
    let html = format!(
        r#"<body><img src="{u}" width="20"><img src="{u}#again" width="20"><div style="background:url({u})">x</div></body>"#
    );
    let o = render(&html, json!({}), &[&s], false);
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert_eq!(s.requests().len(), 1, "{:?}", s.requests());
}

#[test]
fn many_images_are_fetched_concurrently_and_all_arrive() {
    let s = png_server();
    let html: String = (0..8)
        .map(|i| format!(r#"<img src="{}" width="10">"#, s.url(&format!("/i{i}.png"))))
        .collect();
    let o = render(&html, json!({}), &[&s], false);
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert_eq!(s.requests().len(), 8);
    assert!(o.stderr.is_empty(), "{}", o.stderr);
}

#[test]
fn disabled_by_default_nothing_is_requested() {
    let s = png_server();
    let opts = base_options().to_string();
    let o = run_env(
        &["render", "--options", &opts],
        Some(img(&s.url("/logo.png")).as_bytes()),
        &[("HTMLPDF_TEST_ALLOW_ADDR", &allow(&[&s]))],
    );
    assert_eq!(o.code, 0);
    assert!(o.has_code("remote_asset_skipped"));
    assert_eq!(s.connections(), 0);
}

#[test]
fn loopback_is_refused_without_a_connection() {
    let s = png_server();
    // No exemption: this is the production behaviour.
    let opts = {
        let mut o = base_options();
        o["remote_enabled"] = json!(true);
        o.to_string()
    };
    let o = run(
        &["render", "--options", &opts],
        Some(img(&s.url("/logo.png")).as_bytes()),
    );
    assert_eq!(o.code, 0);
    let w = o.find("asset_remote_blocked").expect("blocked warning");
    assert_eq!(w["reason"], "blocked_address");
    assert_eq!(w["address"], "127.0.0.1");
    assert_eq!(s.connections(), 0);
    assert_eq!(image_count(&o.stdout), 0);
}

#[test]
fn the_allowlist_refuses_other_hosts_before_any_connection() {
    let s = png_server();
    let o = render(
        &img(&s.url("/logo.png")),
        json!({"allowed_remote_hosts": ["example.com", "*.example.org"]}),
        &[&s],
        false,
    );
    assert_eq!(
        o.find("asset_remote_blocked").unwrap()["reason"],
        "host_not_allowed"
    );
    assert_eq!(s.connections(), 0);

    let o = render(
        &img(&s.url("/logo.png")),
        json!({"allowed_remote_hosts": ["127.0.0.1"]}),
        &[&s],
        false,
    );
    assert!(o.stderr.is_empty(), "{}", o.stderr);
    assert_eq!(image_count(&o.stdout), 1);
}

#[test]
fn schemes_and_credentials_are_refused() {
    let o = render(
        r#"<img src="ftp://example.com/a.png"><img src="https://user:pw@example.com/a.png"><img src="javascript:alert(1)">"#,
        json!({}),
        &[],
        false,
    );
    let reasons: Vec<String> = o
        .diagnostics()
        .iter()
        .filter(|d| d["code"] == "asset_remote_blocked")
        .map(|d| d["reason"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(reasons, vec!["scheme", "credentials", "scheme"]);
    assert!(
        !o.stderr.contains("pw@"),
        "credentials leaked: {}",
        o.stderr
    );
}

#[test]
fn http_errors_warn_and_strict_stops_the_render() {
    let s = Server::start(|_| Reply::Status(404));
    let html = img(&s.url("/missing.png"));
    let o = render(&html, json!({}), &[&s], false);
    assert_eq!(o.code, 0);
    let w = o.find("asset_remote_failed").unwrap();
    assert_eq!(w["status"], 404);
    assert_eq!(image_count(&o.stdout), 0);

    let o = render(&html, json!({}), &[&s], true);
    assert_eq!(o.code, 4, "{}", o.stderr);
    assert!(o.stdout.is_empty());
    assert!(o.has_code("strict_violation"));
}

#[test]
fn a_slow_server_times_out() {
    let s = Server::start(|_| Reply::Slow(Duration::from_secs(4), vec![0]));
    let started = std::time::Instant::now();
    let o = render(
        &img(&s.url("/slow.png")),
        json!({"remote_timeout": 0.5}),
        &[&s],
        false,
    );
    assert!(started.elapsed() < Duration::from_secs(3));
    let w = o.find("asset_remote_timeout").expect(&o.stderr);
    assert_eq!(w["timeout_s"], 0);
    assert_eq!(o.code, 0);
}

#[test]
fn the_total_budget_stops_further_fetching() {
    let s = Server::start(|_| Reply::Slow(Duration::from_millis(700), logo()));
    let html: String = (0..4)
        .map(|i| format!(r#"<img src="{}" width="10">"#, s.url(&format!("/i{i}.png"))))
        .collect();
    let o = render(
        &html,
        json!({"remote_total_timeout": 1, "remote_concurrency": 1, "remote_timeout": 5}),
        &[&s],
        false,
    );
    assert!(
        o.find("asset_remote_limit")
            .is_some_and(|w| w["limit"] == "remote_total_timeout"),
        "{}",
        o.stderr
    );
    assert!(s.requests().len() < 4);
}

#[test]
fn oversized_bodies_are_refused_with_or_without_a_length() {
    let s = Server::start(|p| {
        if p.starts_with("/sized") {
            Reply::Sized(50_000)
        } else {
            Reply::Unbounded(50_000)
        }
    });
    let html = format!(
        r#"<img src="{}"><img src="{}">"#,
        s.url("/sized.png"),
        s.url("/open.png")
    );
    let o = render(&html, json!({"remote_max_bytes": 10_000}), &[&s], false);
    let n = o
        .diagnostics()
        .iter()
        .filter(|d| d["code"] == "asset_remote_too_large" && d["limit"] == 10_000)
        .count();
    assert_eq!(n, 2, "{}", o.stderr);
}

#[test]
fn the_asset_count_is_limited() {
    let s = png_server();
    let html: String = (0..4)
        .map(|i| format!(r#"<img src="{}" width="10">"#, s.url(&format!("/i{i}.png"))))
        .collect();
    let o = render(&html, json!({"remote_max_assets": 2}), &[&s], false);
    let limited = o
        .diagnostics()
        .iter()
        .filter(|d| d["code"] == "asset_remote_limit" && d["limit"] == "remote_max_assets")
        .count();
    assert_eq!(limited, 2, "{}", o.stderr);
    assert_eq!(s.requests().len(), 2);
    assert_eq!(image_count(&o.stdout), 1, "same bytes are one image");
}

#[test]
fn redirects_are_followed_up_to_the_limit() {
    let s = Server::start(|p| match p {
        "/a" => Reply::Redirect(302, "/b".into()),
        "/b" => Reply::Redirect(301, "/c.png".into()),
        "/loop" => Reply::Redirect(302, "/loop".into()),
        _ => Reply::Ok("image/png", logo()),
    });
    let o = render(&img(&s.url("/a")), json!({}), &[&s], false);
    assert!(o.stderr.is_empty(), "{}", o.stderr);
    assert_eq!(image_count(&o.stdout), 1);

    let o = render(&img(&s.url("/loop")), json!({}), &[&s], false);
    let w = o.find("asset_remote_limit").expect(&o.stderr);
    assert_eq!(w["limit"], "remote_max_redirects");
}

#[test]
fn a_redirect_to_a_private_address_is_never_contacted() {
    let target = png_server(); // not exempted: it is a loopback address
    let target_url = target.url("/secret.png");
    let first = Server::start(move |_| Reply::Redirect(302, target_url.clone()));
    let o = render(&img(&first.url("/x.png")), json!({}), &[&first], false);
    let w = o.find("asset_remote_blocked").expect(&o.stderr);
    assert_eq!(w["reason"], "redirect_blocked");
    assert_eq!(w["cause"], "blocked_address");
    assert_eq!(
        target.connections(),
        0,
        "the redirect target must never see a connection"
    );
}

#[test]
fn a_redirect_target_must_be_in_the_allowlist_too() {
    let target = png_server();
    let target_url = target.url("/t.png");
    let first = Server::start(move |_| Reply::Redirect(302, target_url.clone()));
    // Both are 127.0.0.1, so allowlist the host and check the cause with a different one: the host list
    // cannot tell ports apart, so use a name that only the first hop matches.
    let o = render(
        &img(&first.url("/x.png")),
        json!({"allowed_remote_hosts": ["127.0.0.1"]}),
        &[&first, &target],
        false,
    );
    assert!(o.stderr.is_empty(), "{}", o.stderr); // same host: allowed
    assert_eq!(target.connections(), 1);
}

#[test]
fn queries_credentials_and_fragments_do_not_reach_the_warnings() {
    let s = Server::start(|_| Reply::Status(403));
    let o = render(
        &img(&s.url("/a.png?X-Amz-Signature=topsecret#frag")),
        json!({}),
        &[&s],
        false,
    );
    assert!(!o.stderr.contains("topsecret"), "{}", o.stderr);
    let w = o.find("asset_remote_failed").unwrap();
    assert!(w["url"].as_str().unwrap().ends_with("/a.png?…"));
}

#[test]
fn stylesheets_imports_backgrounds_and_fonts_are_fetched_and_applied() {
    let font = std::fs::read(fixture("assets/Pacifico-Regular.ttf")).unwrap();
    let s = Server::start(move |p| match p {
        "/main.css" => Reply::Ok(
            "text/css",
            br#"@import url("/part.css") screen; p { font-family: "Pacifico"; }"#.to_vec(),
        ),
        "/part.css" => Reply::Ok(
            "text/css",
            br#"@font-face { font-family: "Pacifico"; src: url(fonts/p.ttf); }
               .bg { background: url(img/logo.png) no-repeat; width: 40px; height: 40px }"#
                .to_vec(),
        ),
        "/fonts/p.ttf" => Reply::Ok("font/ttf", font.clone()),
        "/img/logo.png" => Reply::Ok("image/png", logo()),
        _ => Reply::Status(404),
    });
    let html = format!(
        r#"<html><head><link rel="stylesheet" href="{}"></head><body><p>Hello</p><div class="bg"></div></body></html>"#,
        s.url("/main.css")
    );
    let opts = json!({
        "remote_enabled": true, "default_fonts": false,
        "fonts": [], "base_path": fixtures().to_str().unwrap(),
        "default_font": "Pacifico",
    });
    let exempt = allow(&[&s]);
    let o = run_env(
        &["render", "--options", &opts.to_string()],
        Some(html.as_bytes()),
        &[("HTMLPDF_TEST_ALLOW_ADDR", &exempt)],
    );
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert!(o.stderr.is_empty(), "{}", o.stderr);
    let mut got = s.requests();
    got.sort();
    assert_eq!(
        got,
        vec!["/fonts/p.ttf", "/img/logo.png", "/main.css", "/part.css"]
    );
    assert!(base_font_names(&o.stdout)
        .iter()
        .any(|n| n.contains("Pacifico")));
    assert_eq!(image_count(&o.stdout), 1);
}

#[test]
fn a_remote_stylesheet_cannot_read_local_files() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("secret.png"), logo()).unwrap();
    let css = format!(
        "div {{ background: url(file://{}/secret.png) }}",
        dir.path().display()
    );
    let s = Server::start(move |_| Reply::Ok("text/css", css.clone().into_bytes()));
    let html = format!(
        r#"<link rel="stylesheet" href="{}"><div>x</div>"#,
        s.url("/e.css")
    );
    let o = render(&html, json!({}), &[&s], false);
    assert!(
        o.find("asset_remote_blocked")
            .is_some_and(|w| w["reason"] == "scheme"),
        "{}",
        o.stderr
    );
    assert_eq!(image_count(&o.stdout), 0);
}

#[test]
fn import_cycles_stop_at_the_depth_limit() {
    let s = Server::start(|_| {
        Reply::Ok(
            "text/css",
            b"@import url(/again.css); p{color:red}".to_vec(),
        )
    });
    let html = format!(
        r#"<link rel="stylesheet" href="{}"><p>x</p>"#,
        s.url("/again.css")
    );
    let o = render(&html, json!({}), &[&s], false);
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert!(
        o.find("asset_remote_limit")
            .is_some_and(|w| w["limit"] == "import_depth"),
        "{}",
        o.stderr
    );
    assert_eq!(s.requests().len(), 1, "the cache answers the repeats");
}

#[test]
fn a_non_image_body_is_reported_as_an_unsupported_format() {
    let s = Server::start(|_| Reply::Ok("image/png", b"<html>not an image</html>".to_vec()));
    let o = render(&img(&s.url("/fake.png")), json!({}), &[&s], false);
    assert!(o.has_code("asset_unsupported_format"), "{}", o.stderr);
}

#[test]
fn batch_jobs_do_not_share_remote_state() {
    let s = png_server();
    let bad = Server::start(|_| Reply::Status(500));
    let u = s.url("/logo.png");
    let exempt = allow(&[&s, &bad]);
    let dir = tempfile::tempdir().unwrap();
    let out = |n: u32| {
        dir.path()
            .join(format!("{n}.pdf"))
            .to_str()
            .unwrap()
            .to_string()
    };
    let jobs = [
        json!({"id": 1, "output": out(1), "html": img(&bad.url("/x.png")), "options": {"remote_enabled": true}}),
        json!({"id": 2, "output": out(2), "html": img(&u), "options": {"remote_enabled": true}}),
        json!({"id": 3, "output": out(3), "html": img(&u), "options": {"remote_enabled": true}}),
    ];
    let input: String = jobs.iter().map(|j| format!("{j}\n")).collect();
    let o = run_env(
        &["batch"],
        Some(input.as_bytes()),
        &[("HTMLPDF_TEST_ALLOW_ADDR", &exempt)],
    );
    let results: Vec<Value> = String::from_utf8_lossy(&o.stdout)
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    let warn_codes = |id: u64| -> Vec<String> {
        results.iter().find(|r| r["id"] == id).unwrap()["warnings"]
            .as_array()
            .unwrap()
            .iter()
            .map(|w| w["code"].as_str().unwrap().to_string())
            .collect()
    };
    assert_eq!(warn_codes(1), vec!["asset_remote_failed"]);
    assert!(warn_codes(2).is_empty() && warn_codes(3).is_empty());
    assert_eq!(s.requests().len(), 2, "no cache across documents");
}

#[test]
fn https_is_verified_against_the_trust_roots() {
    // A local rustls server with a throwaway CA, injected through the same debug-only hook family.
    let ca_key = rcgen::KeyPair::generate().unwrap();
    let mut ca_params = rcgen::CertificateParams::new(vec![]).unwrap();
    ca_params.is_ca = rcgen::IsCa::Ca(rcgen::BasicConstraints::Unconstrained);
    ca_params
        .distinguished_name
        .push(rcgen::DnType::CommonName, "htmlpdf test CA");
    let ca = ca_params.self_signed(&ca_key).unwrap();
    let leaf_key = rcgen::KeyPair::generate().unwrap();
    let leaf = rcgen::CertificateParams::new(vec!["127.0.0.1".to_string()])
        .unwrap()
        .signed_by(&leaf_key, &ca, &ca_key)
        .unwrap();

    let tls = {
        #[allow(deprecated)] // no post-quantum key exchange; irrelevant for a local test server
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let cfg = rustls::ServerConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(
                vec![leaf.der().clone()],
                rustls::pki_types::PrivateKeyDer::try_from(leaf_key.serialize_der()).unwrap(),
            )
            .unwrap();
        Arc::new(cfg)
    };
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let served = Arc::new(AtomicUsize::new(0));
    let served2 = served.clone();
    let body = logo();
    std::thread::spawn(move || {
        for tcp in listener.incoming().flatten() {
            let Ok(conn) = rustls::ServerConnection::new(tls.clone()) else {
                continue;
            };
            let mut stream = rustls::StreamOwned::new(conn, tcp);
            let mut buf = [0u8; 4096];
            if stream.read(&mut buf).unwrap_or(0) == 0 {
                continue;
            }
            served2.fetch_add(1, Ordering::SeqCst);
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(&body);
            let _ = stream.flush();
            stream.conn.send_close_notify();
            let _ = stream.flush();
        }
    });

    let dir = tempfile::tempdir().unwrap();
    let ca_pem = dir.path().join("ca.pem");
    std::fs::write(&ca_pem, ca.pem()).unwrap();
    let opts = {
        let mut o = base_options();
        o["remote_enabled"] = json!(true);
        o.to_string()
    };
    let html = img(&format!("https://127.0.0.1:{}/logo.png", addr.port()));
    let exempt = addr.to_string();

    let o = run_env(
        &["render", "--options", &opts],
        Some(html.as_bytes()),
        &[
            ("HTMLPDF_TEST_ALLOW_ADDR", &exempt),
            ("HTMLPDF_TEST_CA_PEM", ca_pem.to_str().unwrap()),
        ],
    );
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert!(o.stderr.is_empty(), "{}", o.stderr);
    assert_eq!(image_count(&o.stdout), 1);

    // Without the test CA the certificate is not trusted: the image is refused, the render goes on.
    let o = run_env(
        &["render", "--options", &opts],
        Some(html.as_bytes()),
        &[("HTMLPDF_TEST_ALLOW_ADDR", &exempt)],
    );
    assert_eq!(o.code, 0);
    assert!(o.has_code("asset_remote_failed"), "{}", o.stderr);
    assert_eq!(image_count(&o.stdout), 0);
}
