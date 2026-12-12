//! A websocket through a forward (ADR-0206): a dev server's live reload, and the Preview proxy's, on a page of another
//! computer (a sandbox of any provider, a machine). The machine's link (`Channel`) carries requests and streamed
//! answers, never an upgrade, and neither do wisp's routes; so a socket goes as one streamed answer down and ordered
//! requests up. Its bytes are the page's own frames, never read: the browser and the dev server speak websocket to each
//! other (the handshake's key and answer pass through), so compression, subprotocols and pings work as they would.
//!
//! Here (the forward's listener): a websocket upgrade asks the wisp there to open one (`POST /machine/socket/<port>`
//! with the page's path and headers: wisp.machine's route, ADR-0212), answers the browser with the dev server's own
//! handshake answer, then pipes: what the stream brings goes to the browser, what the browser sends goes up
//! (`POST /machine/socket/<port>/<sid>`), one request at a time, in order. Either side ending ends both
//! (`DELETE …/<sid>`).
use std::collections::VecDeque;
use std::sync::Arc;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as B64;
use bytes::Bytes;
use http_body_util::Full;
use hyper::body::Incoming;
use hyper_util::rt::TokioIo;
use serde_json::json;
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use wisp_machine_api::page::{SOCKET as OPEN, SocketHead as Head, SocketOpen as Open, UP_CHUNK};
use wisp_machines_api::{Body, Channel, ChannelRequest};

use crate::State;
use crate::ports::{Answer, carried_headers, plain};
/// The answer's headers the browser needs to take the socket.
const KEEP: [&str; 5] = ["upgrade", "connection", "sec-websocket-accept", "sec-websocket-protocol", "sec-websocket-extensions"];

/// A websocket upgrade, as a browser asks for one.
pub(crate) fn is_socket(h: &http::HeaderMap) -> bool {
    h.get(http::header::UPGRADE).and_then(|v| v.to_str().ok()).is_some_and(|v| v.eq_ignore_ascii_case("websocket"))
}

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
    fn events_are_read_across_chunks() {
        let mut e = Events::default();
        assert_eq!(e.push(b"event: head\ndata: {\"status\":101").len(), 0);
        let got = e.push(b",\"headers\":[]}\n\nevent: data\ndata: aGk=\n\nevent: da");
        assert_eq!(got, vec![("head".into(), "{\"status\":101,\"headers\":[]}".into()), ("data".into(), "aGk=".into())]);
        assert_eq!(e.push(b"ta\ndata: eQ==\n\n"), vec![("data".to_owned(), "eQ==".to_owned())]);
        assert!(wisp_machine_api::page::sid_ok(&new_sid()));
    }
}
