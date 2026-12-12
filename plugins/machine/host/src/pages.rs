//! A page on this computer's loopback, for the wisp that keeps this computer (ADR-0212, ADR-0205): what a task here
//! serves (a dev server, its preview's proxy) opens on that wisp's computer as `http://localhost:<port>`. The route is
//! wisp.machine's because it runs in every plugin set, a grid box's and a sandbox's included, where wisp.machines
//! (the forward, on the other side) doesn't. The page sees itself at `localhost:<port>` (Host, and a loopback Origin or
//! Referer), and nothing of the link (its bearer, `x-wisp-*`); never the wisp's own port (that would skip its checks);
//! a redirect to `localhost:<port>` stays on the page's own address.
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use wisp_kernel::http::{Request, Response, Route};
use wisp_kernel::{Ctx, Setup, WireError};
use wisp_machine_api::page::{ANSWER_MS, CARRIED, HOP, MAX_BODY, PAGE, PERMISSION, STATUS};

const METHODS: [&str; 7] = ["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS"];

/// A port this route may reach: a real one, never the wisp's own.
pub(crate) fn reachable(port: &str, own: Option<u16>) -> Option<u16> {
    let p: u16 = port.parse().ok().filter(|p| *p >= 1)?;
    (Some(p) != own).then_some(p)
}

/// The rest of the path after `/api/machine/page/<port>`, as the page asked for it (its trailing slash kept).
fn rest_of(path: &str, port: u16) -> String {
    let head = format!("/api{PAGE}{port}");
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

/// `/api/machine/page/<port>/…`, every method: the link of the wisp that keeps this computer, reaching a page on its
/// loopback (`machine:page`: the user's own link, never an agent's).
pub(crate) fn register(s: &mut Setup) {
    // the page's root too: a trailing `*` binds one segment or more at the edge
    for (method, pattern) in METHODS.into_iter().flat_map(|m| [(m, "/machine/page/:port"), (m, "/machine/page/:port/*")]) {
        s.route(Route {
            method,
            pattern,
            permission: PERMISSION,
            doc: false,
            summary: "A page on this computer's loopback, for the computer that keeps it (ADR-0212)",
            raw: false,
            max_body: Some(MAX_BODY),
            handler: Arc::new(move |ctx, _call, req| Box::pin(async move { to_loopback(&ctx, req).await })),
        });
    }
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
        assert_eq!(rest_of("/api/machine/page/5173/", 5173), "/");
        assert_eq!(rest_of("/api/machine/page/5173", 5173), "/");
        assert_eq!(rest_of("/api/machine/page/5173/docs/", 5173), "/docs/");
        assert_eq!(rest_of("/api/machine/page/5173/@vite/client", 5173), "/@vite/client");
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
}
