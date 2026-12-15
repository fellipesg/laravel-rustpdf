//! Optional fetching of remote assets (`remote_enabled`).
//!
//! The engine never touches the network: [`crate::assets`] asks a [`Fetcher`] for the bytes of every
//! `http(s)` URL it finds, and registers them exactly like local files. Everything here is about
//! doing that safely:
//!
//! 1. the URL is parsed with the WHATWG `url` crate (which normalises `0x7f.1`, `2130706433`, IDNA, ...),
//!    must be `http` or `https` and must not carry credentials;
//! 2. the host must match the allowlist (when one is configured);
//! 3. the host is resolved once and **every** address must be public ([`blocked_ip`]); a single private
//!    address refuses the whole host;
//! 4. the connection goes to the vetted socket address itself (the HTTP client is handed a fixed resolver),
//!    so a DNS answer that changes between "check" and "connect" cannot redirect the request;
//! 5. redirects are followed here, one hop at a time, repeating steps 1 to 4 on every target.
//!
//! Limits (time, bytes, count, redirects) turn into warnings; the render always goes on without the asset.

use serde_json::json;
use std::collections::HashMap;
use std::io::Read;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, ToSocketAddrs};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use url::{Host, Url};

use crate::errors;

/// Hard ceiling on the bytes downloaded for one document (not an option).
const MAX_TOTAL_BYTES: u64 = 64 * 1024 * 1024;
/// Hard ceiling on nested `@import` levels.
pub const MAX_IMPORT_DEPTH: u8 = 3;

/// The user-facing settings; defaults are what `remote_enabled: true` alone gets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteConfig {
    pub enabled: bool,
    /// Normalised allowlist entries (lowercase punycode; `*.example.com` for subdomains). Empty = any public host.
    pub allowed_hosts: Vec<String>,
    /// Seconds per asset, redirects included.
    pub timeout: Duration,
    /// Seconds for all remote fetching of one document.
    pub total_timeout: Duration,
    /// Bytes per asset.
    pub max_bytes: u64,
    /// Distinct URLs fetched or attempted per document.
    pub max_assets: usize,
    pub max_redirects: u32,
    pub concurrency: usize,
}

impl Default for RemoteConfig {
    fn default() -> Self {
        RemoteConfig {
            enabled: false,
            allowed_hosts: Vec::new(),
            timeout: Duration::from_secs(10),
            total_timeout: Duration::from_secs(30),
            max_bytes: 10 * 1024 * 1024,
            max_assets: 50,
            max_redirects: 3,
            concurrency: 4,
        }
    }
}

/// Normalise one `allowed_remote_hosts` entry: trimmed, lowercase, punycode, optional `*.` prefix.
pub fn normalize_allowed_host(entry: &str) -> Result<String, String> {
    let e = entry.trim().to_lowercase();
    let (prefix, host) = match e.strip_prefix("*.") {
        Some(rest) => ("*.", rest),
        None => ("", e.as_str()),
    };
    let host = host.trim_end_matches('.');
    if host.is_empty() || host.contains(['/', ':', '@', '*', ' ', '?', '#']) {
        return Err(format!("`{entry}` is not a host name (use `example.com` or `*.example.com`, without scheme or port)"));
    }
    match Url::parse(&format!("http://{host}/"))
        .ok()
        .and_then(|u| u.host_str().map(str::to_string))
    {
        Some(h) => Ok(format!("{prefix}{h}")),
        None => Err(format!("`{entry}` is not a valid host name")),
    }
}

fn host_allowed(allowed: &[String], host: &str) -> bool {
    if allowed.is_empty() {
        return true;
    }
    let host = host.trim_end_matches('.');
    allowed.iter().any(|entry| match entry.strip_prefix("*.") {
        Some(apex) => {
            host.len() > apex.len() + 1
                && host.ends_with(apex)
                && host.as_bytes()[host.len() - apex.len() - 1] == b'.'
        }
        None => entry == host,
    })
}

// ---------------------------------------------------------------------------------------------
// Address vetting
// ---------------------------------------------------------------------------------------------

/// IPv4 ranges that are never fetched: `(network, prefix length)`.
const V4_BLOCKED: &[([u8; 4], u8)] = &[
    ([0, 0, 0, 0], 8),       // "this" network
    ([10, 0, 0, 0], 8),      // private
    ([100, 64, 0, 0], 10),   // carrier-grade NAT
    ([127, 0, 0, 0], 8),     // loopback
    ([169, 254, 0, 0], 16),  // link-local, including the cloud metadata address
    ([172, 16, 0, 0], 12),   // private
    ([192, 0, 0, 0], 24),    // IETF protocol assignments
    ([192, 0, 2, 0], 24),    // documentation
    ([192, 168, 0, 0], 16),  // private
    ([198, 18, 0, 0], 15),   // benchmarking
    ([198, 51, 100, 0], 24), // documentation
    ([203, 0, 113, 0], 24),  // documentation
    ([224, 0, 0, 0], 4),     // multicast
    ([240, 0, 0, 0], 4),     // reserved, including the broadcast address
];

fn v4_blocked(ip: Ipv4Addr) -> bool {
    let n = u32::from(ip);
    V4_BLOCKED.iter().any(|&(net, prefix)| {
        let mask = u32::MAX << (32 - u32::from(prefix));
        (n & mask) == (u32::from(Ipv4Addr::from(net)) & mask)
    })
}

fn v6_blocked(ip: Ipv6Addr) -> bool {
    if let Some(v4) = ip.to_ipv4_mapped() {
        return v4_blocked(v4);
    }
    let s = ip.segments();
    // Only global unicast (2000::/3) is ever fetched. That already excludes `::`, `::1`, IPv4-compatible
    // addresses, NAT64 (64:ff9b::/96, 64:ff9b:1::/48), discard (100::/64), ULA (fc00::/7), link-local
    // (fe80::/10) and multicast (ff00::/8).
    if s[0] & 0xe000 != 0x2000 {
        return true;
    }
    // 2001::/23: IETF protocol assignments (Teredo 2001::/32, benchmarking, ORCHID, ...); 2001:db8::/32 and
    // 3fff::/20: documentation.
    if (s[0] == 0x2001 && (s[1] < 0x0200 || s[1] == 0x0db8)) || (s[0] == 0x3fff && s[1] < 0x1000) {
        return true;
    }
    // 6to4 embeds an IPv4 address.
    if s[0] == 0x2002 {
        return v4_blocked(Ipv4Addr::new(
            (s[1] >> 8) as u8,
            s[1] as u8,
            (s[2] >> 8) as u8,
            s[2] as u8,
        ));
    }
    false
}

/// True when `ip` must never be contacted (loopback, private, link-local, reserved, ...).
pub fn blocked_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v) => v4_blocked(v),
        IpAddr::V6(v) => v6_blocked(v),
    }
}

// ---------------------------------------------------------------------------------------------
// DNS
// ---------------------------------------------------------------------------------------------

/// Name resolution, replaceable in tests.
pub trait Dns: Send + Sync {
    fn lookup(&self, host: &str, port: u16, timeout: Duration) -> std::io::Result<Vec<IpAddr>>;
}

/// `getaddrinfo` on a helper thread, because it has no timeout of its own.
pub struct SystemDns;

impl Dns for SystemDns {
    fn lookup(&self, host: &str, port: u16, timeout: Duration) -> std::io::Result<Vec<IpAddr>> {
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        let name = host.to_string();
        std::thread::spawn(move || {
            let _ = tx.send(
                (name.as_str(), port)
                    .to_socket_addrs()
                    .map(|it| it.map(|a| a.ip()).collect::<Vec<_>>()),
            );
        });
        match rx.recv_timeout(timeout) {
            Ok(r) => r,
            Err(_) => Err(std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                "name resolution timed out",
            )),
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Failures and their diagnostics
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// `reason`: scheme / credentials / host_not_allowed / blocked_address / redirect_blocked / downgrade.
    Blocked {
        reason: &'static str,
        cause: Option<&'static str>,
        address: Option<String>,
        target: Option<String>,
    },
    Failed {
        status: Option<u16>,
        error: Option<String>,
    },
    Timeout(u64),
    TooLarge(u64),
    /// The name of the limit: remote_max_assets, remote_total_timeout, remote_max_redirects, total_bytes.
    Limit(&'static str),
}

fn blocked(reason: &'static str) -> Failure {
    Failure::Blocked {
        reason,
        cause: None,
        address: None,
        target: None,
    }
}

fn failed(error: impl Into<String>) -> Failure {
    Failure::Failed {
        status: None,
        error: Some(error.into()),
    }
}

/// `scheme://host[:port]/path?…`: no credentials, no query string, no fragment (signed URLs carry secrets).
pub fn redact_url(raw: &str) -> String {
    let t = raw.trim();
    let shown = match Url::parse(t).or_else(|_| Url::parse(&format!("https:{t}"))) {
        Ok(mut u) => {
            let _ = u.set_username("");
            let _ = u.set_password(None);
            u.set_fragment(None);
            let had_query = u.query().is_some();
            u.set_query(None);
            let mut s = u.to_string();
            if had_query {
                s.push_str("?…");
            }
            s
        }
        Err(_) => t.split(['?', '#']).next().unwrap_or("").to_string(),
    };
    if shown.chars().count() > 200 {
        let head: String = shown.chars().take(200).collect();
        format!("{head}...")
    } else {
        shown
    }
}

pub fn report(url: &str, f: &Failure) {
    let shown = redact_url(url);
    let (code, message, extra) = match f {
        Failure::Blocked {
            reason,
            cause,
            address,
            target,
        } => {
            let why = match *reason {
                "scheme" => "only http and https URLs are fetched",
                "credentials" => "URLs with a user name or password are refused",
                "host_not_allowed" => "the host is not in allowed_remote_hosts",
                "blocked_address" => "the host resolves to a private, loopback or reserved address",
                "redirect_blocked" => "a redirect led to a refused target",
                "downgrade" => "a redirect from https to http is refused",
                _ => "refused",
            };
            let mut extra = json!({ "url": shown, "reason": reason });
            if let Some(c) = cause {
                extra["cause"] = json!(c);
            }
            if let Some(a) = address {
                extra["address"] = json!(a);
            }
            if let Some(t) = target {
                extra["target"] = json!(t);
            }
            (
                "asset_remote_blocked",
                format!("{shown}: not fetched, {why}"),
                extra,
            )
        }
        Failure::Failed { status, error } => {
            let mut extra = json!({ "url": shown });
            let detail = match (status, error) {
                (Some(s), _) => {
                    extra["status"] = json!(s);
                    format!("HTTP status {s}")
                }
                (None, Some(e)) => {
                    extra["error"] = json!(e);
                    e.clone()
                }
                _ => "failed".to_string(),
            };
            (
                "asset_remote_failed",
                format!("{shown}: could not be fetched: {detail}"),
                extra,
            )
        }
        Failure::Timeout(s) => (
            "asset_remote_timeout",
            format!("{shown}: no answer within {s}s (remote_timeout)"),
            json!({ "url": shown, "timeout_s": s }),
        ),
        Failure::TooLarge(limit) => (
            "asset_remote_too_large",
            format!("{shown}: larger than remote_max_bytes ({limit} bytes)"),
            json!({ "url": shown, "limit": limit }),
        ),
        Failure::Limit(name) => (
            "asset_remote_limit",
            format!("{shown}: not fetched, {name} reached"),
            json!({ "url": shown, "limit": name }),
        ),
    };
    errors::warn_with(code, &message, extra);
}

// ---------------------------------------------------------------------------------------------
// The fetcher
// ---------------------------------------------------------------------------------------------

/// A downloaded asset and the URL it finally came from (before any redirect: relative URLs inside a
/// stylesheet resolve against the URL the document asked for).
#[derive(Clone)]
pub struct Fetched {
    pub bytes: Arc<Vec<u8>>,
    pub url: Url,
}

#[derive(Default)]
struct State {
    cache: HashMap<String, Result<Fetched, ()>>,
    attempted: usize,
    total_bytes: u64,
}

/// Per-document fetcher: one cache, one asset counter, one time budget. Failures are cached too, so a URL
/// is requested (and reported) at most once.
pub struct Fetcher {
    cfg: RemoteConfig,
    dns: Arc<dyn Dns>,
    /// Test-only: exactly these `ip:port` pairs skip the address vetting (see [`test_exempt_addrs`]).
    exempt: Vec<SocketAddr>,
    tls: ureq::tls::TlsConfig,
    deadline: Instant,
    state: Mutex<State>,
}

impl Fetcher {
    pub fn new(cfg: RemoteConfig) -> Fetcher {
        Fetcher::with_parts(
            cfg,
            Arc::new(SystemDns),
            test_exempt_addrs(),
            test_extra_roots(),
        )
    }

    pub fn with_parts(
        cfg: RemoteConfig,
        dns: Arc<dyn Dns>,
        exempt: Vec<SocketAddr>,
        extra_roots: Vec<ureq::tls::Certificate<'static>>,
    ) -> Fetcher {
        // Deprecated only because it lacks post-quantum key exchange; the ring provider is the one we ship.
        #[allow(deprecated)]
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let mut tls = ureq::tls::TlsConfig::builder()
            .provider(ureq::tls::TlsProvider::Rustls)
            .unversioned_rustls_crypto_provider(provider);
        tls = if extra_roots.is_empty() {
            tls.root_certs(ureq::tls::RootCerts::WebPki)
        } else {
            tls.root_certs(ureq::tls::RootCerts::new_with_certs(&extra_roots))
        };
        let deadline = Instant::now() + cfg.total_timeout;
        Fetcher {
            cfg,
            dns,
            exempt,
            tls: tls.build(),
            deadline,
            state: Mutex::new(State::default()),
        }
    }

    /// Resolve `raw` (absolute, protocol-relative or, with `base`, relative) to a fetchable URL.
    fn resolve(raw: &str, base: Option<&Url>) -> Result<Url, Failure> {
        let t = raw.trim();
        let parsed = match base {
            Some(b) => b.join(t),
            None if t.starts_with("//") => Url::parse(&format!("https:{t}")),
            None => Url::parse(t),
        };
        let mut url = parsed.map_err(|_| failed("not a valid URL"))?;
        if !matches!(url.scheme(), "http" | "https") {
            return Err(blocked("scheme"));
        }
        if !url.username().is_empty() || url.password().is_some() {
            return Err(blocked("credentials"));
        }
        if url.host().is_none() {
            return Err(failed("URL has no host"));
        }
        url.set_fragment(None);
        Ok(url)
    }

    /// `raw` (relative to the stylesheet at `base`) as an absolute http(s) URL string, for rewriting CSS.
    pub fn absolutize_in(raw: &str, base: &Url) -> Result<String, Failure> {
        Fetcher::resolve(raw, Some(base)).map(|u| u.to_string())
    }

    /// Allowlist, then DNS, then the address table. Returns the addresses to connect to.
    fn vet(&self, url: &Url, timeout: Duration) -> Result<Vec<SocketAddr>, Failure> {
        let host = url.host().ok_or_else(|| failed("URL has no host"))?;
        let port = url.port_or_known_default().unwrap_or(80);
        let host_text = match &host {
            Host::Domain(d) => d.to_string(),
            Host::Ipv4(a) => a.to_string(),
            Host::Ipv6(a) => a.to_string(),
        };
        if !host_allowed(&self.cfg.allowed_hosts, &host_text) {
            return Err(blocked("host_not_allowed"));
        }
        let ips: Vec<IpAddr> = match host {
            Host::Ipv4(a) => vec![IpAddr::V4(a)],
            Host::Ipv6(a) => vec![IpAddr::V6(a)],
            Host::Domain(d) => match self.dns.lookup(d, port, timeout) {
                Ok(v) if !v.is_empty() => v,
                Ok(_) => return Err(failed("host not found")),
                Err(e) if e.kind() == std::io::ErrorKind::TimedOut => {
                    return Err(Failure::Timeout(self.cfg.timeout.as_secs()))
                }
                Err(e) => return Err(failed(format!("name resolution failed: {e}"))),
            },
        };
        let mut addrs = Vec::new();
        for ip in ips {
            let sa = SocketAddr::new(ip, port);
            if blocked_ip(ip) && !self.exempt.contains(&sa) {
                return Err(Failure::Blocked {
                    reason: "blocked_address",
                    cause: None,
                    address: Some(ip.to_string()),
                    target: None,
                });
            }
            if !addrs.contains(&sa) {
                addrs.push(sa);
            }
        }
        Ok(addrs)
    }

    fn agent(&self, addrs: Vec<SocketAddr>, timeout: Duration) -> ureq::Agent {
        let config = ureq::config::Config::builder()
            .http_status_as_error(false)
            .max_redirects(0)
            .proxy(None)
            .https_only(false)
            .user_agent(format!("htmlpdf/{}", env!("CARGO_PKG_VERSION")))
            .accept_encoding("identity")
            .timeout_global(Some(timeout))
            .tls_config(self.tls.clone())
            .build();
        ureq::Agent::with_parts(
            config,
            ureq::unversioned::transport::DefaultConnector::new(),
            FixedResolver(addrs),
        )
    }

    /// Download `start`, following redirects by hand. No cache, no counters except the byte total.
    fn download(&self, start: &Url) -> Result<Vec<u8>, Failure> {
        let request_deadline = Instant::now() + self.cfg.timeout;
        let mut url = start.clone();
        let mut hops = 0u32;
        loop {
            let left_total = self.deadline.saturating_duration_since(Instant::now());
            if left_total.is_zero() {
                return Err(Failure::Limit("remote_total_timeout"));
            }
            let timeout = request_deadline
                .saturating_duration_since(Instant::now())
                .min(left_total);
            if timeout.is_zero() {
                return Err(Failure::Timeout(self.cfg.timeout.as_secs()));
            }
            let addrs = self
                .vet(&url, timeout)
                .map_err(|f| redirect_context(f, hops, &url))?;
            let agent = self.agent(addrs, timeout);
            let mut resp = match agent.get(url.as_str()).call() {
                Ok(r) => r,
                Err(e) => return Err(self.map_error(e, left_total)),
            };
            let status = resp.status().as_u16();
            if matches!(status, 301 | 302 | 303 | 307 | 308) {
                let location = resp
                    .headers()
                    .get("location")
                    .and_then(|v| v.to_str().ok())
                    .map(str::to_string);
                let Some(location) = location else {
                    return Err(Failure::Failed {
                        status: Some(status),
                        error: None,
                    });
                };
                if hops >= self.cfg.max_redirects {
                    return Err(Failure::Limit("remote_max_redirects"));
                }
                hops += 1;
                let next = Fetcher::resolve(&location, Some(&url)).map_err(|f| {
                    let cause = match f {
                        Failure::Blocked { reason, .. } => Some(reason),
                        _ => None,
                    };
                    Failure::Blocked {
                        reason: "redirect_blocked",
                        cause,
                        address: None,
                        target: Some(redact_url(&location)),
                    }
                })?;
                if url.scheme() == "https" && next.scheme() == "http" {
                    return Err(Failure::Blocked {
                        reason: "downgrade",
                        cause: None,
                        address: None,
                        target: Some(redact_url(next.as_str())),
                    });
                }
                url = next;
                continue;
            }
            if !(200..300).contains(&status) {
                return Err(Failure::Failed {
                    status: Some(status),
                    error: None,
                });
            }
            let max = self.cfg.max_bytes;
            if resp.body().content_length().is_some_and(|n| n > max) {
                return Err(Failure::TooLarge(max));
            }
            let mut buf = Vec::new();
            if let Err(e) = resp
                .body_mut()
                .as_reader()
                .take(max + 1)
                .read_to_end(&mut buf)
            {
                return Err(if e.kind() == std::io::ErrorKind::TimedOut {
                    if Instant::now() >= self.deadline {
                        Failure::Limit("remote_total_timeout")
                    } else {
                        Failure::Timeout(self.cfg.timeout.as_secs())
                    }
                } else {
                    failed(format!("could not read the response: {e}"))
                });
            }
            if buf.len() as u64 > max {
                return Err(Failure::TooLarge(max));
            }
            return Ok(buf);
        }
    }

    fn map_error(&self, e: ureq::Error, left_total: Duration) -> Failure {
        let timed_out = matches!(&e, ureq::Error::Timeout(_))
            || matches!(&e, ureq::Error::Io(io) if io.kind() == std::io::ErrorKind::TimedOut);
        if timed_out {
            return if left_total <= self.cfg.timeout && Instant::now() >= self.deadline {
                Failure::Limit("remote_total_timeout")
            } else {
                Failure::Timeout(self.cfg.timeout.as_secs())
            };
        }
        match e {
            ureq::Error::HostNotFound => failed("host not found"),
            other => failed(other.to_string()),
        }
    }

    /// Fetch (or answer from the cache) one already-resolved URL. Warns once per URL on failure.
    fn fetch_resolved(&self, shown: &str, url: &Url) -> Result<Fetched, ()> {
        let key = url.as_str().to_string();
        {
            let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(hit) = st.cache.get(&key) {
                return hit.clone();
            }
            if st.attempted >= self.cfg.max_assets {
                st.cache.insert(key, Err(()));
                drop(st);
                report(shown, &Failure::Limit("remote_max_assets"));
                return Err(());
            }
            st.attempted += 1;
        }
        let result = self.download(url).and_then(|bytes| {
            let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
            st.total_bytes += bytes.len() as u64;
            if st.total_bytes > MAX_TOTAL_BYTES {
                return Err(Failure::Limit("total_bytes"));
            }
            Ok(bytes)
        });
        let outcome = match result {
            Ok(bytes) => Ok(Fetched {
                bytes: Arc::new(bytes),
                url: url.clone(),
            }),
            Err(f) => {
                report(shown, &f);
                Err(())
            }
        };
        self.state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .cache
            .insert(key, outcome.clone());
        outcome
    }

    /// The bytes of `raw` (relative to `base` when given), or `None` after a warning.
    pub fn get(&self, raw: &str, base: Option<&Url>) -> Option<Fetched> {
        match Fetcher::resolve(raw, base) {
            Ok(url) => self.fetch_resolved(raw, &url).ok(),
            Err(f) => {
                // Cache refusals by their text so that the same bad URL warns once.
                let key = format!("refused:{raw}");
                let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
                if st.cache.insert(key, Err(())).is_none() {
                    drop(st);
                    report(raw, &f);
                }
                None
            }
        }
    }

    /// Download many URLs concurrently into the cache (`remote_concurrency` workers). Warnings are emitted
    /// by the workers; a later [`Fetcher::get`] only reads the cache.
    pub fn prefetch(&self, raws: &[String], base: Option<&Url>) {
        let mut seen = std::collections::HashSet::new();
        let jobs: Vec<(String, Url)> = raws
            .iter()
            .filter_map(|raw| Fetcher::resolve(raw, base).ok().map(|u| (raw.clone(), u)))
            .filter(|(_, u)| seen.insert(u.as_str().to_string()))
            .collect();
        if jobs.len() < 2 {
            return; // nothing to parallelise; `get` fetches it
        }
        let next = AtomicUsize::new(0);
        let workers = self.cfg.concurrency.clamp(1, 16).min(jobs.len());
        std::thread::scope(|s| {
            for _ in 0..workers {
                s.spawn(|| loop {
                    let i = next.fetch_add(1, Ordering::SeqCst);
                    let Some((raw, url)) = jobs.get(i) else { break };
                    let _ = self.fetch_resolved(raw, url);
                });
            }
        });
    }
}

/// A refusal on a redirect hop is reported as `redirect_blocked`, with the original reason as the cause.
fn redirect_context(f: Failure, hops: u32, url: &Url) -> Failure {
    match f {
        Failure::Blocked {
            reason, address, ..
        } if hops > 0 => Failure::Blocked {
            reason: "redirect_blocked",
            cause: Some(reason),
            address,
            target: Some(redact_url(url.as_str())),
        },
        other => other,
    }
}

/// Hands the HTTP client the addresses that were already vetted: there is no second lookup.
#[derive(Debug)]
struct FixedResolver(Vec<SocketAddr>);

impl ureq::unversioned::resolver::Resolver for FixedResolver {
    fn resolve(
        &self,
        _uri: &ureq::http::Uri,
        _config: &ureq::config::Config,
        _timeout: ureq::unversioned::transport::NextTimeout,
    ) -> Result<ureq::unversioned::resolver::ResolvedSocketAddrs, ureq::Error> {
        let mut out = self.empty();
        for a in self.0.iter().take(16) {
            out.push(*a);
        }
        if out.is_empty() {
            Err(ureq::Error::HostNotFound)
        } else {
            Ok(out)
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Test hooks: compiled only into debug builds (the ones `cargo test` runs). A release build contains
// neither the code nor the variable names; `scripts/rust.sh build` checks the binary for them.
// ---------------------------------------------------------------------------------------------

/// `ip:port` pairs (comma separated) that skip the address vetting.
#[cfg(debug_assertions)]
pub fn test_exempt_addrs() -> Vec<SocketAddr> {
    std::env::var("HTMLPDF_TEST_ALLOW_ADDR")
        .ok()
        .map(|v| v.split(',').filter_map(|s| s.trim().parse().ok()).collect())
        .unwrap_or_default()
}

/// A PEM file whose certificates are the only trusted roots (so a local TLS server can be tested).
#[cfg(debug_assertions)]
pub fn test_extra_roots() -> Vec<ureq::tls::Certificate<'static>> {
    let Ok(path) = std::env::var("HTMLPDF_TEST_CA_PEM") else {
        return Vec::new();
    };
    let Ok(pem) = std::fs::read(path) else {
        return Vec::new();
    };
    ureq::tls::parse_pem(&pem)
        .filter_map(|item| match item {
            Ok(ureq::tls::PemItem::Certificate(c)) => Some(c),
            _ => None,
        })
        .collect()
}

#[cfg(not(debug_assertions))]
pub fn test_exempt_addrs() -> Vec<SocketAddr> {
    Vec::new()
}

#[cfg(not(debug_assertions))]
pub fn test_extra_roots() -> Vec<ureq::tls::Certificate<'static>> {
    Vec::new()
}

// ---------------------------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::net::TcpListener;
    use std::sync::atomic::AtomicUsize;

    fn v4(s: &str) -> bool {
        blocked_ip(IpAddr::V4(s.parse().unwrap()))
    }
    fn v6(s: &str) -> bool {
        blocked_ip(IpAddr::V6(s.parse().unwrap()))
    }

    #[test]
    fn ipv4_ranges_with_both_edges() {
        let table = [
            ("0.0.0.0", "0.255.255.255"),
            ("10.0.0.0", "10.255.255.255"),
            ("100.64.0.0", "100.127.255.255"),
            ("127.0.0.0", "127.255.255.255"),
            ("169.254.0.0", "169.254.255.255"),
            ("172.16.0.0", "172.31.255.255"),
            ("192.0.0.0", "192.0.0.255"),
            ("192.0.2.0", "192.0.2.255"),
            ("192.168.0.0", "192.168.255.255"),
            ("198.18.0.0", "198.19.255.255"),
            ("198.51.100.0", "198.51.100.255"),
            ("203.0.113.0", "203.0.113.255"),
            ("224.0.0.0", "239.255.255.255"),
            ("240.0.0.0", "255.255.255.255"),
        ];
        for (lo, hi) in table {
            assert!(v4(lo) && v4(hi), "{lo}..{hi} must be blocked");
        }
        for ok in [
            "9.255.255.255",
            "11.0.0.0",
            "100.63.255.255",
            "100.128.0.0",
            "126.255.255.255",
            "128.0.0.0",
            "169.253.255.255",
            "169.255.0.0",
            "172.15.255.255",
            "172.32.0.0",
            "191.255.255.255",
            "192.0.1.0",
            "192.0.3.0",
            "192.167.255.255",
            "192.169.0.0",
            "198.17.255.255",
            "198.20.0.0",
            "198.51.99.255",
            "198.51.101.0",
            "203.0.112.255",
            "203.0.114.0",
            "223.255.255.255",
            "8.8.8.8",
            "1.1.1.1",
        ] {
            assert!(!v4(ok), "{ok} must be allowed");
        }
        assert!(v4("169.254.169.254"));
    }

    #[test]
    fn ipv6_special_addresses() {
        for b in [
            "::",
            "::1",
            "fe80::1",
            "febf::1",
            "fc00::1",
            "fdff::1",
            "ff02::1",
            "2001:db8::1",
            "2001:db8:ffff::1",
            "2001::1",
            "2001:0:4136:e378:8000:63bf:3fff:fdd2",
            "2001:1ff:ffff::1",
            "64:ff9b::7f00:1",
            "64:ff9b::808:808",
            "64:ff9b:1::1",
            "100::1",
            "::ffff:127.0.0.1",
            "::ffff:10.1.2.3",
            "::ffff:169.254.169.254",
            "::127.0.0.1",
            "::8.8.8.8",
            "2002:7f00:1::1",
            "2002:a00:1::",
            "2002:c0a8:101::1",
            "3fff::1",
            "3fff:fff::1",
            "1000::1",
            "4000::1",
        ] {
            assert!(v6(b), "{b} must be blocked");
        }
        for ok in [
            "2606:4700:4700::1111",
            "2001:4860:4860::8888",
            "2001:200::1",
            "2002:808:808::1",
            "::ffff:8.8.8.8",
            "2a00:1450:4001::1",
        ] {
            assert!(!v6(ok), "{ok} must be allowed");
        }
    }

    #[test]
    fn host_forms_normalise_to_blocked_addresses() {
        // The url crate turns every legacy spelling into the dotted quad before any check.
        for raw in [
            "http://0x7f.1/",
            "http://2130706433/",
            "http://127.1/",
            "http://0177.0.0.1/",
            "http://[::1]/",
            "http://[::ffff:7f00:1]/",
        ] {
            let u = Fetcher::resolve(raw, None).unwrap();
            let ip = match u.host().unwrap() {
                Host::Ipv4(a) => IpAddr::V4(a),
                Host::Ipv6(a) => IpAddr::V6(a),
                Host::Domain(d) => panic!("{raw} stayed a domain: {d}"),
            };
            assert!(blocked_ip(ip), "{raw} -> {ip}");
        }
        assert_eq!(
            Fetcher::resolve("//cdn.example.com/a.png#x", None)
                .unwrap()
                .as_str(),
            "https://cdn.example.com/a.png"
        );
    }

    #[test]
    fn urls_are_checked_before_anything_else() {
        let reason = |raw: &str| match Fetcher::resolve(raw, None) {
            Err(Failure::Blocked { reason, .. }) => reason,
            other => panic!("{raw}: {other:?}"),
        };
        assert_eq!(reason("ftp://example.com/a.png"), "scheme");
        assert_eq!(reason("file:///etc/passwd"), "scheme");
        assert_eq!(reason("javascript:alert(1)"), "scheme");
        assert_eq!(reason("https://user:pw@example.com/a.png"), "credentials");
        assert_eq!(reason("https://user@example.com/a.png"), "credentials");
        let base = Url::parse("https://cdn.example.com/css/site.css").unwrap();
        assert_eq!(
            Fetcher::resolve("../img/a.png", Some(&base))
                .unwrap()
                .as_str(),
            "https://cdn.example.com/img/a.png"
        );
        assert_eq!(
            Fetcher::resolve("//other.example.org/x", Some(&base))
                .unwrap()
                .as_str(),
            "https://other.example.org/x"
        );
        assert_eq!(
            Fetcher::resolve("/abs.png", Some(&base)).unwrap().as_str(),
            "https://cdn.example.com/abs.png"
        );
    }

    #[test]
    fn allowlist_matching() {
        let list = |e: &[&str]| {
            e.iter()
                .map(|s| normalize_allowed_host(s).unwrap())
                .collect::<Vec<_>>()
        };
        assert!(host_allowed(&[], "anything.example"));
        let exact = list(&["Example.COM"]);
        assert!(host_allowed(&exact, "example.com") && host_allowed(&exact, "example.com."));
        assert!(
            !host_allowed(&exact, "www.example.com") && !host_allowed(&exact, "badexample.com")
        );
        let wild = list(&["*.example.com"]);
        assert!(host_allowed(&wild, "cdn.example.com") && host_allowed(&wild, "a.b.example.com"));
        assert!(
            !host_allowed(&wild, "example.com"),
            "the apex is not a subdomain"
        );
        assert!(
            !host_allowed(&wild, "badexample.com") && !host_allowed(&wild, "example.com.evil.net")
        );
        let both = list(&["example.com", "*.example.com"]);
        assert!(host_allowed(&both, "example.com") && host_allowed(&both, "x.example.com"));
        assert_eq!(
            normalize_allowed_host("BÜCHER.example").unwrap(),
            "xn--bcher-kva.example"
        );
        for bad in [
            "",
            "*.",
            "https://example.com",
            "example.com:8080",
            "ex ample.com",
            "a/b",
            "*",
        ] {
            assert!(normalize_allowed_host(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn warnings_redact_credentials_queries_and_fragments() {
        assert_eq!(
            redact_url("https://u:p@s3.example.com/b/k.png?X-Amz-Signature=abc#frag"),
            "https://s3.example.com/b/k.png?…"
        );
        assert_eq!(
            redact_url("//cdn.example.com/a.png"),
            "https://cdn.example.com/a.png"
        );
        assert_eq!(
            redact_url("https://example.com/a.png"),
            "https://example.com/a.png"
        );
        assert!(redact_url(&format!("https://example.com/{}", "a".repeat(500))).ends_with("..."));
    }

    #[cfg(not(debug_assertions))]
    #[test]
    fn release_builds_have_no_test_hooks() {
        std::env::set_var("HTMLPDF_TEST_ALLOW_ADDR", "127.0.0.1:1");
        assert!(test_exempt_addrs().is_empty());
        assert!(test_extra_roots().is_empty());
    }

    /// Answers each lookup from a script and counts them: the first answer is public, the second loopback.
    struct Rebinding {
        calls: AtomicUsize,
        first: IpAddr,
    }
    impl Dns for Rebinding {
        fn lookup(&self, _host: &str, _port: u16, _t: Duration) -> std::io::Result<Vec<IpAddr>> {
            if self.calls.fetch_add(1, Ordering::SeqCst) == 0 {
                Ok(vec![self.first])
            } else {
                Ok(vec!["10.0.0.1".parse().unwrap()])
            }
        }
    }

    fn one_shot_server(body: &'static [u8]) -> (SocketAddr, std::thread::JoinHandle<usize>) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = l.local_addr().unwrap();
        l.set_nonblocking(true).unwrap();
        let h = std::thread::spawn(move || {
            let start = Instant::now();
            let mut served = 0;
            while start.elapsed() < Duration::from_secs(3) {
                match l.accept() {
                    Ok((mut s, _)) => {
                        s.set_nonblocking(false).unwrap();
                        let mut buf = [0u8; 2048];
                        let _ = s.read(&mut buf);
                        let _ = write!(
                            s,
                            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            body.len()
                        );
                        let _ = s.write_all(body);
                        served += 1;
                        break;
                    }
                    Err(_) => std::thread::sleep(Duration::from_millis(10)),
                }
            }
            served
        });
        (addr, h)
    }

    #[test]
    fn dns_rebinding_cannot_change_the_vetted_target() {
        // The name resolves to the (exempted) test server on the first lookup and to a private address on
        // the second. The connection must use the first answer, and the resolver must be asked exactly once.
        let (addr, server) = one_shot_server(b"hello");
        let dns = Arc::new(Rebinding {
            calls: AtomicUsize::new(0),
            first: addr.ip(),
        });
        let f = Fetcher::with_parts(
            RemoteConfig {
                enabled: true,
                ..Default::default()
            },
            dns.clone(),
            vec![addr],
            Vec::new(),
        );
        let got = f
            .get(&format!("http://rebind.test:{}/x", addr.port()), None)
            .expect("fetched");
        assert_eq!(got.bytes.as_slice(), b"hello");
        assert_eq!(dns.calls.load(Ordering::SeqCst), 1);
        assert_eq!(server.join().unwrap(), 1);
        // Cached: a second request does not look the name up again.
        assert!(f
            .get(&format!("http://rebind.test:{}/x", addr.port()), None)
            .is_some());
        assert_eq!(dns.calls.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn a_mixed_answer_refuses_the_whole_host() {
        struct Mixed;
        impl Dns for Mixed {
            fn lookup(&self, _h: &str, _p: u16, _t: Duration) -> std::io::Result<Vec<IpAddr>> {
                Ok(vec![
                    "8.8.8.8".parse().unwrap(),
                    "127.0.0.1".parse().unwrap(),
                ])
            }
        }
        let f = Fetcher::with_parts(
            RemoteConfig {
                enabled: true,
                ..Default::default()
            },
            Arc::new(Mixed),
            Vec::new(),
            Vec::new(),
        );
        let url = Url::parse("http://mixed.test/a.png").unwrap();
        match f.vet(&url, Duration::from_secs(1)) {
            Err(Failure::Blocked {
                reason: "blocked_address",
                address: Some(a),
                ..
            }) => assert_eq!(a, "127.0.0.1"),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn the_allowlist_never_unblocks_private_addresses() {
        let cfg = RemoteConfig {
            enabled: true,
            allowed_hosts: vec!["127.0.0.1".into(), "localhost".into()],
            ..Default::default()
        };
        let f = Fetcher::with_parts(cfg, Arc::new(SystemDns), Vec::new(), Vec::new());
        for raw in ["http://127.0.0.1:9/x", "http://localhost:9/x"] {
            let url = Url::parse(raw).unwrap();
            assert!(
                matches!(
                    f.vet(&url, Duration::from_secs(2)),
                    Err(Failure::Blocked {
                        reason: "blocked_address",
                        ..
                    })
                ),
                "{raw}"
            );
        }
    }
}
