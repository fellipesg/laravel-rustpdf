//! Local asset handling: discovery in the HTML, chroot enforcement, and registration in fulgur's
//! `AssetBundle`.
//!
//! What fulgur 0.41 does by itself with `base_path` (checked experimentally, see README):
//! only `<link rel="stylesheet">` and `@import` are resolved, and only inside `base_path`
//! (silently refusing anything outside it). `<img src>`, CSS `url()` images and `@font-face`
//! sources are NOT resolved, `data:` URIs are NOT supported for images, and `@font-face` is not
//! implemented at all (fonts only work when registered up front, under the family name written
//! inside the font file). This module fills those gaps and reports every problem as a diagnostic.

use crate::css::{self, UrlRef};
use crate::errors;
use crate::remote::{self, redact_url, Fetched, Fetcher, RemoteConfig};
use fulgur::AssetBundle;
use html5ever::tendril::TendrilSink;
use html5ever::{
    local_name, ns, parse_document, serialize, Attribute, LocalName, ParseOpts, QualName,
};
use markup5ever_rcdom::{Handle, Node, NodeData, RcDom, SerializableHandle};
use percent_encoding::{percent_decode_str, utf8_percent_encode, AsciiSet, CONTROLS};
use serde_json::json;
use skrifa::string::StringId;
use skrifa::{FontRef, MetadataProvider};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use url::Url as WebUrl;

const MAX_ASSET_BYTES: u64 = 64 * 1024 * 1024;
const MAX_CSS_BYTES: u64 = 16 * 1024 * 1024;

/// Characters that must be escaped when a file path is written back as a URL.
const PATH_ESCAPE: &AsciiSet = &CONTROLS
    .add(b' ')
    .add(b'"')
    .add(b'#')
    .add(b'%')
    .add(b'(')
    .add(b')')
    .add(b'<')
    .add(b'>')
    .add(b'?')
    .add(b'\'')
    .add(b'\\')
    .add(b'`');

// ---------------------------------------------------------------------------------------------
// Policy: base path and chroot
// ---------------------------------------------------------------------------------------------

/// Where relative URLs resolve and which directories assets may be read from.
#[derive(Debug, Default)]
pub struct Policy {
    /// Canonical base directory. Relative URLs resolve against it.
    pub base: Option<PathBuf>,
    /// Canonical allowed roots (the base plus the extra `chroot` entries).
    pub roots: Vec<PathBuf>,
}

impl Policy {
    pub fn new(base: Option<&Path>, chroot: &[PathBuf]) -> Policy {
        let mut p = Policy::default();
        if let Some(b) = base {
            if let Ok(c) = b.canonicalize() {
                p.roots.push(c.clone());
                p.base = Some(c);
            }
        }
        for extra in chroot {
            match extra.canonicalize() {
                Ok(c) if c.is_dir() => {
                    if !p.roots.contains(&c) {
                        p.roots.push(c);
                    }
                }
                _ => errors::warn_with(
                    "chroot_not_found",
                    &format!(
                        "chroot entry `{}` is not a directory and was ignored",
                        extra.display()
                    ),
                    json!({ "path": extra.display().to_string() }),
                ),
            }
        }
        p
    }

    fn allows(&self, canonical: &Path) -> bool {
        self.roots.iter().any(|r| canonical.starts_with(r))
    }
}

/// A resolved local file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Located {
    /// The path after joining and `.`/`..` removal, before following symlinks.
    pub lexical: PathBuf,
    /// The real path (symlinks resolved); this is what gets read.
    pub canonical: PathBuf,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Problem {
    pub code: &'static str,
    pub message: String,
}

fn problem(code: &'static str, message: impl Into<String>) -> Problem {
    Problem {
        code,
        message: message.into(),
    }
}

/// fulgur 0.41 draws PNG, JPEG and GIF (sniffed by their first bytes) and SVG. Anything else, or a
/// raster whose header does not parse, is dropped from the page without a word, so say it here.
fn image_problem(bytes: &[u8]) -> Option<Problem> {
    use fulgur::image::AssetKind;
    match AssetKind::detect(bytes) {
        AssetKind::Raster(_) if imagesize::blob_size(bytes).is_err() => Some(problem(
            "asset_unsupported_format",
            "image data is corrupt; the image is not drawn",
        )),
        AssetKind::Unknown => {
            let found = match imagesize::image_type(bytes) {
                Ok(t) => format!(" (found {})", format!("{t:?}").to_lowercase()),
                Err(_) => String::new(),
            };
            Some(problem(
                "asset_unsupported_format",
                format!("not a PNG, JPEG, GIF or SVG image{found}; the image is not drawn"),
            ))
        }
        _ => None,
    }
}

/// Remove `.` and `..` components without touching the file system.
pub fn lexical_normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    out.push("..");
                }
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

impl Policy {
    /// Resolve `decoded` (a decoded path, absolute or relative to `rel_to`) and enforce the chroot.
    pub fn locate(&self, decoded: &str, rel_to: Option<&Path>) -> Result<Located, Problem> {
        let raw = PathBuf::from(decoded);
        let joined = if raw.is_absolute() {
            raw
        } else {
            match rel_to {
                Some(dir) => dir.join(raw),
                None => {
                    return Err(problem(
                        "asset_not_found",
                        "relative URL but no base_path is configured, so it cannot be resolved",
                    ))
                }
            }
        };
        let lexical = lexical_normalize(&joined);
        let canonical = lexical
            .canonicalize()
            .map_err(|e| problem("asset_not_found", format!("cannot resolve file: {e}")))?;
        if !self.allows(&canonical) {
            return Err(problem(
                "asset_outside_chroot",
                "file is outside base_path and the allowed chroot directories",
            ));
        }
        if !canonical.is_file() {
            return Err(problem("asset_not_found", "path is not a regular file"));
        }
        Ok(Located { lexical, canonical })
    }

    /// The URL string to use for `lexical` in rewritten CSS: relative to the base when inside it,
    /// otherwise absolute. Percent-encoded so that it round-trips through [`classify`].
    fn key_for(&self, lexical: &Path) -> String {
        let rel = self
            .base
            .as_ref()
            .and_then(|b| lexical.strip_prefix(b).ok());
        let s = match rel {
            Some(r) => r.to_string_lossy().replace('\\', "/"),
            None => lexical.to_string_lossy().into_owned(),
        };
        utf8_percent_encode(&s, PATH_ESCAPE).to_string()
    }

    /// The name fulgur's CSS image lookup ends up with: Stylo resolves the URL against the base
    /// and fulgur strips the `file:///<base>/` prefix (or just `file:///` outside the base).
    fn engine_name(&self, lexical: &Path) -> String {
        let s = match self
            .base
            .as_ref()
            .and_then(|b| lexical.strip_prefix(b).ok())
        {
            Some(r) => r.to_string_lossy().replace('\\', "/"),
            None => lexical
                .to_string_lossy()
                .trim_start_matches('/')
                .to_string(),
        };
        utf8_percent_encode(&s, PATH_ESCAPE).to_string()
    }
}

// ---------------------------------------------------------------------------------------------
// URL classification
// ---------------------------------------------------------------------------------------------

#[derive(Debug, PartialEq, Eq)]
pub enum Url {
    /// Empty, or a fragment-only reference.
    Skip,
    Data,
    Remote,
    /// A local path (percent-decoded, query and fragment removed), absolute or relative.
    Local(String),
}

pub fn classify(raw: &str) -> Url {
    let t = raw.trim();
    if t.is_empty() || t.starts_with('#') {
        return Url::Skip;
    }
    if t.get(..5).is_some_and(|p| p.eq_ignore_ascii_case("data:")) {
        return Url::Data;
    }
    if t.starts_with("//") {
        return Url::Remote;
    }
    let mut path = t;
    if let Some(pos) = t.find([':', '/', '?', '#']) {
        if t.as_bytes()[pos] == b':' && pos >= 2 {
            let scheme = &t[..pos];
            if scheme.as_bytes()[0].is_ascii_alphabetic()
                && scheme
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.'))
            {
                if scheme.eq_ignore_ascii_case("file") {
                    let rest = &t[pos + 1..];
                    let rest = rest.strip_prefix("//").unwrap_or(rest);
                    let rest = rest.strip_prefix("localhost").unwrap_or(rest);
                    path = rest;
                } else {
                    return Url::Remote;
                }
            }
        }
    }
    let end = path.find(['?', '#']).unwrap_or(path.len());
    let path = &path[..end];
    if path.is_empty() {
        return Url::Skip;
    }
    Url::Local(percent_decode_str(path).decode_utf8_lossy().into_owned())
}

/// Decode a `data:` URI into (mime, bytes).
pub fn decode_data_uri(uri: &str) -> Option<(String, Vec<u8>)> {
    use base64::Engine as _;
    let rest = uri.trim().get(5..)?;
    let (meta, payload) = rest.split_once(',')?;
    let mut parts = meta.split(';');
    let mime = parts.next().unwrap_or("").trim().to_ascii_lowercase();
    let is_b64 = parts.any(|p| p.trim().eq_ignore_ascii_case("base64"));
    let bytes = if is_b64 {
        let cleaned: String = percent_decode_str(payload)
            .decode_utf8_lossy()
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect();
        let cleaned = cleaned.trim_end_matches('=');
        base64::engine::general_purpose::STANDARD_NO_PAD
            .decode(cleaned)
            .or_else(|_| base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(cleaned))
            .ok()?
    } else {
        percent_decode_str(payload).collect()
    };
    Some((mime, bytes))
}

// ---------------------------------------------------------------------------------------------
// The preparer
// ---------------------------------------------------------------------------------------------

/// Cheap check that the document can contain anything we handle; avoids parsing huge documents
/// (a 20,000-row table) that only have text.
fn may_reference_assets(html: &str, families: bool) -> bool {
    fn has(hay: &[u8], needle: &[u8]) -> bool {
        hay.windows(needle.len())
            .any(|w| w.eq_ignore_ascii_case(needle))
    }
    let b = html.as_bytes();
    has(b, b"<img")
        || has(b, b"url(")
        || has(b, b"<link")
        || has(b, b"@import")
        || (families && has(b, b"font"))
}

struct Preparer<'a> {
    policy: &'a Policy,
    bundle: &'a mut AssetBundle,
    /// Files already read, by canonical path.
    files: HashMap<PathBuf, Arc<Vec<u8>>>,
    /// Image names already registered (normalized like the bundle does).
    registered: HashSet<String>,
    fonts_done: HashSet<PathBuf>,
    /// (code, url) pairs already reported.
    reported: HashSet<(String, String)>,
    data_keys: HashMap<u64, String>,
    /// Rewrite generic font families into the embedded DejaVu set (`default_fonts`).
    families: bool,
    /// Present only when `remote_enabled` is on.
    fetcher: Option<Fetcher>,
    dirty: bool,
}

/// Find local assets in `html`, register them in `bundle`, and return the HTML to render
/// (unchanged unless a `<link>` was inlined, a `data:` URI was swapped for a registered name, or
/// a JPEG needed the zero-height workaround).
pub fn prepare(
    html: String,
    policy: &Policy,
    bundle: &mut AssetBundle,
    families: bool,
    remote: &RemoteConfig,
) -> String {
    if !may_reference_assets(&html, families) {
        return html;
    }
    let dom = parse_document(RcDom::default(), ParseOpts::default())
        .from_utf8()
        .one(html.as_bytes());
    let mut p = Preparer {
        policy,
        bundle,
        files: HashMap::new(),
        registered: HashSet::new(),
        fonts_done: HashSet::new(),
        reported: HashSet::new(),
        data_keys: HashMap::new(),
        families,
        fetcher: remote.enabled.then(|| Fetcher::new(remote.clone())),
        dirty: false,
    };
    p.prefetch_first_level(&dom.document);

    for node in preorder(&dom.document) {
        let NodeData::Element { name, .. } = &node.data else {
            continue;
        };
        let tag = name.local.as_ref();
        let is_html = name.ns == ns!(html);
        if is_html && tag == "img" {
            p.handle_img(&node);
        } else if is_html && tag == "link" {
            p.handle_link(&node);
        } else if is_html && tag == "style" {
            p.handle_style_element(&node);
        }
        if attr(&node, "style").is_some_and(|s| {
            let l = s.to_ascii_lowercase();
            l.contains("url(") || (families && l.contains("font"))
        }) {
            p.handle_style_attr(&node);
        }
    }

    if !p.dirty {
        return html;
    }
    let mut out = Vec::with_capacity(html.len() + 1024);
    let handle: SerializableHandle = dom.document.clone().into();
    if serialize(&mut out, &handle, Default::default()).is_err() {
        errors::warn(
            "asset_rewrite_failed",
            "could not re-serialize the document after processing assets; using the original HTML",
        );
        return html;
    }
    String::from_utf8(out).unwrap_or(html)
}

fn preorder(root: &Handle) -> Vec<Handle> {
    let mut out = Vec::new();
    let mut stack = vec![root.clone()];
    while let Some(n) = stack.pop() {
        out.push(n.clone());
        let children = n.children.borrow();
        for c in children.iter().rev() {
            stack.push(c.clone());
        }
    }
    out
}

fn attr(node: &Handle, name: &str) -> Option<String> {
    let NodeData::Element { attrs, .. } = &node.data else {
        return None;
    };
    let attrs = attrs.borrow();
    attrs
        .iter()
        .find(|a| a.name.local.as_ref() == name)
        .map(|a| a.value.to_string())
}

fn set_attr(node: &Handle, name: &str, value: String) {
    let NodeData::Element { attrs, .. } = &node.data else {
        return;
    };
    let mut attrs = attrs.borrow_mut();
    if let Some(a) = attrs.iter_mut().find(|a| a.name.local.as_ref() == name) {
        a.value = value.into();
    } else {
        attrs.push(Attribute {
            name: QualName::new(None, ns!(), LocalName::from(name)),
            value: value.into(),
        });
    }
}

fn parent_of(node: &Handle) -> Option<Handle> {
    let weak = node.parent.take();
    let parent = weak.as_ref().and_then(|w| w.upgrade());
    node.parent.set(weak);
    parent
}

fn text_of(node: &Handle) -> String {
    let mut s = String::new();
    for c in node.children.borrow().iter() {
        if let NodeData::Text { contents } = &c.data {
            s.push_str(&contents.borrow());
        }
    }
    s
}

fn set_text(node: &Handle, text: &str) {
    let mut children = node.children.borrow_mut();
    children.clear();
    let t = Node::new(NodeData::Text {
        contents: RefCell::new(text.into()),
    });
    t.parent.set(Some(Rc::downgrade(node)));
    children.push(t);
}

impl Preparer<'_> {
    fn report(&mut self, code: &str, url: &str, message: &str, path: Option<&Path>) {
        if !self.reported.insert((code.to_string(), url.to_string())) {
            return;
        }
        let mut extra = json!({ "url": url });
        if let Some(p) = path {
            extra["path"] = json!(p.display().to_string());
        }
        errors::warn_with(code, message, extra);
    }

    fn report_problem(&mut self, url: &str, p: Problem) {
        self.report(p.code, url, &format!("{url}: {}", p.message), None);
    }

    /// Download every remote URL the document names directly, concurrently, so the walk below only reads the cache.
    fn prefetch_first_level(&self, root: &Handle) {
        let Some(fetcher) = &self.fetcher else { return };
        let mut urls = Vec::new();
        for node in preorder(root) {
            let NodeData::Element { name, .. } = &node.data else {
                continue;
            };
            if name.ns != ns!(html) {
                continue;
            }
            match name.local.as_ref() {
                "img" => {
                    if let Some(src) =
                        attr(&node, "src").filter(|s| matches!(classify(s), Url::Remote))
                    {
                        urls.push(src);
                    }
                }
                "link" => {
                    let rel = attr(&node, "rel").unwrap_or_default().to_ascii_lowercase();
                    if rel.split_whitespace().any(|t| t == "stylesheet") {
                        if let Some(href) =
                            attr(&node, "href").filter(|s| matches!(classify(s), Url::Remote))
                        {
                            urls.push(href);
                        }
                    }
                }
                "style" => urls.extend(remote_urls_in_css(&text_of(&node))),
                _ => {}
            }
            if let Some(style) = attr(&node, "style") {
                urls.extend(remote_urls_in_css(&style));
            }
        }
        fetcher.prefetch(&urls, None);
    }

    /// The bytes of a remote URL (relative to `base` inside a stylesheet), or `None` after a warning.
    /// With `remote_enabled` off this is the old `remote_asset_skipped` notice.
    fn fetch_remote(&mut self, raw: &str, base: Option<&WebUrl>) -> Option<Fetched> {
        match &self.fetcher {
            Some(f) => f.get(raw, base),
            None => {
                self.report_remote(raw);
                None
            }
        }
    }

    fn report_remote(&mut self, url: &str) {
        self.report(
            "remote_asset_skipped",
            url,
            &format!(
                "{url}: not fetched, remote assets are off (set remote_enabled to fetch them)"
            ),
            None,
        );
    }

    /// Read a located file once.
    fn read(&mut self, loc: &Located, limit: u64) -> Result<Arc<Vec<u8>>, Problem> {
        if let Some(b) = self.files.get(&loc.canonical) {
            return Ok(b.clone());
        }
        let file = std::fs::File::open(&loc.canonical)
            .map_err(|e| problem("asset_not_found", format!("cannot read file: {e}")))?;
        let mut buf = Vec::new();
        file.take(limit + 1)
            .read_to_end(&mut buf)
            .map_err(|e| problem("asset_not_found", format!("cannot read file: {e}")))?;
        if buf.len() as u64 > limit {
            return Err(problem(
                "asset_too_large",
                format!("file is larger than {} MiB", limit / (1024 * 1024)),
            ));
        }
        let arc = Arc::new(buf);
        self.files.insert(loc.canonical.clone(), arc.clone());
        Ok(arc)
    }

    /// Register image bytes under `name` (and under the other names the engine may look up).
    fn register_image(&mut self, names: &[String], bytes: &Arc<Vec<u8>>) {
        for name in names {
            let normalized = name.strip_prefix("./").unwrap_or(name).to_string();
            if self.registered.insert(normalized) {
                self.bundle.add_image(name.clone(), bytes.as_ref().clone());
            }
        }
    }

    fn data_key(&mut self, bytes: &Arc<Vec<u8>>) -> String {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        bytes.hash(&mut h);
        let id = h.finish();
        let key = self
            .data_keys
            .entry(id)
            .or_insert_with(|| format!("htmlpdf-data-{id:016x}"))
            .clone();
        self.register_image(std::slice::from_ref(&key), bytes);
        key
    }

    /// Load a local image referenced as `raw` relative to `rel_to`. Returns the bytes on success, and
    /// whether the engine can read the file itself (it is inside the base path): outside it the
    /// image only exists in the asset bundle, like a `data:` image, and the engine does not know
    /// its size.
    fn load_local_image(
        &mut self,
        raw: &str,
        path: &str,
        rel_to: Option<&Path>,
    ) -> Option<(Arc<Vec<u8>>, bool)> {
        let loc = match self.policy.locate(path, rel_to) {
            Ok(l) => l,
            Err(p) => {
                self.report_problem(raw, p);
                return None;
            }
        };
        match self.read(&loc, MAX_ASSET_BYTES) {
            Ok(bytes) => {
                if let Some(p) = image_problem(&bytes) {
                    self.report_problem(raw, p);
                    return None;
                }
                let mut names = vec![raw.to_string()];
                let alias = self.policy.engine_name(&loc.lexical);
                if alias != raw {
                    names.push(alias);
                }
                self.register_image(&names, &bytes);
                // The engine's loader accepts a file whose real path is inside the real base path.
                let engine_reads_it = self
                    .policy
                    .base
                    .as_ref()
                    .and_then(|b| b.canonicalize().ok())
                    .is_some_and(|b| loc.canonical.starts_with(b));
                Some((bytes, engine_reads_it))
            }
            Err(p) => {
                self.report_problem(raw, p);
                None
            }
        }
    }

    // -- <img> -------------------------------------------------------------------------------

    fn handle_img(&mut self, node: &Handle) {
        let Some(src) = attr(node, "src") else { return };
        // Only the bundle knows a `data:` image (or a file outside the base path): the engine reads
        // the size of a file inside the base path itself.
        let mut from_data = matches!(classify(&src), Url::Data);
        let bytes = match classify(&src) {
            Url::Skip => return,
            Url::Remote => {
                let Some(fetched) = self.fetch_remote(&src, None) else {
                    return;
                };
                if let Some(p) = image_problem(&fetched.bytes) {
                    self.report_problem(&redact_url(&src), p);
                    return;
                }
                // Like a `data:` image, it only exists in the bundle: register it under a stable name.
                let key = self.data_key(&fetched.bytes);
                set_attr(node, "src", key);
                self.dirty = true;
                from_data = true;
                fetched.bytes
            }
            Url::Data => {
                let Some((_, bytes)) = decode_data_uri(&src) else {
                    self.report(
                        "asset_not_found",
                        &truncate(&src),
                        "data: URI could not be decoded",
                        None,
                    );
                    return;
                };
                if let Some(p) = image_problem(&bytes) {
                    self.report_problem(&truncate(&src), p);
                    return;
                }
                let bytes = Arc::new(bytes);
                let key = self.data_key(&bytes);
                set_attr(node, "src", key);
                self.dirty = true;
                bytes
            }
            Url::Local(path) => {
                match self.load_local_image(&src, &path, self.policy.base.clone().as_deref()) {
                    Some((bytes, engine_reads_it)) => {
                        from_data = !engine_reads_it;
                        bytes
                    }
                    None => return,
                }
            }
        };
        self.fix_intrinsic_size(node, &bytes, from_data);
    }

    /// Workaround for fulgur 0.41: an `<img>` whose height depends on its intrinsic size collapses
    /// to zero height and is not drawn when the engine does not know that size. That is every JPEG
    /// and every image that only exists in the asset bundle: a `data:` URI or a file outside the base
    /// path (logos and stamps
    /// in typical invoices have `width: 150px; height: auto`, or no size at all). Adding an
    /// `aspect-ratio` fixes the "width only" case (height follows the ratio, as in Chrome); when the
    /// author gave neither a `width` nor a `height` attribute the intrinsic `width` is added as well
    /// (a presentational hint, so any CSS `width` still wins and `max-width` still shrinks the
    /// image in proportion). Author-given values are never touched.
    fn fix_intrinsic_size(&mut self, node: &Handle, bytes: &[u8], from_data: bool) {
        // Rasters only: `imagesize` does not read SVG, whose size the engine takes from the file.
        // A file inside the base path that is not a JPEG is read by the engine itself; a `data:` image
        // or a file outside the base path never is.
        if !from_data && !matches!(imagesize::image_type(bytes), Ok(imagesize::ImageType::Jpeg)) {
            return;
        }
        if !matches!(
            imagesize::image_type(bytes),
            Ok(imagesize::ImageType::Jpeg
                | imagesize::ImageType::Png
                | imagesize::ImageType::Gif
                | imagesize::ImageType::Webp
                | imagesize::ImageType::Bmp)
        ) {
            return;
        }
        let Ok(size) = imagesize::blob_size(bytes) else {
            return;
        };
        if size.width == 0 || size.height == 0 {
            return;
        }
        let style = attr(node, "style").unwrap_or_default();
        if !style.to_ascii_lowercase().contains("aspect-ratio") {
            let sep = if style.trim().is_empty() || style.trim_end().ends_with(';') {
                ""
            } else {
                ";"
            };
            set_attr(
                node,
                "style",
                format!(
                    "{}{sep}aspect-ratio:{}/{}",
                    style.trim_end(),
                    size.width,
                    size.height
                ),
            );
            self.dirty = true;
        }
        if attr(node, "width").is_none() && attr(node, "height").is_none() {
            set_attr(node, "width", size.width.to_string());
            self.dirty = true;
        }
    }

    // -- CSS -----------------------------------------------------------------------------------

    fn handle_style_element(&mut self, node: &Handle) {
        let mut css = text_of(node);
        let mut changed = false;
        if self.families {
            if let Some(new) = css::rewrite_font_families(&css) {
                css = new;
                changed = true;
            }
        }
        if let Some(new) = self.expand_remote_imports(&css, None, 0) {
            css = new;
            changed = true;
        }
        if css.to_ascii_lowercase().contains("url(") {
            if let Some(new) = self.process_css(&css) {
                css = new;
                changed = true;
            }
        }
        if changed {
            set_text(node, &css);
            self.dirty = true;
        }
    }

    fn handle_style_attr(&mut self, node: &Handle) {
        let Some(mut css) = attr(node, "style") else {
            return;
        };
        let mut changed = false;
        if self.families {
            if let Some(new) = css::rewrite_font_families(&css) {
                css = new;
                changed = true;
            }
        }
        if let Some(new) = self.process_css(&css) {
            css = new;
            changed = true;
        }
        if changed {
            set_attr(node, "style", css);
            self.dirty = true;
        }
    }

    /// Register everything referenced by `css` (relative to the base). Returns rewritten CSS when
    /// a `data:` image had to be swapped for a registered name.
    fn process_css(&mut self, css: &str) -> Option<String> {
        let scan = css::scan(css);
        if scan.urls.is_empty() {
            return None;
        }
        if let Some(fetcher) = &self.fetcher {
            let remote_urls: Vec<String> = scan
                .urls
                .iter()
                .filter(|u| matches!(classify(&u.value), Url::Remote))
                .map(|u| u.value.clone())
                .collect();
            fetcher.prefetch(&remote_urls, None);
        }
        let base = self.policy.base.clone();
        let mut font_loaded: HashSet<usize> = HashSet::new();
        let mut changed = false;
        let out = css::rewrite(css, &scan.urls, |u: &UrlRef| {
            let value = u.value.as_str();
            let class = classify(value);
            if let Some(ff) = u.font_face {
                if font_loaded.contains(&ff) {
                    return None;
                }
                let family = scan.font_faces[ff].family.clone();
                let ok = match class {
                    Url::Skip => false,
                    Url::Remote => match self.fetch_remote(value, None) {
                        Some(f) => {
                            self.add_font(f.bytes, &redact_url(value), family.as_deref(), None)
                        }
                        None => false,
                    },
                    Url::Data => match decode_data_uri(value) {
                        Some((_, bytes)) => {
                            self.add_font(Arc::new(bytes), value, family.as_deref(), None)
                        }
                        None => false,
                    },
                    Url::Local(path) => {
                        self.load_font_file(value, &path, base.as_deref(), family.as_deref())
                    }
                };
                if ok {
                    font_loaded.insert(ff);
                }
                return None;
            }
            match class {
                Url::Skip => None,
                Url::Remote => match self.fetch_remote(value, None) {
                    Some(f) => match image_problem(&f.bytes) {
                        Some(p) => {
                            self.report_problem(&redact_url(value), p);
                            None
                        }
                        None => {
                            let key = self.data_key(&f.bytes);
                            changed = true;
                            Some(key)
                        }
                    },
                    None => None,
                },
                Url::Data => match decode_data_uri(value) {
                    Some((_, bytes)) => match image_problem(&bytes) {
                        Some(p) => {
                            self.report_problem(&truncate(value), p);
                            None
                        }
                        None => {
                            let key = self.data_key(&Arc::new(bytes));
                            changed = true;
                            Some(key)
                        }
                    },
                    None => {
                        self.report(
                            "asset_not_found",
                            &truncate(value),
                            "data: URI could not be decoded",
                            None,
                        );
                        None
                    }
                },
                Url::Local(path) => {
                    self.load_local_image(value, &path, base.as_deref());
                    None
                }
            }
        });
        changed.then_some(out)
    }

    // -- <link rel="stylesheet"> -----------------------------------------------------------------

    fn handle_link(&mut self, node: &Handle) {
        let rel = attr(node, "rel").unwrap_or_default().to_ascii_lowercase();
        if !rel.split_whitespace().any(|t| t == "stylesheet") || attr(node, "disabled").is_some() {
            return;
        }
        let Some(href) = attr(node, "href") else {
            return;
        };
        let rewritten = match classify(&href) {
            Url::Skip | Url::Data => return,
            Url::Remote => match self.remote_sheet(&href) {
                Some(css) => css,
                None => return,
            },
            Url::Local(path) => match self.local_sheet(&href, &path) {
                Some(css) => css,
                None => return,
            },
        };

        let mut attrs = Vec::new();
        if let Some(media) = attr(node, "media") {
            attrs.push(Attribute {
                name: QualName::new(None, ns!(), local_name!("media")),
                value: media.into(),
            });
        }
        let style = Node::new(NodeData::Element {
            name: QualName::new(None, ns!(html), local_name!("style")),
            attrs: RefCell::new(attrs),
            template_contents: RefCell::new(None),
            mathml_annotation_xml_integration_point: false,
        });
        set_text(&style, &rewritten);
        let Some(parent) = parent_of(node) else {
            return;
        };
        {
            let mut siblings = parent.children.borrow_mut();
            let Some(idx) = siblings.iter().position(|c| Rc::ptr_eq(c, node)) else {
                return;
            };
            siblings[idx] = style.clone();
        }
        style.parent.set(Some(Rc::downgrade(&parent)));
        self.dirty = true;
        // Register what the inlined CSS references (the new <style> is not in the walk list).
        if rewritten.to_ascii_lowercase().contains("url(") {
            if let Some(new) = self.process_css(&rewritten) {
                set_text(&style, &new);
            }
        }
    }

    /// A local stylesheet read for inlining, with its own relative URLs made relative to the document base so that
    /// they keep pointing at the right files once the CSS lives inside the document.
    fn local_sheet(&mut self, href: &str, path: &str) -> Option<String> {
        let loc = match self
            .policy
            .locate(path, self.policy.base.clone().as_deref())
        {
            Ok(l) => l,
            Err(p) => {
                self.report_problem(href, p);
                return None;
            }
        };
        let bytes = match self.read(&loc, MAX_CSS_BYTES) {
            Ok(b) => b,
            Err(p) => {
                self.report_problem(href, p);
                return None;
            }
        };
        let Ok(css) = String::from_utf8(bytes.as_ref().clone()) else {
            self.report(
                "asset_not_found",
                href,
                &format!("{href}: stylesheet is not valid UTF-8"),
                None,
            );
            return None;
        };
        let css = if self.families {
            css::rewrite_font_families(&css).unwrap_or(css)
        } else {
            css
        };
        let css = self.expand_remote_imports(&css, None, 0).unwrap_or(css);

        let sheet_dir = loc
            .lexical
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_default();
        let scan = css::scan(&css);
        let policy = self.policy;
        Some(css::rewrite(&css, &scan.urls, |u| {
            match classify(&u.value) {
                Url::Local(p) => {
                    let raw = PathBuf::from(&p);
                    let abs = if raw.is_absolute() {
                        raw
                    } else {
                        sheet_dir.join(raw)
                    };
                    Some(policy.key_for(&lexical_normalize(&abs)))
                }
                _ => None,
            }
        }))
    }

    /// A remote stylesheet, ready to be inlined: `@import`s expanded, every URL absolute.
    fn remote_sheet(&mut self, href: &str) -> Option<String> {
        let fetched = self.fetch_remote(href, None)?;
        self.remote_sheet_text(href, &fetched, 0)
    }

    fn remote_sheet_text(&mut self, shown: &str, fetched: &Fetched, depth: u8) -> Option<String> {
        let Ok(css) = String::from_utf8(fetched.bytes.as_ref().clone()) else {
            let url = redact_url(shown);
            self.report(
                "asset_unsupported_format",
                &url,
                &format!("{url}: stylesheet is not valid UTF-8"),
                None,
            );
            return None;
        };
        let css = if self.families {
            css::rewrite_font_families(&css).unwrap_or(css)
        } else {
            css
        };
        let css = self
            .expand_remote_imports(&css, Some(&fetched.url), depth)
            .unwrap_or(css);
        let scan = css::scan(&css);
        let sheet_url = fetched.url.clone();
        Some(css::rewrite(&css, &scan.urls, |u| {
            match classify(&u.value) {
                Url::Skip | Url::Data => None,
                // Relative and protocol-relative URLs resolve against the stylesheet. A `file:` URL or any other
                // scheme must not turn into a local read: it is dropped (and reported).
                _ => match Fetcher::absolutize_in(&u.value, &sheet_url) {
                    Ok(abs) => Some(abs),
                    Err(f) => {
                        remote::report(&u.value, &f);
                        Some(String::new())
                    }
                },
            }
        }))
    }

    /// Inline the remote `@import`s of `css` (all of them when `css` is itself a remote stylesheet at `sheet`;
    /// only the absolute ones otherwise, because the engine resolves local imports by itself). A failed or
    /// too deeply nested import is removed from the CSS after a warning. `None` when nothing changed.
    fn expand_remote_imports(
        &mut self,
        css: &str,
        sheet: Option<&WebUrl>,
        depth: u8,
    ) -> Option<String> {
        self.fetcher.as_ref()?;
        let scan = css::scan(css);
        let wanted: Vec<&css::ImportRef> = scan
            .imports
            .iter()
            .filter(|i| match classify(&i.value) {
                Url::Remote => true,
                Url::Local(_) => sheet.is_some(),
                Url::Skip | Url::Data => false,
            })
            .collect();
        if wanted.is_empty() {
            return None;
        }
        if depth < remote::MAX_IMPORT_DEPTH {
            let raws: Vec<String> = wanted.iter().map(|i| i.value.clone()).collect();
            if let Some(f) = &self.fetcher {
                f.prefetch(&raws, sheet);
            }
        }
        let mut out = String::with_capacity(css.len());
        let mut last = 0;
        for imp in wanted {
            out.push_str(&css[last..imp.start]);
            last = imp.end;
            let inlined = if depth >= remote::MAX_IMPORT_DEPTH {
                remote::report(&imp.value, &remote::Failure::Limit("import_depth"));
                None
            } else {
                self.fetch_remote(&imp.value, sheet)
                    .and_then(|f| self.remote_sheet_text(&imp.value, &f, depth + 1))
            };
            if let Some(text) = inlined {
                match &imp.media {
                    Some(m) => out.push_str(&format!("@media {m} {{\n{text}\n}}\n")),
                    None => {
                        out.push_str(&text);
                        out.push('\n');
                    }
                }
            }
        }
        out.push_str(&css[last..]);
        Some(out)
    }

    // -- fonts ---------------------------------------------------------------------------------

    fn load_font_file(
        &mut self,
        raw: &str,
        path: &str,
        rel_to: Option<&Path>,
        family: Option<&str>,
    ) -> bool {
        let loc = match self.policy.locate(path, rel_to) {
            Ok(l) => l,
            Err(p) => {
                self.report_problem(raw, p);
                return false;
            }
        };
        if self.fonts_done.contains(&loc.canonical) {
            return true;
        }
        match self.read(&loc, MAX_ASSET_BYTES) {
            Ok(bytes) => self.add_font(bytes, raw, family, Some(loc.canonical)),
            Err(p) => {
                self.report_problem(raw, p);
                false
            }
        }
    }

    fn add_font(
        &mut self,
        bytes: Arc<Vec<u8>>,
        raw: &str,
        declared_family: Option<&str>,
        key: Option<PathBuf>,
    ) -> bool {
        match self.bundle.add_font_bytes(bytes.as_ref().clone()) {
            Ok(()) => {
                if let Some(k) = key {
                    self.fonts_done.insert(k);
                }
                if let Some(declared) = declared_family {
                    check_family(raw, declared, &bytes);
                }
                true
            }
            Err(e) => {
                self.report(
                    "asset_unsupported_format",
                    &truncate(raw),
                    &format!("{}: font not usable: {e}", truncate(raw)),
                    None,
                );
                false
            }
        }
    }
}

/// The remote URLs (images, fonts, `@import`s) that a piece of CSS names.
fn remote_urls_in_css(css: &str) -> Vec<String> {
    if !css.to_ascii_lowercase().contains("url(") && !css.to_ascii_lowercase().contains("@import") {
        return Vec::new();
    }
    let scan = css::scan(css);
    scan.urls
        .iter()
        .map(|u| u.value.clone())
        .chain(scan.imports.iter().map(|i| i.value.clone()))
        .filter(|v| matches!(classify(v), Url::Remote))
        .collect()
}

fn truncate(s: &str) -> String {
    if s.len() <= 80 {
        s.to_string()
    } else {
        let mut end = 80;
        while !s.is_char_boundary(end) {
            end -= 1;
        }
        format!("{}...", &s[..end])
    }
}

/// fulgur ignores `@font-face` and matches `font-family` against the family names stored inside
/// the font file. Warn when the CSS uses a different name, because the text would silently fall back.
fn check_family(raw: &str, declared: &str, bytes: &[u8]) {
    let Ok(font) = FontRef::new(bytes) else {
        return;
    };
    let mut names: Vec<String> = Vec::new();
    for id in [StringId::FAMILY_NAME, StringId::TYPOGRAPHIC_FAMILY_NAME] {
        for s in font.localized_strings(id) {
            names.push(s.chars().collect());
        }
    }
    if names.is_empty() || names.iter().any(|n| n.eq_ignore_ascii_case(declared)) {
        return;
    }
    errors::warn_with(
        "font_family_mismatch",
        &format!(
            "@font-face declares font-family \"{declared}\" but {} is named \"{}\"; the engine only matches the name inside the font file, so text using \"{declared}\" will fall back",
            truncate(raw),
            names[0]
        ),
        json!({ "url": truncate(raw), "declared": declared, "actual": names }),
    );
}

// ---------------------------------------------------------------------------------------------
// Fonts from the `fonts` option
// ---------------------------------------------------------------------------------------------

const FONT_EXTENSIONS: &[&str] = &["ttf", "otf", "ttc", "woff2", "woff"];

/// Register the files and directories of the `fonts` option. Returns the number of fonts added.
pub fn register_option_fonts(paths: &[PathBuf], bundle: &mut AssetBundle) -> usize {
    let mut files = Vec::new();
    for p in paths {
        collect_fonts(p, &mut files, 0);
    }
    let mut count = 0;
    for f in files {
        match std::fs::read(&f) {
            Ok(bytes) => match bundle.add_font_bytes(bytes) {
                Ok(()) => count += 1,
                Err(e) => errors::warn_with(
                    "asset_unsupported_format",
                    &format!("{}: font not usable: {e}", f.display()),
                    json!({ "path": f.display().to_string() }),
                ),
            },
            Err(e) => errors::warn_with(
                "asset_not_found",
                &format!("{}: cannot read font: {e}", f.display()),
                json!({ "path": f.display().to_string() }),
            ),
        }
    }
    count
}

fn collect_fonts(path: &Path, out: &mut Vec<PathBuf>, depth: usize) {
    if path.is_dir() {
        if depth > 8 {
            return;
        }
        let mut entries: Vec<PathBuf> = match std::fs::read_dir(path) {
            Ok(rd) => rd.filter_map(|e| e.ok().map(|e| e.path())).collect(),
            Err(e) => {
                errors::warn_with(
                    "asset_not_found",
                    &format!("{}: cannot read font directory: {e}", path.display()),
                    json!({ "path": path.display().to_string() }),
                );
                return;
            }
        };
        entries.sort();
        for e in entries {
            if e.is_dir() {
                collect_fonts(&e, out, depth + 1);
            } else if e
                .extension()
                .and_then(|x| x.to_str())
                .is_some_and(|x| FONT_EXTENSIONS.contains(&x.to_ascii_lowercase().as_str()))
            {
                out.push(e);
            }
        }
    } else if path.is_file() {
        out.push(path.to_path_buf());
    } else {
        errors::warn_with(
            "asset_not_found",
            &format!("{}: font path does not exist", path.display()),
            json!({ "path": path.display().to_string() }),
        );
    }
}

// ---------------------------------------------------------------------------------------------
// System fonts
// ---------------------------------------------------------------------------------------------

/// Total font bytes the system scan may register (the engine itself caps a bundle at 256 MiB).
const SYSTEM_FONTS_BUDGET: u64 = 128 * 1024 * 1024;

/// Directories scanned for `system_fonts`. `HTMLPDF_SYSTEM_FONT_DIRS` (colon separated) replaces them.
fn system_font_dirs() -> Vec<PathBuf> {
    if let Ok(v) = std::env::var("HTMLPDF_SYSTEM_FONT_DIRS") {
        return v
            .split(':')
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .collect();
    }
    let mut dirs: Vec<PathBuf> = [
        "/usr/share/fonts",
        "/usr/local/share/fonts",
        "/usr/X11R6/lib/X11/fonts",
        "/System/Library/Fonts",
        "/Library/Fonts",
    ]
    .iter()
    .map(PathBuf::from)
    .collect();
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        dirs.push(home.join(".fonts"));
        dirs.push(home.join(".local/share/fonts"));
        dirs.push(home.join("Library/Fonts"));
    }
    dirs
}

/// `system_fonts: true`. fulgur's own system font discovery goes through fontconfig loaded with
/// `dlopen`, which a static musl binary cannot do (it silently finds no fonts), so the standard
/// font directories are scanned here and the files registered explicitly. Returns the count.
pub fn register_system_fonts(bundle: &mut AssetBundle) -> usize {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>, depth: usize) {
        if depth > 8 {
            return;
        }
        let Ok(rd) = std::fs::read_dir(dir) else {
            return;
        };
        let mut entries: Vec<PathBuf> = rd.filter_map(|e| e.ok().map(|e| e.path())).collect();
        entries.sort();
        for e in entries {
            if e.is_dir() {
                walk(&e, out, depth + 1);
            } else if e.extension().and_then(|x| x.to_str()).is_some_and(|x| {
                matches!(
                    x.to_ascii_lowercase().as_str(),
                    "ttf" | "otf" | "ttc" | "otc"
                )
            }) {
                out.push(e);
            }
        }
    }

    let mut files = Vec::new();
    for d in system_font_dirs() {
        walk(&d, &mut files, 0);
    }
    let mut seen = HashSet::new();
    let (mut count, mut total) = (0usize, 0u64);
    for f in files {
        let Ok(canon) = f.canonicalize() else {
            continue;
        };
        if !seen.insert(canon.clone()) {
            continue;
        }
        let Ok(meta) = std::fs::metadata(&canon) else {
            continue;
        };
        if meta.len() > MAX_ASSET_BYTES {
            continue;
        }
        if total + meta.len() > SYSTEM_FONTS_BUDGET {
            errors::warn("system_fonts_truncated", "the system font directories hold more than 128 MiB of fonts; the rest were skipped");
            break;
        }
        // Unusable files (broken or unsupported fonts) are skipped quietly: nobody asked for them by name.
        if let Ok(bytes) = std::fs::read(&canon) {
            if bundle.add_font_bytes(bytes).is_ok() {
                count += 1;
                total += meta.len();
            }
        }
    }
    count
}

// ---------------------------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn classify_urls() {
        assert_eq!(classify(""), Url::Skip);
        assert_eq!(classify("#top"), Url::Skip);
        assert_eq!(classify("data:image/png;base64,AA"), Url::Data);
        assert_eq!(classify("DATA:text/plain,x"), Url::Data);
        assert_eq!(classify("http://x.test/a.png"), Url::Remote);
        assert_eq!(classify("HTTPS://x.test/a.png"), Url::Remote);
        assert_eq!(classify("//cdn.test/a.png"), Url::Remote);
        assert_eq!(classify("ftp://x/a"), Url::Remote);
        assert_eq!(classify("a/b.png"), Url::Local("a/b.png".into()));
        assert_eq!(
            classify("./a b%20c.png?v=1#x"),
            Url::Local("./a b c.png".into())
        );
        assert_eq!(classify("/abs/x.png"), Url::Local("/abs/x.png".into()));
        assert_eq!(
            classify("file:///abs/x.png"),
            Url::Local("/abs/x.png".into())
        );
        assert_eq!(
            classify("file://localhost/abs/x.png"),
            Url::Local("/abs/x.png".into())
        );
        assert_eq!(classify("../up.png"), Url::Local("../up.png".into()));
        assert_eq!(
            classify("C:\\x.png"),
            Url::Local("C:\\x.png".into()),
            "a single letter is a drive, not a scheme"
        );
    }

    #[test]
    fn data_uris_decode() {
        let (mime, b) = decode_data_uri("data:image/png;base64,aGVsbG8=").unwrap();
        assert_eq!((mime.as_str(), b.as_slice()), ("image/png", &b"hello"[..]));
        let (_, b) = decode_data_uri("data:image/svg+xml;utf8,%3Csvg%2F%3E").unwrap();
        assert_eq!(b, b"<svg/>");
        let (_, b) = decode_data_uri("data:;base64,aGVs bG8").unwrap();
        assert_eq!(b, b"hello");
        assert!(decode_data_uri("data:nocomma").is_none());
    }

    #[test]
    fn lexical_normalize_removes_dots() {
        assert_eq!(
            lexical_normalize(Path::new("/a/b/../c/./d")),
            PathBuf::from("/a/c/d")
        );
        assert_eq!(
            lexical_normalize(Path::new("a/../../b")),
            PathBuf::from("../b")
        );
    }

    /// A valid 1x1 PNG: image files must pass `image_problem`.
    const TINY_PNG_B64: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAACXBIWXMAAA7EAAAOxAGVKw4bAAAADElEQVQImWNgYGAAAAAEAAGjChXjAAAAAElFTkSuQmCC";

    fn tiny_png() -> Vec<u8> {
        decode_data_uri(&format!("data:image/png;base64,{TINY_PNG_B64}"))
            .unwrap()
            .1
    }

    fn setup() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().canonicalize().unwrap();
        let base = root.join("base");
        let outside = root.join("outside");
        fs::create_dir_all(base.join("img")).unwrap();
        fs::create_dir_all(&outside).unwrap();
        fs::write(base.join("img/a.png"), tiny_png()).unwrap();
        fs::write(outside.join("secret.png"), tiny_png()).unwrap();
        (d, base, outside)
    }

    #[test]
    fn chroot_allows_files_inside_base() {
        let (_d, base, _) = setup();
        let p = Policy::new(Some(&base), &[]);
        let loc = p.locate("img/a.png", p.base.as_deref()).unwrap();
        assert_eq!(loc.canonical, base.join("img/a.png"));
        assert!(p.locate("./img/../img/a.png", p.base.as_deref()).is_ok());
        assert!(p
            .locate(base.join("img/a.png").to_str().unwrap(), p.base.as_deref())
            .is_ok());
    }

    #[test]
    fn chroot_refuses_dotdot_traversal() {
        let (_d, base, _) = setup();
        let p = Policy::new(Some(&base), &[]);
        let e = p
            .locate("../outside/secret.png", p.base.as_deref())
            .unwrap_err();
        assert_eq!(e.code, "asset_outside_chroot");
        let e = p
            .locate("img/../../outside/secret.png", p.base.as_deref())
            .unwrap_err();
        assert_eq!(e.code, "asset_outside_chroot");
    }

    #[test]
    fn chroot_refuses_absolute_paths_outside() {
        let (_d, base, outside) = setup();
        let p = Policy::new(Some(&base), &[]);
        let e = p
            .locate(
                outside.join("secret.png").to_str().unwrap(),
                p.base.as_deref(),
            )
            .unwrap_err();
        assert_eq!(e.code, "asset_outside_chroot");
    }

    #[cfg(unix)]
    #[test]
    fn chroot_refuses_symlink_escape() {
        let (_d, base, outside) = setup();
        std::os::unix::fs::symlink(outside.join("secret.png"), base.join("img/link.png")).unwrap();
        std::os::unix::fs::symlink(&outside, base.join("dirlink")).unwrap();
        let p = Policy::new(Some(&base), &[]);
        assert_eq!(
            p.locate("img/link.png", p.base.as_deref())
                .unwrap_err()
                .code,
            "asset_outside_chroot"
        );
        assert_eq!(
            p.locate("dirlink/secret.png", p.base.as_deref())
                .unwrap_err()
                .code,
            "asset_outside_chroot"
        );
    }

    #[cfg(unix)]
    #[test]
    fn symlink_inside_the_chroot_is_fine() {
        let (_d, base, _) = setup();
        std::os::unix::fs::symlink(base.join("img/a.png"), base.join("alias.png")).unwrap();
        let p = Policy::new(Some(&base), &[]);
        assert_eq!(
            p.locate("alias.png", p.base.as_deref()).unwrap().canonical,
            base.join("img/a.png")
        );
    }

    #[test]
    fn extra_chroot_directories_extend_the_allowed_set() {
        let (_d, base, outside) = setup();
        let p = Policy::new(Some(&base), std::slice::from_ref(&outside));
        assert!(p.locate("../outside/secret.png", p.base.as_deref()).is_ok());
    }

    #[test]
    fn missing_files_and_missing_base() {
        let (_d, base, outside) = setup();
        let p = Policy::new(Some(&base), &[]);
        assert_eq!(
            p.locate("nope.png", p.base.as_deref()).unwrap_err().code,
            "asset_not_found"
        );
        assert_eq!(
            p.locate("img", p.base.as_deref()).unwrap_err().code,
            "asset_not_found",
            "directories are not assets"
        );
        let none = Policy::new(None, &[]);
        assert_eq!(
            none.locate("a.png", None).unwrap_err().code,
            "asset_not_found"
        );
        assert_eq!(
            none.locate(outside.join("secret.png").to_str().unwrap(), None)
                .unwrap_err()
                .code,
            "asset_outside_chroot"
        );
    }

    fn run(html: &str, p: &Policy) -> (String, AssetBundle) {
        let mut b = AssetBundle::new();
        let out = prepare(html.to_string(), p, &mut b, false, &RemoteConfig::default());
        (out, b)
    }

    #[test]
    fn img_and_css_urls_are_registered_verbatim() {
        let (_d, base, _) = setup();
        let p = Policy::new(Some(&base), &[]);
        let html = r#"<html><head><style>.x{background:url("img/a.png")}</style></head><body><img src="img/a.png"><div style="background:url(./img/a.png)"></div></body></html>"#;
        let (out, bundle) = run(html, &p);
        assert_eq!(out, html, "nothing to rewrite, document must be untouched");
        assert!(bundle.get_image("img/a.png").is_some());
        assert!(bundle.get_image("./img/a.png").is_some());
    }

    #[test]
    fn missing_asset_is_skipped_not_fatal() {
        let (_d, base, _) = setup();
        let p = Policy::new(Some(&base), &[]);
        let (out, bundle) = run(
            r#"<img src="nope.png"><img src="../outside/secret.png">"#,
            &p,
        );
        assert!(bundle.get_image("nope.png").is_none());
        assert!(bundle.get_image("../outside/secret.png").is_none());
        assert!(out.contains("nope.png"));
    }

    #[test]
    fn remote_urls_are_never_registered() {
        let (_d, base, _) = setup();
        let p = Policy::new(Some(&base), &[]);
        let (_, bundle) = run(
            r#"<img src="https://x.test/a.png"><div style="background:url(//x.test/b.png)"></div>"#,
            &p,
        );
        assert!(bundle.images.is_empty());
    }

    #[test]
    fn link_stylesheet_is_inlined_and_its_urls_resolved_against_the_stylesheet() {
        let (_d, base, _) = setup();
        fs::create_dir_all(base.join("css")).unwrap();
        fs::write(
            base.join("css/app.css"),
            "h1{color:red}\n.logo{background:url(../img/a.png)}\n",
        )
        .unwrap();
        let p = Policy::new(Some(&base), &[]);
        let html = r#"<!doctype html><html><head><link rel="stylesheet" href="css/app.css" media="print"></head><body><h1>x</h1></body></html>"#;
        let (out, bundle) = run(html, &p);
        assert!(!out.contains("<link"), "{out}");
        assert!(out.contains("<style media=\"print\">"), "{out}");
        assert!(out.contains("h1{color:red}"));
        assert!(
            out.contains("url(\"img/a.png\")"),
            "url must be rewritten relative to the base: {out}"
        );
        assert!(bundle.get_image("img/a.png").is_some());
    }

    #[test]
    fn link_outside_chroot_is_left_alone() {
        let (_d, base, outside) = setup();
        fs::write(outside.join("evil.css"), "body{color:red}").unwrap();
        let p = Policy::new(Some(&base), &[]);
        let html = r#"<html><head><link rel="stylesheet" href="../outside/evil.css"></head><body></body></html>"#;
        let (out, _) = run(html, &p);
        assert!(out.contains("<link"), "refused links are not inlined");
        assert!(!out.contains("color:red"));
    }

    #[test]
    fn link_without_stylesheet_rel_is_ignored() {
        let (_d, base, _) = setup();
        fs::write(base.join("x.css"), "a{}").unwrap();
        let p = Policy::new(Some(&base), &[]);
        let html = r#"<html><head><link rel="icon" href="x.css"></head><body></body></html>"#;
        let (out, _) = run(html, &p);
        assert_eq!(out, html);
    }

    #[test]
    fn data_uri_images_are_swapped_for_registered_names() {
        let (_d, base, _) = setup();
        let p = Policy::new(Some(&base), &[]);
        let html = format!(
            r#"<html><body><img src="data:image/png;base64,{TINY_PNG_B64}"><div style="background:url('data:image/png;base64,{TINY_PNG_B64}')"></div></body></html>"#
        );
        let html = html.as_str();
        let (out, bundle) = run(html, &p);
        assert!(!out.contains("data:image"), "{out}");
        assert_eq!(bundle.images.len(), 1, "same bytes, one registration");
        let key = bundle.images.keys().next().unwrap();
        assert!(out.contains(key.as_str()));
    }

    #[test]
    fn document_without_assets_is_not_parsed() {
        assert!(!may_reference_assets(
            "<html><body><table><tr><td>x</td></tr></table></body></html>",
            false
        ));
        assert!(may_reference_assets("<IMG SRC=x>", false));
        assert!(may_reference_assets(
            "<style>a{background:URL(x)}</style>",
            false
        ));
        assert!(may_reference_assets("<link rel=stylesheet href=x>", false));
    }

    /// Smallest valid JPEG header: SOI, SOF0 with the given size, EOI.
    fn jpeg(w: u16, h: u16) -> Vec<u8> {
        let mut v = vec![0xFF, 0xD8, 0xFF, 0xC0, 0x00, 0x11, 0x08];
        v.extend_from_slice(&h.to_be_bytes());
        v.extend_from_slice(&w.to_be_bytes());
        v.extend_from_slice(&[
            0x03, 0x01, 0x22, 0x00, 0x02, 0x11, 0x01, 0x03, 0x11, 0x01, 0xFF, 0xD9,
        ]);
        v
    }

    #[test]
    fn jpeg_gets_aspect_ratio_and_intrinsic_width_only_when_missing() {
        let (_d, base, _) = setup();
        fs::write(base.join("p.jpg"), jpeg(640, 400)).unwrap();
        let p = Policy::new(Some(&base), &[]);

        let (out, _) = run(r#"<img src="p.jpg">"#, &p);
        // Only the width is added (a hint, so `max-width` still scales the height in proportion).
        assert!(
            out.contains("aspect-ratio:640/400")
                && out.contains(r#"width="640""#)
                && !out.contains(r#"height=""#),
            "{out}"
        );

        // CSS width only: aspect-ratio is the part that fixes it; the width attribute is added because both are missing.
        let (out, _) = run(r#"<img src="p.jpg" style="width:300px">"#, &p);
        assert!(out.contains("width:300px;aspect-ratio:640/400"), "{out}");

        // Author attributes are never replaced, and a lone attribute does not get its twin.
        let (out, _) = run(r#"<img src="p.jpg" width="100">"#, &p);
        assert!(
            out.contains(r#"width="100""#) && !out.contains(r#"height=""#),
            "{out}"
        );
        let (out, _) = run(r#"<img src="p.jpg" width="100" height="50">"#, &p);
        assert!(
            out.contains(r#"width="100""#)
                && out.contains(r#"height="50""#)
                && !out.contains(r#"width="640""#),
            "{out}"
        );

        // An author aspect-ratio is kept.
        let (out, _) = run(r#"<img src="p.jpg" style="aspect-ratio: 1 / 1">"#, &p);
        assert!(!out.contains("640/400"), "{out}");
    }

    #[test]
    fn system_fonts_scan_registers_fonts_from_the_configured_directories() {
        let d = tempfile::tempdir().unwrap();
        let sub = d.path().join("truetype/pacifico");
        fs::create_dir_all(&sub).unwrap();
        let font = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/assets/Pacifico-Regular.ttf");
        fs::copy(&font, sub.join("Pacifico-Regular.ttf")).unwrap();
        fs::write(sub.join("README.txt"), "not a font").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(sub.join("Pacifico-Regular.ttf"), d.path().join("alias.ttf"))
            .unwrap();
        std::env::set_var("HTMLPDF_SYSTEM_FONT_DIRS", d.path());
        let mut b = AssetBundle::new();
        assert_eq!(
            register_system_fonts(&mut b),
            1,
            "one file, the symlink to it is not registered twice"
        );
        assert_eq!(b.fonts.len(), 1);
        std::env::remove_var("HTMLPDF_SYSTEM_FONT_DIRS");
    }

    #[test]
    fn png_is_left_alone() {
        let (_d, base, _) = setup();
        let p = Policy::new(Some(&base), &[]);
        let html = r#"<img src="img/a.png" style="width:10px">"#;
        let (out, _) = run(html, &p);
        assert_eq!(out, html);
    }
}
