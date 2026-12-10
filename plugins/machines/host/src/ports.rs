//! A port on another computer, here (ADR-0205): what a task on a sandbox (or any computer this wisp keeps) serves on
//! its loopback, a dev server or its preview's proxy, loads in this window as `http://localhost:<port>` of this
//! computer, as a local task's does. Every transport carries it, so it works for every sandbox provider: the request
//! goes over the machine's own link (`Channel`), to `/api/machines/port/<port>/<path>` on the wisp there, which passes
//! it to that port on its own loopback.
//!
//! - **There** (the route): the page sees itself at `localhost:<port>` (Host, and a loopback Origin or Referer), and
//!   nothing of the link (its bearer, `x-wisp-*`). Never the wisp's own port (that would skip its checks). A redirect
//!   to `localhost:<port>` stays on the page's own address.
//! - **Here** (`machines.forward`): a listener on this loopback per machine and port, opened the first time and kept
//!   while this wisp runs, on the plugin's scope. It answers only a loopback `Host` (a page on another site can't
//!   rebind a name to it). Whole bodies, both ways: pages and their assets; a websocket (a dev server's live reload)
//!   goes as a socket of its own (`sockets.rs`, ADR-0206).
use std::collections::HashMap;
use std::convert::Infallible;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use bytes::Bytes;
use http_body_util::{BodyExt as _, Full, Limited};
use hyper::body::Incoming;
use hyper::service::service_fn;
use hyper_util::rt::{TokioExecutor, TokioIo};
use wisp_kernel::http::{Request, Response, Route};
use wisp_kernel::{Ctx, Setup, WireError};
use wisp_machines_api::{Body, ChannelRequest};

use crate::{Slot, State, lock, state};

/// The page's own status, carried back: the link always hears 200. A transport reads statuses for itself (the grid's
/// link takes a 401 as its device signed out and closes; an HTTP client follows a redirect), never a page's.
const STATUS: &str = "x-page-status";
/// The path a page is reached at on the wisp that runs it, under `/api`.
const PREFIX: &str = "/machines/port/";
/// The most a request or an answer may carry (a page, a bundle, an upload).
const MAX_BODY: usize = 64 << 20;
/// How long a page has to answer.
const ANSWER_MS: u64 = 60_000;
/// Headers that belong to one hop, never passed on.
const HOP: [&str; 10] = [
    "connection",
    "keep-alive",
    "proxy-connection",
    "transfer-encoding",
    "upgrade",
    "te",
    "trailer",
    "host",
    "http2-settings",
    "content-length",
];
const METHODS: [&str; 7] = ["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS"];
/// The page's own headers that wisp reads for itself on the way (its JSON-only and origin checks on writes): they go
/// under these names, and are the page's own again there. The body goes as an upload (`application/octet-stream`).
const CARRIED: [(&str, &str); 3] = [("content-type", "x-page-content-type"), ("origin", "x-page-origin"), ("referer", "x-page-referer")];

/// The forwards this wisp holds: machine and port there → port here.
pub(crate) type Forwards = Mutex<HashMap<(String, u16), u16>>;

// ---------- there: the wisp that runs the page ----------

/// A port this route may reach: a real one, never the wisp's own.
pub(crate) fn reachable(port: &str, own: Option<u16>) -> Option<u16> {
    let p: u16 = port.parse().ok().filter(|p| *p >= 1)?;
    (Some(p) != own).then_some(p)
}

/// The rest of the path after `/api/machines/port/<port>`, as the page asked for it (its trailing slash kept).
fn rest_of(path: &str, port: u16) -> String {
    let head = format!("/api{PREFIX}{port}");
    let rest = path.strip_prefix(&head).unwrap_or("/");
    if rest.starts_with('/') { rest.to_owned() } else { format!("/{rest}") }
}

fn encode(v: &str) -> String {
    v.bytes()
        .map(|b| if b.is_ascii_alphanumeric() || b"-_.~,:@!$'()*/".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") })
        .collect()
}

fn query_of(q: &[(String, String)]) -> String {
    if q.is_empty() {
        return String::new();
    }
    let parts: Vec<String> = q.iter().map(|(k, v)| if v.is_empty() { encode(k) } else { format!("{}={}", encode(k), encode(v)) }).collect();
    format!("?{}", parts.join("&"))
}

fn loopback_host(host: &str) -> bool {
    let name = host.rsplit_once(':').filter(|(_, p)| p.bytes().all(|b| b.is_ascii_digit())).map_or(host, |(h, _)| h);
    matches!(name, "localhost" | "[::1]") || name.starts_with("127.")
}

/// An `http://<loopback>[:port]` origin (or URL) as the page's own: `http://localhost:<port>`, its path kept.
fn as_own(v: &str, port: u16) -> String {
    let Some(rest) = v.strip_prefix("http://") else { return v.to_owned() };
    let (host, path) = rest.split_once('/').map_or((rest, ""), |(h, p)| (h, p));
    if !loopback_host(host) {
        return v.to_owned();
    }
    if path.is_empty() && !rest.contains('/') { format!("http://localhost:{port}") } else { format!("http://localhost:{port}/{path}") }
}

/// What the page sees of the request: no hop headers, nothing of the link (its bearer, `x-wisp-*`), and itself at
/// `localhost:<port>`.
pub(crate) fn page_headers(h: &[(String, String)], port: u16) -> Vec<(String, String)> {
    let carried = |name: &str| CARRIED.iter().find(|(_, c)| name.eq_ignore_ascii_case(c)).map(|(own, _)| *own);
    let mut out: Vec<(String, String)> = h
        .iter()
        .filter_map(|(k, v)| {
            let k = k.to_ascii_lowercase();
            // the page's own, carried past wisp's checks; what the link itself said for them is not the page's
            if let Some(own) = carried(&k) {
                return Some((own.to_owned(), v.clone()));
            }
            let skip = HOP.contains(&k.as_str())
                || CARRIED.iter().any(|(own, _)| *own == k)
                || k == "authorization"
                || k.starts_with("x-wisp-")
                || k.starts_with("x-forwarded-");
            (!skip).then(|| (k, v.clone()))
        })
        .map(|(k, v)| if k == "origin" || k == "referer" { (k, as_own(&v, port)) } else { (k, v) })
        .collect();
    out.push(("host".into(), format!("localhost:{port}")));
    out
}

/// A redirect to `http://localhost:<port>/x` stays on the page's own address: `/x`.
fn own_location(location: &str, port: u16) -> String {
    for scheme in ["http://", "https://"] {
        for host in [format!("localhost:{port}"), format!("127.0.0.1:{port}")] {
            if let Some(rest) = location.strip_prefix(&format!("{scheme}{host}")) {
                return if rest.is_empty() { "/".into() } else { rest.to_owned() };
            }
        }
    }
    location.to_owned()
}

fn client() -> &'static reqwest::Client {
    static C: OnceLock<reqwest::Client> = OnceLock::new();
    C.get_or_init(|| {
        reqwest::Client::builder().redirect(reqwest::redirect::Policy::none()).no_proxy().build().unwrap_or_else(|_| reqwest::Client::new())
    })
}

/// This wisp's own port, from where its agents reach it.
pub(crate) fn own_port(ctx: &Ctx) -> Option<u16> {
    let acc = ctx.service::<Arc<dyn wisp_runtime_api::points::AgentAccess>>().ok()?;
    let url = acc.url();
    let host = url.split("://").nth(1)?.split('/').next()?;
    host.rsplit_once(':')?.1.parse().ok()
}

fn failed(port: u16, why: &str) -> Response {
    let body = format!(
        "<!doctype html><meta charset=utf-8><title>Nothing on port {port}</title><body style=\"font:14px system-ui;padding:24px\"><p>Nothing answers on port {port} there yet.</p><p style=\"color:#888\">{}</p>",
        why.replace('&', "&amp;").replace('<', "&lt;")
    );
    Response::Bytes {
        status: 200,
        content_type: "text/html; charset=utf-8".into(),
        body: body.into_bytes(),
        headers: vec![(STATUS.into(), "502".into())],
    }
}

async fn to_loopback(ctx: &Ctx, req: Request) -> wisp_kernel::Result<Response> {
    let port = reachable(req.param("port").unwrap_or_default(), own_port(ctx))
        .ok_or_else(|| WireError::invalid("Not a port a page can be on."))?;
    let url = format!("http://127.0.0.1:{port}{}{}", rest_of(&req.path, port), query_of(&req.query));
    let method = reqwest::Method::from_bytes(req.method.as_bytes()).map_err(|e| WireError::invalid(e.to_string()))?;
    let mut b = client().request(method, &url).timeout(Duration::from_millis(ANSWER_MS));
    for (k, v) in page_headers(&req.headers, port) {
        b = b.header(k, v);
    }
    if !req.body.is_empty() {
        b = b.body(req.body);
    }
    let resp = match b.send().await {
        Ok(r) => r,
        Err(e) => return Ok(failed(port, &e.to_string())),
    };
    let status = resp.status().as_u16();
    let mut content_type = String::new();
    let mut headers = Vec::new();
    for (k, v) in resp.headers() {
        let (k, Ok(v)) = (k.as_str(), v.to_str()) else { continue };
        if HOP.contains(&k) {
            continue;
        }
        match k {
            "content-type" => v.clone_into(&mut content_type),
            "location" => headers.push((k.to_owned(), own_location(v, port))),
            _ => headers.push((k.to_owned(), v.to_owned())),
        }
    }
    let body = match resp.bytes().await {
        Ok(b) if b.len() <= MAX_BODY => b.to_vec(),
        Ok(_) => return Ok(failed(port, "The answer is too big to pass on.")),
        Err(e) => return Ok(failed(port, &e.to_string())),
    };
    headers.push((STATUS.to_owned(), status.to_string()));
    Ok(Response::Bytes { status: 200, content_type, body, headers })
}

/// `/api/machines/port/<port>/…`, every method: the caller's link reaching a page on this wisp's loopback. Who may:
/// whoever may call this wisp from another (`machines:call`: the user's own link, never an agent's).
pub(crate) fn register(s: &mut Setup, slot: &Slot) {
    // the page's root too: a trailing `*` binds one segment or more at the edge
    for (method, pattern) in METHODS.into_iter().flat_map(|m| [(m, "/machines/port/:port"), (m, "/machines/port/:port/*")]) {
        let sl = slot.clone();
        s.route(Route {
            method,
            pattern,
            permission: "machines:call",
            doc: false,
            summary: "A page on this computer's loopback, for the computer that keeps it (ADR-0205)",
            raw: false,
            max_body: Some(MAX_BODY),
            handler: Arc::new(move |_ctx, _call, req| {
                let sl = sl.clone();
                Box::pin(async move {
                    let st = state(&sl)?;
                    to_loopback(&st.ctx, req).await
                })
            }),
        });
    }
}

// ---------- here: the wisp that keeps the machine ----------

pub(crate) type Answer = hyper::Response<Full<Bytes>>;

pub(crate) fn plain(status: u16, text: &str) -> Answer {
    let mut r = hyper::Response::new(Full::new(Bytes::from(text.to_owned())));
    *r.status_mut() = http::StatusCode::from_u16(status).unwrap_or(http::StatusCode::BAD_GATEWAY);
    r.headers_mut().insert(http::header::CONTENT_TYPE, http::HeaderValue::from_static("text/plain; charset=utf-8"));
    r
}

/// What a page shows when the wisp on the other computer can't open its ports yet.
fn too_old(name: &str) -> String {
    let name = if name.is_empty() { "that computer" } else { name };
    format!(
        "<!doctype html><meta charset=utf-8><title>Update wisp there</title><body style=\"font:14px system-ui;margin:2rem;color:#888\">\
         <p>The wisp on {} is too old to show its pages here.</p><p>It shows them once it runs this wisp's version or later: update it, then reload.</p>",
        html_escape(name)
    )
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn page(status: u16, html: &str) -> Answer {
    let mut r = plain(status, html);
    r.headers_mut().insert(http::header::CONTENT_TYPE, http::HeaderValue::from_static("text/html; charset=utf-8"));
    r
}

/// The page's headers as the link carries them: no hop headers, nothing of this side's link, and the ones wisp reads
/// for itself under `x-page-*` (the wisp there gives them back, `page_headers`).
pub(crate) fn carried_headers(h: &http::HeaderMap) -> Vec<(String, String)> {
    h.iter()
        .filter(|(k, _)| !HOP.contains(&k.as_str()) && k.as_str() != "authorization" && !k.as_str().starts_with("x-wisp-"))
        .filter_map(|(k, v)| {
            let v = v.to_str().ok()?.to_owned();
            let k = k.as_str();
            Some((CARRIED.iter().find(|(own, _)| *own == k).map_or(k, |(_, c)| *c).to_owned(), v))
        })
        .collect()
}

/// One request to a forward: through the machine's link, to its port there.
async fn through(st: &State, id: &str, port: u16, req: hyper::Request<Incoming>) -> Answer {
    let host = req.headers().get(http::header::HOST).and_then(|v| v.to_str().ok()).unwrap_or("");
    if !loopback_host(host) {
        return plain(403, "Only this computer's own pages may open it.");
    }
    // a websocket (a dev server's live reload): a socket of its own over the link (sockets.rs)
    if crate::sockets::is_socket(req.headers()) {
        return crate::sockets::here(st, id, port, req).await;
    }
    let method = req.method().as_str().to_owned();
    let path = req.uri().path_and_query().map_or("/", http::uri::PathAndQuery::as_str).to_owned();
    let mut headers = carried_headers(req.headers());
    headers.push(("content-type".into(), "application/octet-stream".into()));
    let Ok(body) = Limited::new(req.into_body(), MAX_BODY).collect().await.map(http_body_util::Collected::to_bytes) else {
        return plain(413, "Too big.");
    };
    let _ = crate::manager::secret_of(st, id).await;
    let ch = match st.channel(id) {
        Ok(ch) => ch,
        Err(e) => return plain(502, &e.to_string()),
    };
    let creq = ChannelRequest {
        method,
        path: format!("{PREFIX}{port}{path}"),
        headers,
        body: if body.is_empty() { Body::Empty } else { Body::Bytes(body.to_vec()) },
        timeout_ms: Some(ANSWER_MS + 5_000),
        passive: false,
    };
    let resp = match ch.request(creq).await {
        Ok(r) => r,
        Err(e) => return plain(502, &e.message),
    };
    // the page's own status when the wisp there passed it on; else the wisp's own answer: it refused, or it is one
    // from before this route (a sandbox on an older wisp answers 404), which a page says in words, not JSON
    let Some(status) = resp.header(STATUS).and_then(|v| v.parse::<u16>().ok()) else {
        if resp.status == 404 {
            return page(502, &too_old(&st.peer(id).map(|p| p.name).unwrap_or_default()));
        }
        return plain(resp.status, &String::from_utf8_lossy(&resp.bytes(64 << 10).await));
    };
    let headers = resp.headers.clone();
    let bytes = resp.bytes(MAX_BODY).await;
    let mut out = hyper::Response::new(Full::new(Bytes::from(bytes)));
    *out.status_mut() = http::StatusCode::from_u16(status).unwrap_or(http::StatusCode::BAD_GATEWAY);
    for (k, v) in headers {
        if HOP.contains(&k.to_ascii_lowercase().as_str()) || k.eq_ignore_ascii_case(STATUS) {
            continue;
        }
        if let (Ok(k), Ok(v)) = (http::HeaderName::from_bytes(k.as_bytes()), http::HeaderValue::from_str(&v)) {
            out.headers_mut().append(k, v);
        }
    }
    out
}

/// The port here that reaches `port` on machine `id`: the one already open, else a new listener on this loopback.
pub(crate) async fn forward(st: &Arc<State>, id: &str, port: u16) -> Result<u16, WireError> {
    st.peer(id).map_err(WireError::from)?;
    if port == 0 {
        return Err(WireError::invalid("Not a port a page can be on."));
    }
    if let Some(p) = lock(&st.forwards).get(&(id.to_owned(), port)) {
        return Ok(*p);
    }
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.map_err(|e| WireError::unavailable(e.to_string()))?;
    let here = listener.local_addr().map_err(|e| WireError::unavailable(e.to_string()))?.port();
    {
        let mut f = lock(&st.forwards);
        // two opened at once: the first one's port, this listener dropped
        if let Some(p) = f.get(&(id.to_owned(), port)) {
            return Ok(*p);
        }
        f.insert((id.to_owned(), port), here);
    }
    let (st2, id2, scope) = (st.clone(), id.to_owned(), st.ctx.scope().clone());
    st.ctx.spawn(async move {
        loop {
            let conn = tokio::select! {
                () = scope.cancelled() => break,
                c = listener.accept() => c,
            };
            let Ok((io, _)) = conn else { continue };
            let (st3, id3) = (st2.clone(), id2.clone());
            let svc = service_fn(move |req| {
                let (st4, id4) = (st3.clone(), id3.clone());
                async move { Ok::<_, Infallible>(through(&st4, &id4, port, req).await) }
            });
            let scope2 = scope.clone();
            tokio::spawn(async move {
                let builder = hyper_util::server::conn::auto::Builder::new(TokioExecutor::new());
                let conn = builder.serve_connection_with_upgrades(TokioIo::new(io), svc);
                tokio::select! {
                    () = scope2.cancelled() => {}
                    _ = conn => {}
                }
            });
        }
        lock(&st2.forwards).remove(&(id2, port));
    });
    Ok(here)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_is_reached_on_any_real_port_but_the_wisps_own() {
        assert_eq!(reachable("5173", Some(4477)), Some(5173));
        assert_eq!(reachable("4477", Some(4477)), None, "never the wisp's own port: that would skip its checks");
        assert_eq!(reachable("0", None), None);
        assert_eq!(reachable("70000", None), None);
        assert_eq!(reachable("x", None), None);
    }

    #[test]
    fn the_path_is_the_pages_own_trailing_slash_and_query_kept() {
        assert_eq!(rest_of("/api/machines/port/5173/", 5173), "/");
        assert_eq!(rest_of("/api/machines/port/5173", 5173), "/");
        assert_eq!(rest_of("/api/machines/port/5173/docs/", 5173), "/docs/");
        assert_eq!(rest_of("/api/machines/port/5173/@vite/client", 5173), "/@vite/client");
        assert_eq!(query_of(&[("a".into(), "1 2".into()), ("t".into(), String::new())]), "?a=1%202&t");
    }

    #[test]
    fn the_page_sees_itself_at_localhost_and_nothing_of_the_link() {
        let asked: Vec<(String, String)> = vec![
            ("content-type".into(), "application/octet-stream".into()),
            ("x-page-content-type".into(), "application/x-www-form-urlencoded".into()),
            ("x-wisp-client".into(), "c".into()),
            ("Host".into(), "127.0.0.1:61234".into()),
            ("x-page-origin".into(), "http://localhost:61234".into()),
            ("x-page-referer".into(), "http://127.0.0.1:61234/a/b?c".into()),
            ("Cookie".into(), "sid=1".into()),
        ];
        let h = page_headers(&asked, 5173);
        let get = |k: &str| h.iter().find(|(n, _)| n.eq_ignore_ascii_case(k)).map(|(_, v)| v.as_str());
        assert_eq!(get("authorization"), None, "the link's bearer never reaches the page");
        assert_eq!(get("x-wisp-client"), None);
        assert_eq!(get("host"), Some("localhost:5173"));
        assert_eq!(get("origin"), Some("http://localhost:5173"), "the preview's proxy checks its reports' origin");
        assert_eq!(get("referer"), Some("http://localhost:5173/a/b?c"));
        assert_eq!(get("cookie"), Some("sid=1"), "the page's own cookies go");
        assert_eq!(get("content-type"), Some("application/x-www-form-urlencoded"), "its own type, not the link's");
        assert_eq!(h.iter().filter(|(n, _)| n == "content-type").count(), 1);
        assert_eq!(get("x-page-origin"), None);
        assert_eq!(as_own("https://example.com/x", 5173), "https://example.com/x", "another site's stays");
    }

    #[test]
    fn a_redirect_to_the_page_stays_on_its_own_address() {
        assert_eq!(own_location("http://localhost:5173/login", 5173), "/login");
        assert_eq!(own_location("http://127.0.0.1:5173", 5173), "/");
        assert_eq!(own_location("https://github.com/login", 5173), "https://github.com/login");
    }

    #[test]
    fn only_a_loopback_host_opens_a_forward() {
        assert!(loopback_host("localhost:61234") && loopback_host("127.0.0.1:61234") && loopback_host("[::1]:61234"));
        assert!(!loopback_host("evil.example:61234") && !loopback_host("localhost.evil.example"));
    }
}
