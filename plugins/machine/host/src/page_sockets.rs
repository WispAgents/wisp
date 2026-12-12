//! A page's websocket on this computer, for the wisp that keeps it (ADR-0212, ADR-0206): a dev server's live reload,
//! and the Preview proxy's. The link carries requests and streamed answers, never an upgrade, so the socket is a TCP
//! connection to `127.0.0.1:<port>` (never the wisp's own port) with the upgrade written as the page sent it, seen at
//! `localhost:<port>` (`page_headers`), its answer streamed as server-sent events (`head`, `data` base64, `end`), and
//! the browser's bytes written as they come up, in order. Its bytes are the page's own frames, never read.
use std::collections::HashMap;
use std::fmt::Write as _;
use std::sync::{Arc, Mutex, PoisonError};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as B64;
use serde_json::json;
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::tcp::OwnedWriteHalf;
use wisp_kernel::http::{Request, Response, Route, sse_frame};
use wisp_kernel::{Ctx, Setup, WireError};
use wisp_machine_api::page::{HEAD_MAX, PERMISSION, SocketHead, SocketOpen, UP_CHUNK, sid_ok};

use crate::pages::{own_port, page_headers, reachable};

/// The sockets one wisp keeps open at once (a page has a few; a runaway one can't hold every port).
const MAX_SOCKETS: usize = 64;

/// The sockets this wisp holds open for pages: id → where the page's frames go.
type Sockets = Arc<Mutex<HashMap<String, Arc<tokio::sync::Mutex<OwnedWriteHalf>>>>>;

fn lock(s: &Sockets) -> std::sync::MutexGuard<'_, HashMap<String, Arc<tokio::sync::Mutex<OwnedWriteHalf>>>> {
    s.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The upgrade as the dev server reads it: the page's path, its headers as its own (`page_headers`: itself at
/// `localhost:<port>`, nothing of the link), and the upgrade itself.
fn request_head(path: &str, headers: &[(String, String)]) -> Option<Vec<u8>> {
    let clean = |s: &str| !s.bytes().any(|b| b == b'\r' || b == b'\n');
    if !path.starts_with('/') || !clean(path) {
        return None;
    }
    let mut out = format!("GET {path} HTTP/1.1\r\n");
    for (k, v) in headers {
        if clean(k) && clean(v) && !k.is_empty() {
            let _ = write!(out, "{k}: {v}\r\n");
        }
    }
    out.push_str("Connection: Upgrade\r\nUpgrade: websocket\r\n\r\n");
    Some(out.into_bytes())
}

/// `HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket…` → its status and headers.
fn parse_head(raw: &[u8]) -> Option<SocketHead> {
    let text = std::str::from_utf8(raw).ok()?;
    let mut lines = text.split("\r\n");
    let status = lines.next()?.split(' ').nth(1)?.parse().ok()?;
    let headers = lines.filter_map(|l| l.split_once(':')).map(|(k, v)| (k.trim().to_ascii_lowercase(), v.trim().to_owned())).collect();
    Some(SocketHead { status, headers })
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

/// The dev server's answer, as server-sent events, until it or the link ends.
async fn down(mut from: tokio::net::tcp::OwnedReadHalf, tx: wisp_kernel::http::StreamTx) {
    let mut buf = vec![0u8; 16 << 10];
    let mut head: Option<Vec<u8>> = Some(Vec::new());
    loop {
        let n = match from.read(&mut buf).await {
            Ok(0) | Err(_) => break,
            Ok(n) => n,
        };
        let mut bytes = &buf[..n];
        let rest;
        if let Some(h) = head.as_mut() {
            h.extend_from_slice(bytes);
            let Some(at) = find(h, b"\r\n\r\n") else {
                if h.len() > HEAD_MAX {
                    break;
                }
                continue;
            };
            let answer = parse_head(&h[..at]).unwrap_or(SocketHead { status: 502, headers: Vec::new() });
            if tx.send(sse_frame(Some("head"), &json!(answer).to_string())).await.is_err() {
                return;
            }
            rest = h[at + 4..].to_vec();
            head = None;
            bytes = &rest;
        }
        if !bytes.is_empty() && tx.send(sse_frame(Some("data"), &B64.encode(bytes))).await.is_err() {
            return;
        }
    }
    let _ = tx.send(sse_frame(Some("end"), "{}")).await;
}

async fn open(ctx: &Ctx, sockets: &Sockets, req: &Request) -> wisp_kernel::Result<Response> {
    let port = reachable(req.param("port").unwrap_or_default(), own_port(ctx))
        .ok_or_else(|| WireError::invalid("Not a port a page can be on."))?;
    let o: SocketOpen = serde_json::from_slice(&req.body).map_err(|e| WireError::invalid(e.to_string()))?;
    if !sid_ok(&o.sid) {
        return Err(WireError::invalid("Not a socket id."));
    }
    let head = request_head(&o.path, &page_headers(&o.headers, port)).ok_or_else(|| WireError::invalid("Not a page's path."))?;
    if lock(sockets).len() >= MAX_SOCKETS {
        return Err(WireError::unavailable("Too many sockets open."));
    }
    let tcp = tokio::net::TcpStream::connect(("127.0.0.1", port))
        .await
        .map_err(|e| WireError::unavailable(format!("Nothing answers on port {port} there yet: {e}")))?;
    let (from, mut to) = tcp.into_split();
    to.write_all(&head).await.map_err(|e| WireError::unavailable(e.to_string()))?;
    lock(sockets).insert(o.sid.clone(), Arc::new(tokio::sync::Mutex::new(to)));
    let (tx, out) = Response::sse();
    let held = sockets.clone();
    tokio::spawn(async move {
        down(from, tx).await;
        // its write side goes with it: the dev server sees the socket close
        lock(&held).remove(&o.sid);
    });
    Ok(out)
}

/// What the browser sent, to the dev server, in the order it came.
async fn up(sockets: &Sockets, req: &Request) -> wisp_kernel::Result<Response> {
    let sid = req.param("sid").unwrap_or_default();
    let to = lock(sockets).get(sid).cloned().ok_or_else(|| WireError::not_found("No such socket."))?;
    to.lock().await.write_all(&req.body).await.map_err(|e| WireError::unavailable(e.to_string()))?;
    Response::ok(json!({}))
}

fn close(sockets: &Sockets, req: &Request) -> Response {
    // dropped: the dev server's socket closes, and its stream ends
    let _ = lock(sockets).remove(req.param("sid").unwrap_or_default());
    Response::Json { status: 200, body: json!({}) }
}

pub(crate) fn register(s: &mut Setup) {
    let sockets: Sockets = Arc::default();
    let routes: [(&'static str, &'static str, usize); 3] = [
        ("POST", "/machine/socket/:port", HEAD_MAX),
        ("POST", "/machine/socket/:port/:sid", UP_CHUNK + 1024),
        ("DELETE", "/machine/socket/:port/:sid", 1024),
    ];
    for (method, pattern, max) in routes {
        let held = sockets.clone();
        s.route(Route {
            method,
            pattern,
            permission: PERMISSION,
            doc: false,
            summary: "A websocket of a page on this computer, for the wisp that shows it (ADR-0212)",
            raw: false,
            max_body: Some(max),
            handler: Arc::new(move |ctx, _call, req| {
                let held = held.clone();
                Box::pin(async move {
                    match (req.method.as_str(), req.param("sid").is_some()) {
                        ("POST", false) => open(&ctx, &held, &req).await,
                        ("POST", true) => up(&held, &req).await,
                        _ => Ok(close(&held, &req)),
                    }
                })
            }),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_upgrade_goes_as_the_page_sent_it_and_nothing_can_be_slipped_into_it() {
        let h = vec![("host".into(), "localhost:5173".into()), ("sec-websocket-key".into(), "abc==".into())];
        let head = String::from_utf8(request_head("/?token=1", &h).unwrap()).unwrap();
        assert!(head.starts_with("GET /?token=1 HTTP/1.1\r\nhost: localhost:5173\r\nsec-websocket-key: abc==\r\n"), "{head}");
        assert!(head.ends_with("Connection: Upgrade\r\nUpgrade: websocket\r\n\r\n"));
        assert_eq!(request_head("/a\r\nX: 1", &h), None, "a path can't add a header");
        assert_eq!(request_head("http://evil/", &h), None);
        let bad = vec![("x".into(), "1\r\nHost: evil".into())];
        assert!(!String::from_utf8(request_head("/", &bad).unwrap()).unwrap().contains("evil"));
    }

    #[test]
    fn the_dev_servers_answer_is_read_for_its_status_and_headers() {
        let h = parse_head(b"HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nSec-WebSocket-Accept: s3pP=").unwrap();
        assert_eq!(h.status, 101);
        assert_eq!(h.headers[1], ("sec-websocket-accept".into(), "s3pP=".into()));
        assert_eq!(parse_head(b"nonsense"), None);
        assert!(!sid_ok("../x") && sid_ok("0123456789abcdef0123456789abcdef"));
    }
}
