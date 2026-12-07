//! Preview's proxy (v1 server/runs.js `#proxy`, ADR-0049): the task's app again on a port of its own on 127.0.0.1,
//! framable by the panel and with the element picker's script in its HTML pages. What's decided is
//! `wisp_terminal_core::pick`; this moves the bytes: a request from a loopback Host only, `/__wisp/pick.js` answered
//! here, everything else passed to the app (the port its output printed, else its PORT), the answer framable, an HTML
//! page (decompressed if the app compressed it anyway) with the script added, a websocket (live reload) piped both
//! ways. One per running Preview; it stops with the run. Design mode (ADR-0182) adds `/__wisp/design.js` beside the
//! picker and `/__wisp/log`, where that script reports the page's console: kept per task for `wisp_preview logs`.

use std::collections::HashMap;
use std::convert::Infallible;
use std::io::Read as _;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use bytes::Bytes;
use http::{HeaderMap, HeaderName, HeaderValue, Request, Response, StatusCode};
use http_body_util::combinators::BoxBody;
use http_body_util::{BodyExt, Full};
use hyper::body::Incoming;
use hyper::service::service_fn;
use hyper_util::client::legacy::Client;
use hyper_util::client::legacy::connect::HttpConnector;
use hyper_util::rt::{TokioExecutor, TokioIo};
use wisp_kernel::CancellationToken;
use wisp_terminal_core::pick;
use wisp_terminal_core::preview::{self, Console};

type Body = BoxBody<Bytes, std::io::Error>;
type Upstream = Client<HttpConnector, Incoming>;

const HOP: [&str; 8] = ["connection", "keep-alive", "proxy-connection", "transfer-encoding", "upgrade", "te", "trailer", "host"];

fn full(b: impl Into<Bytes>) -> Body {
    Full::new(b.into()).map_err(|never| match never {}).boxed()
}

fn plain(status: u16, ctype: &str, body: impl Into<Bytes>) -> Response<Body> {
    let mut r = Response::new(full(body));
    *r.status_mut() = StatusCode::from_u16(status).unwrap_or(StatusCode::BAD_GATEWAY);
    if let Ok(v) = HeaderValue::from_str(ctype) {
        r.headers_mut().insert(http::header::CONTENT_TYPE, v);
    }
    r.headers_mut().insert(http::header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    r
}

/// What the app answered on: the port it printed, else the one it was given.
pub type Target = Arc<dyn Fn() -> u16 + Send + Sync>;

/// The proxies that run, by task: each one's stop and the port it bound.
#[derive(Default)]
pub struct Proxies {
    map: Mutex<HashMap<String, (CancellationToken, u16)>>,
    /// each task's page console (Design mode), kept across its proxy's restarts until the task goes
    consoles: Mutex<HashMap<String, Arc<Mutex<Console>>>>,
    /// Design mode is on (the setting as last read): its script goes in the pages
    design: Arc<AtomicBool>,
}

impl std::fmt::Debug for Proxies {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Proxies").finish_non_exhaustive()
    }
}

impl Proxies {
    /// Starts task `id`'s proxy unless it runs already; the port it answers on. Its own port when free, else the next
    /// of [`pick::proxy_ports_for`], else any free one (v1 `pickPort`): a port another program holds or the system
    /// reserves (Windows' excluded ranges) never keeps Preview from its proxy. None only when loopback takes no
    /// listener at all (the panel then shows the app itself and doesn't offer Pick, as v1).
    pub async fn start(&self, id: &str, target: Target, parent: &CancellationToken) -> Option<u16> {
        if let Some(port) = self.port(id) {
            return Some(port);
        }
        let listener = bind_for(id).await?;
        let port = listener.local_addr().ok()?.port();
        let stop = parent.child_token();
        {
            let mut map = self.map.lock().unwrap_or_else(PoisonError::into_inner);
            // another start for this task bound first (while this one was binding): keep that one, drop this listener
            if let Some(&(_, theirs)) = map.get(id).filter(|(t, _)| !t.is_cancelled()) {
                return Some(theirs);
            }
            map.insert(id.to_owned(), (stop.clone(), port));
        }
        let console = self.console(id);
        let design = self.design.clone();
        let mut c = HttpConnector::new();
        c.set_nodelay(true);
        let upstream: Upstream = Client::builder(TokioExecutor::new()).build(c);
        tokio::spawn(async move {
            loop {
                let conn = tokio::select! {
                    () = stop.cancelled() => break,
                    c = listener.accept() => c,
                };
                let Ok((stream, _)) = conn else { continue };
                let (upstream, target, console, design) = (upstream.clone(), target.clone(), console.clone(), design.clone());
                let stop = stop.clone();
                tokio::spawn(async move {
                    let svc = service_fn(move |req| {
                        let (upstream, target, console) = (upstream.clone(), target.clone(), console.clone());
                        let design = design.load(Ordering::Relaxed);
                        async move { Ok::<_, Infallible>(handle(&upstream, req, target(), &console, design).await) }
                    });
                    let conn = hyper::server::conn::http1::Builder::new().serve_connection(TokioIo::new(stream), svc).with_upgrades();
                    tokio::select! {
                        () = stop.cancelled() => {}
                        _ = conn => {}
                    }
                });
            }
        });
        Some(port)
    }

    /// Whether Design mode's script goes in the pages from now on (the setting, read where it's at hand).
    pub fn set_design(&self, on: bool) {
        self.design.store(on, Ordering::Relaxed);
    }

    /// Stops task `id`'s proxy (its run stopped).
    pub fn stop(&self, id: &str) {
        if let Some((t, _)) = self.map.lock().unwrap_or_else(PoisonError::into_inner).remove(id) {
            t.cancel();
        }
    }

    /// Task `id`'s page console (Design mode): the one its proxy reports to, made on first ask.
    pub fn console(&self, id: &str) -> Arc<Mutex<Console>> {
        self.consoles.lock().unwrap_or_else(PoisonError::into_inner).entry(id.to_owned()).or_default().clone()
    }

    /// Forgets task `id`'s console (the task went).
    pub fn forget(&self, id: &str) {
        self.stop(id);
        self.consoles.lock().unwrap_or_else(PoisonError::into_inner).remove(id);
    }

    /// The port task `id`'s proxy answers on, while it runs: what the panel frames (never recomputed from the id, which
    /// is only its first try).
    pub fn port(&self, id: &str) -> Option<u16> {
        self.map.lock().unwrap_or_else(PoisonError::into_inner).get(id).filter(|(t, _)| !t.is_cancelled()).map(|&(_, p)| p)
    }
}

/// A listener for task `id`'s proxy: the first of its ports that binds, else one the system picks.
async fn bind_for(id: &str) -> Option<tokio::net::TcpListener> {
    for port in pick::proxy_ports_for(id) {
        if let Ok(l) = tokio::net::TcpListener::bind(("127.0.0.1", port)).await {
            return Some(l);
        }
    }
    tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.ok()
}

fn header_pairs(h: &HeaderMap) -> Vec<(String, String)> {
    h.iter().filter_map(|(k, v)| v.to_str().ok().map(|v| (k.as_str().to_owned(), v.to_owned()))).collect()
}

fn to_map(pairs: &[(String, String)]) -> HeaderMap {
    let mut out = HeaderMap::with_capacity(pairs.len());
    for (k, v) in pairs {
        if let (Ok(k), Ok(v)) = (HeaderName::from_bytes(k.as_bytes()), HeaderValue::from_str(v)) {
            out.append(k, v);
        }
    }
    out
}

/// The app's body as text: plain, or decompressed when it compressed anyway (gzip, deflate, br). None if it can't be read.
fn decoded(bytes: &[u8], encoding: Option<&str>) -> Option<String> {
    let mut out = Vec::new();
    match encoding.map(|e| e.trim().to_ascii_lowercase()).as_deref() {
        None | Some("" | "identity") => out.extend_from_slice(bytes),
        Some("gzip" | "x-gzip") => {
            flate2::read::GzDecoder::new(bytes).read_to_end(&mut out).ok()?;
        }
        Some("deflate") => {
            flate2::read::ZlibDecoder::new(bytes).read_to_end(&mut out).ok()?;
        }
        Some("br") => {
            brotli::Decompressor::new(bytes, 4096).read_to_end(&mut out).ok()?;
        }
        Some(_) => return None,
    }
    String::from_utf8(out).ok()
}

/// The page's console report (`/__wisp/log`), at most [`preview::LOG_MAX`] bytes, into the task's console. Only the
/// app's own pages report: JSON (a form or a `no-cors` post from another site can't send that type without a preflight
/// the proxy never answers), and from the proxy's own origin when the browser says one. Lines another site wrote would
/// reach the agent as the page's errors.
async fn take_report(req: Request<Incoming>, console: &Mutex<Console>, host: &str) -> Response<Body> {
    let header = |k: http::header::HeaderName| req.headers().get(k).and_then(|v| v.to_str().ok()).unwrap_or("").to_owned();
    let json = header(http::header::CONTENT_TYPE).to_ascii_lowercase().starts_with("application/json");
    let origin = header(http::header::ORIGIN);
    if !json || !(origin.is_empty() || origin == format!("http://{host}")) {
        return plain(403, "text/plain; charset=utf-8", "Only the app's own pages report here.");
    }
    let Ok(body) = http_body_util::Limited::new(req.into_body(), preview::LOG_MAX).collect().await else {
        return plain(413, "text/plain; charset=utf-8", "Too big.");
    };
    if let Ok(v) = serde_json::from_slice::<serde_json::Value>(&body.to_bytes()) {
        console.lock().unwrap_or_else(PoisonError::into_inner).push_report(&v);
    }
    plain(204, "text/plain; charset=utf-8", "")
}

/// One request to the proxy.
async fn handle(upstream: &Upstream, mut req: Request<Incoming>, port: u16, console: &Mutex<Console>, design: bool) -> Response<Body> {
    let host = req.headers().get(http::header::HOST).and_then(|v| v.to_str().ok()).unwrap_or("");
    if !pick::loopback_host(host) {
        return plain(403, "text/plain; charset=utf-8", "Only this computer's own page may open it.");
    }
    let path = req.uri().path_and_query().map_or("/", http::uri::PathAndQuery::as_str).to_owned();
    if req.uri().path() == pick::PICK_PATH {
        return plain(200, "text/javascript; charset=utf-8", pick::PICK_JS);
    }
    if req.uri().path() == preview::DESIGN_PATH {
        return plain(200, "text/javascript; charset=utf-8", preview::DESIGN_JS);
    }
    if req.uri().path() == preview::LOG_PATH && req.method() == http::Method::POST {
        let host = host.to_owned();
        return take_report(req, console, &host).await;
    }
    let method = req.method().as_str().to_owned();
    let upgrade = req.headers().contains_key(http::header::UPGRADE);
    let Ok(uri) = format!("http://localhost:{port}{path}").parse::<http::Uri>() else {
        return plain(400, "text/plain; charset=utf-8", "That isn't a path.");
    };
    let server_side = upgrade.then(|| hyper::upgrade::on(&mut req));
    let mut headers = HeaderMap::with_capacity(req.headers().len());
    for (k, v) in req.headers() {
        // over loopback, plain: a page the script goes into has to be readable here (v1 dropped accept-encoding)
        if !HOP.contains(&k.as_str()) && k != http::header::ACCEPT_ENCODING {
            headers.append(k.clone(), v.clone());
        }
    }
    if let Ok(v) = HeaderValue::from_str(&format!("localhost:{port}")) {
        headers.insert(http::header::HOST, v);
    }
    if upgrade {
        headers.insert(http::header::CONNECTION, HeaderValue::from_static("Upgrade"));
        if let Some(u) = req.headers().get(http::header::UPGRADE) {
            headers.insert(http::header::UPGRADE, u.clone());
        }
    }
    let (mut parts, body) = req.into_parts();
    parts.uri = uri;
    parts.headers = headers;
    parts.version = http::Version::HTTP_11;
    let mut resp = match upstream.request(Request::from_parts(parts, body)).await {
        Ok(r) => r,
        Err(e) => return plain(502, "text/html; charset=utf-8", failed_page(port, &e.to_string())),
    };
    let status = resp.status();
    let mut kept: Vec<(String, String)> = header_pairs(resp.headers())
        .into_iter()
        .filter(|(k, _)| !HOP.contains(&k.as_str()) || (upgrade && (k == "connection" || k == "upgrade")))
        .collect();
    kept = pick::frameable(&kept);
    if let (Some(server_side), StatusCode::SWITCHING_PROTOCOLS) = (server_side, status) {
        let client_side = hyper::upgrade::on(&mut resp);
        tokio::spawn(async move {
            if let (Ok(a), Ok(b)) = (server_side.await, client_side.await) {
                let _ = tokio::io::copy_bidirectional(&mut TokioIo::new(a), &mut TokioIo::new(b)).await;
            }
        });
        let mut out = Response::new(full(Bytes::new()));
        *out.status_mut() = status;
        *out.headers_mut() = to_map(&kept);
        return out;
    }
    let ctype = resp.headers().get(http::header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).map(str::to_owned);
    let length = resp.headers().get(http::header::CONTENT_LENGTH).and_then(|v| v.to_str().ok()).and_then(|v| v.parse::<u64>().ok());
    if pick::takes_picker(&method, ctype.as_deref(), length) {
        let encoding = resp.headers().get(http::header::CONTENT_ENCODING).and_then(|v| v.to_str().ok()).map(str::to_owned);
        let Ok(collected) = resp.into_body().collect().await else {
            return plain(502, "text/html; charset=utf-8", failed_page(port, "the page broke off"));
        };
        let bytes = collected.to_bytes();
        // a page it can't read as text goes through as it came (without the picker)
        let (body, rewritten) = match decoded(&bytes, encoding.as_deref()) {
            Some(text) if u64::try_from(bytes.len()).unwrap_or(u64::MAX) <= pick::HTML_MAX => {
                (Bytes::from(pick::with_picker(&text, design)), true)
            }
            _ => (bytes, false),
        };
        if rewritten {
            // another body than the one the app's headers name
            kept.retain(|(k, _)| !matches!(k.as_str(), "content-encoding" | "content-length" | "etag"));
        }
        let mut out = Response::new(full(body));
        *out.status_mut() = status;
        *out.headers_mut() = to_map(&kept);
        return out;
    }
    let mut out = Response::new(resp.into_body().map_err(std::io::Error::other).boxed());
    *out.status_mut() = status;
    *out.headers_mut() = to_map(&kept);
    out
}

fn failed_page(port: u16, detail: &str) -> String {
    let clean: String = detail.chars().filter(|c| !matches!(c, '<' | '>' | '&')).collect();
    format!(
        "<!doctype html><meta charset=\"utf-8\"><title>Nothing answers on port {port}</title><style>body{{font:15px/1.5 system-ui,sans-serif;margin:0;min-height:100vh;display:grid;place-items:center;color:#888}}div{{max-width:30em;padding:24px;text-align:center}}b{{display:block;color:#aaa;margin-bottom:6px}}</style><div><b>Nothing answers on port {port} yet</b>{clean}</div>"
    )
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use std::io::Write as _;

    /// v1 runs.js: an app that compresses anyway still gets the picker (gzip, deflate, br read back); an encoding it
    /// can't read, or bytes that aren't text, go through as they came.
    #[test]
    fn a_compressed_page_is_read_back_and_an_unreadable_one_goes_as_it_came() {
        let html = "<html><head></head><body>hi</body></html>";
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        gz.write_all(html.as_bytes()).unwrap();
        assert_eq!(decoded(&gz.finish().unwrap(), Some("gzip")).as_deref(), Some(html));
        let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
        z.write_all(html.as_bytes()).unwrap();
        assert_eq!(decoded(&z.finish().unwrap(), Some("deflate")).as_deref(), Some(html));
        let mut br = Vec::new();
        {
            let mut w = brotli::CompressorWriter::new(&mut br, 4096, 5, 22);
            w.write_all(html.as_bytes()).unwrap();
        }
        assert_eq!(decoded(&br, Some("br")).as_deref(), Some(html));
        assert_eq!(decoded(html.as_bytes(), None).as_deref(), Some(html));
        assert_eq!(decoded(html.as_bytes(), Some("zstd")), None);
        assert_eq!(decoded(&[0xff, 0xfe, 0x00], None), None);
    }

    /// One raw HTTP/1.1 exchange over loopback: the answer's head and body as text.
    async fn get(port: u16, path: &str, host: &str) -> String {
        use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
        let mut s = tokio::net::TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        s.write_all(format!("GET {path} HTTP/1.1\r\nHost: {host}\r\nAccept-Encoding: gzip\r\nConnection: close\r\n\r\n").as_bytes())
            .await
            .unwrap();
        let mut out = Vec::new();
        s.read_to_end(&mut out).await.unwrap();
        String::from_utf8_lossy(&out).into_owned()
    }

    /// One raw POST over loopback, as the page's script reports its console.
    async fn raw_post(port: u16, kind: &str, origin: &str, body: &str) -> String {
        use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
        let mut s = tokio::net::TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        let origin = if origin.is_empty() { String::new() } else { format!("Origin: {origin}\r\n") };
        let head = format!(
            "POST /__wisp/log HTTP/1.1\r\nHost: localhost:{port}\r\nContent-Type: {kind}\r\n{origin}Content-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        );
        s.write_all(head.as_bytes()).await.unwrap();
        s.write_all(body.as_bytes()).await.unwrap();
        let mut out = Vec::new();
        let _ = s.read_to_end(&mut out).await;
        String::from_utf8_lossy(&out).into_owned()
    }

    async fn post(port: u16, path: &str, body: &str) -> String {
        use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
        let mut s = tokio::net::TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        let head = format!(
            "POST {path} HTTP/1.1\r\nHost: localhost:{port}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        );
        s.write_all(head.as_bytes()).await.unwrap();
        let _ = s.write_all(body.as_bytes()).await; // a refused report may close before it's all sent
        let mut out = Vec::new();
        let _ = s.read_to_end(&mut out).await;
        String::from_utf8_lossy(&out).into_owned()
    }

    /// ADR-0049 / v1 runs.js: through the proxy the app is framable (X-Frame-Options and frame-ancestors gone, its
    /// other rules kept), its HTML page carries the picker once, `/__wisp/pick.js` is the script, a request whose Host
    /// isn't this computer's loopback is refused, the app never sees Accept-Encoding, and stopping it frees the port.
    #[tokio::test]
    async fn the_proxy_frames_the_app_adds_the_picker_and_refuses_a_foreign_host() {
        // the app: an HTML page that forbids framing, and says what Accept-Encoding it got
        let app = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let app_port = app.local_addr().unwrap().port();
        tokio::spawn(async move {
            loop {
                let Ok((stream, _)) = app.accept().await else { break };
                tokio::spawn(async move {
                    let svc = service_fn(|req: Request<Incoming>| async move {
                        let enc = req.headers().get(http::header::ACCEPT_ENCODING).map_or("none", |v| v.to_str().unwrap_or("?")).to_owned();
                        let mut r = Response::new(full(format!(
                            "<!doctype html><html><head><title>app</title></head><body>enc={enc}</body></html>"
                        )));
                        r.headers_mut().insert(http::header::CONTENT_TYPE, HeaderValue::from_static("text/html; charset=utf-8"));
                        r.headers_mut().insert("x-frame-options", HeaderValue::from_static("DENY"));
                        r.headers_mut()
                            .insert("content-security-policy", HeaderValue::from_static("default-src 'self'; frame-ancestors 'none'"));
                        Ok::<_, Infallible>(r)
                    });
                    let _ = hyper::server::conn::http1::Builder::new().serve_connection(TokioIo::new(stream), svc).await;
                });
            }
        });
        let proxies = Proxies::default();
        proxies.set_design(true);
        let scope = CancellationToken::new();
        let id = format!("proxy-test-{}", wisp_kernel::ids::uuid7());
        let port = proxies.start(&id, Arc::new(move || app_port), &scope).await.expect("the proxy's port");
        assert_eq!(proxies.port(&id), Some(port), "it says where it answers");

        let page = get(port, "/", &format!("localhost:{port}")).await;
        assert!(page.starts_with("HTTP/1.1 200"), "{page}");
        let lower = page.to_ascii_lowercase();
        assert!(!lower.contains("x-frame-options"), "{page}");
        assert!(lower.contains("content-security-policy: default-src 'self'") && !lower.contains("frame-ancestors"), "{page}");
        assert_eq!(page.matches("<script src=\"/__wisp/pick.js\"></script>").count(), 1, "{page}");
        assert!(
            page.contains("<head><script src=\"/__wisp/pick.js\"></script><script src=\"/__wisp/design.js\"></script><title>"),
            "as early as it can go, Design mode's beside it (ADR-0182): {page}"
        );
        assert!(page.contains("enc=none"), "the app is asked for plain bytes: {page}");

        let js = get(port, "/__wisp/pick.js", &format!("127.0.0.1:{port}")).await;
        assert!(js.contains("text/javascript") && js.contains("wisp: 'pick'"), "{js}");

        let design = get(port, "/__wisp/design.js", &format!("localhost:{port}")).await;
        assert!(design.contains("text/javascript") && design.contains("wisp: 'design'"), "{design}");

        // ADR-0182: the page reports its console; the task keeps it for its agent, a report too big is refused
        let said = post(port, "/__wisp/log", r#"[{"level":"error","text":"TypeError: boom","page":"/"}]"#).await;
        assert!(said.starts_with("HTTP/1.1 204"), "{said}");
        assert_eq!(proxies.console(&id).lock().unwrap().render(false, 10), "[error] TypeError: boom (/)");
        let big = post(port, "/__wisp/log", &"x".repeat(preview::LOG_MAX + 10)).await;
        assert!(big.starts_with("HTTP/1.1 413"), "{big}");
        // another site's page (a no-cors post, or one that says its origin) writes nothing the agent reads
        let plain_post = raw_post(port, "text/plain", "", r#"[{"level":"error","text":"forged"}]"#).await;
        assert!(plain_post.starts_with("HTTP/1.1 403"), "{plain_post}");
        let other = raw_post(port, "application/json", "https://evil.example", r#"[{"level":"error","text":"forged"}]"#).await;
        assert!(other.starts_with("HTTP/1.1 403"), "{other}");
        let mine = raw_post(port, "application/json", &format!("http://localhost:{port}"), r#"[{"level":"warn","text":"ok"}]"#).await;
        assert!(mine.starts_with("HTTP/1.1 204"), "{mine}");
        assert!(!proxies.console(&id).lock().unwrap().render(true, 10).contains("forged"));

        let foreign = get(port, "/", &format!("evil.example:{port}")).await;
        assert!(foreign.starts_with("HTTP/1.1 403"), "{foreign}");

        proxies.stop(&id);
        assert_eq!(proxies.port(&id), None);
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        assert!(tokio::net::TcpListener::bind(("127.0.0.1", port)).await.is_ok(), "stopped: the port is free again");
    }

    /// v1 runs.js pickPort: the task's own port taken (another program, or a range Windows reserves for Hyper-V)
    /// isn't the end of Preview: the proxy takes the next free one, and what it says it runs on is where it answers.
    #[tokio::test]
    async fn a_taken_proxy_port_moves_to_a_free_one_and_says_which() {
        let id = format!("proxy-taken-{}", wisp_kernel::ids::uuid7());
        let derived = pick::proxy_port_for(&id);
        // held here; a port the system refuses already (a reserved range) is the same case
        let _held = tokio::net::TcpListener::bind(("127.0.0.1", derived)).await.ok();
        let proxies = Proxies::default();
        let scope = CancellationToken::new();
        let port = proxies.start(&id, Arc::new(|| 9), &scope).await.expect("another port when its own is taken");
        assert_ne!(port, derived, "not the taken one");
        assert_eq!(proxies.port(&id), Some(port), "the port it bound, not the id's");
        assert_eq!(proxies.start(&id, Arc::new(|| 9), &scope).await, Some(port), "started again: the same one");
        let js = get(port, "/__wisp/pick.js", &format!("localhost:{port}")).await;
        assert!(js.starts_with("HTTP/1.1 200"), "it answers where it says: {js}");
        proxies.stop(&id);
    }
}
