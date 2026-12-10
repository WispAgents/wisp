//! A websocket through a forward (ADR-0206): a dev server's live reload, and the Preview proxy's, on a page of another
//! computer (a sandbox of any provider, a machine). The machine's link (`Channel`) carries requests and streamed
//! answers, never an upgrade, and neither do wisp's routes; so a socket goes as one streamed answer down and ordered
//! requests up. Its bytes are the page's own frames, never read: the browser and the dev server speak websocket to each
//! other (the handshake's key and answer pass through), so compression, subprotocols and pings work as they would.
//!
//! - **Here** (the forward's listener): a websocket upgrade asks the wisp there to open one
//!   (`POST /machines/socket/<port>` with the page's path and headers), answers the browser with the dev server's own
//!   handshake answer, then pipes: what the stream brings goes to the browser, what the browser sends goes up
//!   (`POST /machines/socket/<port>/<sid>`), one request at a time, in order. Either side ending ends both
//!   (`DELETE …/<sid>`).
//! - **There** (the route): a TCP connection to `127.0.0.1:<port>` (never the wisp's own port), the upgrade written as
//!   the page sent it, seen at `localhost:<port>` (`page_headers`); the answer streamed as server-sent events: `head`
//!   (its status and headers), `data` (base64 bytes), `end`.
use std::collections::{HashMap, VecDeque};
use std::fmt::Write as _;
use std::sync::{Arc, Mutex};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as B64;
use bytes::Bytes;
use http_body_util::Full;
use hyper::body::Incoming;
use hyper_util::rt::TokioIo;
use serde::{Deserialize, Serialize};
use serde_json::json;
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::tcp::OwnedWriteHalf;
use wisp_kernel::http::{Request, Response, Route, sse_frame};
use wisp_kernel::{Setup, WireError};
use wisp_machines_api::{Body, Channel, ChannelRequest};

use crate::ports::{Answer, carried_headers, own_port, page_headers, plain, reachable};
use crate::{Slot, State, lock, state};

/// Where a socket is opened on the wisp that runs the page, under `/api`.
const OPEN: &str = "/machines/socket/";
/// The sockets one wisp keeps open at once (a page has a few; a runaway one can't hold every port).
const MAX_SOCKETS: usize = 64;
/// The handshake: its request (path and headers) and its answer's head.
const HEAD_MAX: usize = 64 << 10;
/// What the browser sends in one go up (a message larger than this goes in several, in order).
const UP_CHUNK: usize = 256 << 10;
/// The answer's headers the browser needs to take the socket.
const KEEP: [&str; 5] = ["upgrade", "connection", "sec-websocket-accept", "sec-websocket-protocol", "sec-websocket-extensions"];

/// The sockets this wisp holds open for pages elsewhere: id → where the page's frames go.
pub(crate) type Sockets = Mutex<HashMap<String, Arc<tokio::sync::Mutex<OwnedWriteHalf>>>>;

#[derive(Debug, Serialize, Deserialize)]
struct Open {
    sid: String,
    path: String,
    headers: Vec<(String, String)>,
}

#[derive(Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Head {
    status: u16,
    headers: Vec<(String, String)>,
}

/// A websocket upgrade, as a browser asks for one.
pub(crate) fn is_socket(h: &http::HeaderMap) -> bool {
    h.get(http::header::UPGRADE).and_then(|v| v.to_str().ok()).is_some_and(|v| v.eq_ignore_ascii_case("websocket"))
}

fn sid_ok(sid: &str) -> bool {
    sid.len() == 32 && sid.bytes().all(|b| b.is_ascii_hexdigit())
}

// ---------- there: the wisp that runs the page ----------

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
fn parse_head(raw: &[u8]) -> Option<Head> {
    let text = std::str::from_utf8(raw).ok()?;
    let mut lines = text.split("\r\n");
    let status = lines.next()?.split(' ').nth(1)?.parse().ok()?;
    let headers = lines.filter_map(|l| l.split_once(':')).map(|(k, v)| (k.trim().to_ascii_lowercase(), v.trim().to_owned())).collect();
    Some(Head { status, headers })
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
            let answer = parse_head(&h[..at]).unwrap_or(Head { status: 502, headers: Vec::new() });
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

async fn open(st: &Arc<State>, req: &Request) -> wisp_kernel::Result<Response> {
    let port = reachable(req.param("port").unwrap_or_default(), own_port(&st.ctx))
        .ok_or_else(|| WireError::invalid("Not a port a page can be on."))?;
    let o: Open = serde_json::from_slice(&req.body).map_err(|e| WireError::invalid(e.to_string()))?;
    if !sid_ok(&o.sid) {
        return Err(WireError::invalid("Not a socket id."));
    }
    let head = request_head(&o.path, &page_headers(&o.headers, port)).ok_or_else(|| WireError::invalid("Not a page's path."))?;
    if lock(&st.sockets).len() >= MAX_SOCKETS {
        return Err(WireError::unavailable("Too many sockets open."));
    }
    let tcp = tokio::net::TcpStream::connect(("127.0.0.1", port))
        .await
        .map_err(|e| WireError::unavailable(format!("Nothing answers on port {port} there yet: {e}")))?;
    let (from, mut to) = tcp.into_split();
    to.write_all(&head).await.map_err(|e| WireError::unavailable(e.to_string()))?;
    lock(&st.sockets).insert(o.sid.clone(), Arc::new(tokio::sync::Mutex::new(to)));
    let (tx, out) = Response::sse();
    let st2 = st.clone();
    tokio::spawn(async move {
        down(from, tx).await;
        // its write side goes with it: the dev server sees the socket close
        lock(&st2.sockets).remove(&o.sid);
    });
    Ok(out)
}

/// What the browser sent, to the dev server, in the order it came.
async fn up(st: &Arc<State>, req: &Request) -> wisp_kernel::Result<Response> {
    let sid = req.param("sid").unwrap_or_default();
    let to = lock(&st.sockets).get(sid).cloned().ok_or_else(|| WireError::not_found("No such socket."))?;
    to.lock().await.write_all(&req.body).await.map_err(|e| WireError::unavailable(e.to_string()))?;
    Response::ok(json!({}))
}

fn close(st: &Arc<State>, req: &Request) -> Response {
    // dropped: the dev server's socket closes, and its stream ends
    let _ = lock(&st.sockets).remove(req.param("sid").unwrap_or_default());
    Response::Json { status: 200, body: json!({}) }
}

pub(crate) fn register(s: &mut Setup, slot: &Slot) {
    let routes: [(&'static str, &'static str, usize); 3] = [
        ("POST", "/machines/socket/:port", HEAD_MAX),
        ("POST", "/machines/socket/:port/:sid", UP_CHUNK + 1024),
        ("DELETE", "/machines/socket/:port/:sid", 1024),
    ];
    for (method, pattern, max) in routes {
        let sl = slot.clone();
        s.route(Route {
            method,
            pattern,
            permission: "machines:call",
            doc: false,
            summary: "A websocket of a page on this computer, for the wisp that shows it (ADR-0206)",
            raw: false,
            max_body: Some(max),
            handler: Arc::new(move |_ctx, _call, req| {
                let sl = sl.clone();
                Box::pin(async move {
                    let st = state(&sl)?;
                    match (req.method.as_str(), req.param("sid").is_some()) {
                        ("POST", false) => open(&st, &req).await,
                        ("POST", true) => up(&st, &req).await,
                        _ => Ok(close(&st, &req)),
                    }
                })
            }),
        });
    }
}

// ---------- here: the forward's listener ----------

/// Server-sent events, read as they come in chunks.
#[derive(Default)]
struct Events {
    buf: String,
}

impl Events {
    fn push(&mut self, chunk: &[u8]) -> Vec<(String, String)> {
        self.buf.push_str(&String::from_utf8_lossy(chunk));
        let mut out = Vec::new();
        while let Some(at) = self.buf.find("\n\n") {
            let block: String = self.buf.drain(..at + 2).collect();
            let (mut event, mut data) = (String::from("message"), String::new());
            for line in block.lines() {
                if let Some(v) = line.strip_prefix("event:") {
                    v.trim().clone_into(&mut event);
                } else if let Some(v) = line.strip_prefix("data:") {
                    data.push_str(v.trim_start());
                }
            }
            out.push((event, data));
        }
        out
    }
}

fn new_sid() -> String {
    format!("{:016x}{:016x}", rand::random::<u64>(), rand::random::<u64>())
}

fn bytes_request(method: &str, path: String, body: Vec<u8>) -> ChannelRequest {
    let headers = vec![("content-type".into(), "application/octet-stream".into()), ("content-length".into(), body.len().to_string())];
    ChannelRequest { method: method.into(), path, headers, body: Body::Bytes(body), ..ChannelRequest::default() }
}

/// A websocket the browser opens on a forward: opened there, then piped both ways until either side ends.
pub(crate) async fn here(st: &State, id: &str, port: u16, mut req: hyper::Request<Incoming>) -> Answer {
    let sid = new_sid();
    let path = req.uri().path_and_query().map_or("/", http::uri::PathAndQuery::as_str).to_owned();
    let open = Open { sid: sid.clone(), path, headers: carried_headers(req.headers()) };
    let _ = crate::manager::secret_of(st, id).await;
    let ch = match st.channel(id) {
        Ok(ch) => ch,
        Err(e) => return plain(502, &e.to_string()),
    };
    let mut resp = match ch.request(ChannelRequest::json("POST", format!("{OPEN}{port}"), &json!(open))).await {
        Ok(r) => r,
        Err(e) => return plain(502, &e.message),
    };
    if resp.status != 200 {
        // an older wisp there (no such route), or the port refused it
        let status = resp.status;
        let why = String::from_utf8_lossy(&resp.bytes(4096).await).into_owned();
        return plain(if status == 404 { 502 } else { status }, &why);
    }
    let mut events = Events::default();
    let mut early: VecDeque<(String, String)> = VecDeque::new();
    let head = loop {
        let Some(chunk) = resp.body.recv().await else { return plain(502, "The socket closed before it opened.") };
        let mut got: VecDeque<(String, String)> = events.push(&chunk).into();
        if let Some(at) = got.iter().position(|(e, _)| e == "head") {
            let head = got.remove(at).map(|(_, d)| serde_json::from_str::<Head>(&d).unwrap_or_default()).unwrap_or_default();
            // what came with the head, after it: the page's first frames
            early.extend(got.drain(at..));
            break head;
        }
    };
    if head.status != 101 {
        resp.cancel.cancel();
        return plain(if head.status == 0 { 502 } else { head.status }, "The page didn't take the websocket.");
    }
    let upgraded = hyper::upgrade::on(&mut req);
    tokio::spawn(pipe(ch, port, sid, upgraded, resp, events, early));
    let mut out = hyper::Response::new(Full::new(Bytes::new()));
    *out.status_mut() = http::StatusCode::SWITCHING_PROTOCOLS;
    for (k, v) in head.headers.iter().filter(|(k, _)| KEEP.contains(&k.as_str())) {
        if let (Ok(k), Ok(v)) = (http::HeaderName::from_bytes(k.as_bytes()), http::HeaderValue::from_str(v)) {
            out.headers_mut().append(k, v);
        }
    }
    out
}

async fn pipe(
    ch: Arc<dyn Channel>,
    port: u16,
    sid: String,
    upgraded: hyper::upgrade::OnUpgrade,
    mut resp: wisp_machines_api::ChannelResponse,
    mut events: Events,
    early: VecDeque<(String, String)>,
) {
    let at = format!("{OPEN}{port}/{sid}");
    if let Ok(io) = upgraded.await {
        let (mut rd, mut wr) = tokio::io::split(TokioIo::new(io));
        let to_page = async {
            let mut pending = early;
            loop {
                while let Some((event, data)) = pending.pop_front() {
                    match event.as_str() {
                        "data" => {
                            let Ok(b) = B64.decode(data.as_bytes()) else { return };
                            if wr.write_all(&b).await.is_err() {
                                return;
                            }
                        }
                        "end" => return,
                        _ => {}
                    }
                }
                let Some(chunk) = resp.body.recv().await else { return };
                pending.extend(events.push(&chunk));
            }
        };
        let to_server = async {
            let mut buf = vec![0u8; UP_CHUNK];
            loop {
                let n = match rd.read(&mut buf).await {
                    Ok(0) | Err(_) => return,
                    Ok(n) => n,
                };
                match ch.request(bytes_request("POST", at.clone(), buf[..n].to_vec())).await {
                    Ok(r) if r.status == 200 => {}
                    _ => return,
                }
            }
        };
        tokio::select! {
            () = to_page => {}
            () = to_server => {}
        }
        let _ = wr.shutdown().await;
    }
    resp.cancel.cancel();
    let _ = ch.request(ChannelRequest::json("DELETE", at, &json!({}))).await;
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
    }

    #[test]
    fn events_are_read_across_chunks() {
        let mut e = Events::default();
        assert_eq!(e.push(b"event: head\ndata: {\"status\":101").len(), 0);
        let got = e.push(b",\"headers\":[]}\n\nevent: data\ndata: aGk=\n\nevent: da");
        assert_eq!(got, vec![("head".into(), "{\"status\":101,\"headers\":[]}".into()), ("data".into(), "aGk=".into())]);
        assert_eq!(e.push(b"ta\ndata: eQ==\n\n"), vec![("data".to_owned(), "eQ==".to_owned())]);
        assert!(sid_ok(&new_sid()));
        assert!(!sid_ok("../x"));
    }
}
