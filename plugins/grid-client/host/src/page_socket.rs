//! A page's websocket through the tunnel (ADR-0243), this computer's side: a request marked `x-wisp-upgrade` opens the
//! page's own server with a real `Upgrade`; its body is what the browser says, its answer what the server says.
use std::pin::Pin;
use std::task::{Context, Poll};

use bytes::{Bytes, BytesMut};
use http::{HeaderValue, StatusCode, header};
use http_body_util::BodyExt as _;
use hyper::body::{Frame, Incoming};
use hyper_util::client::legacy::Client;
use hyper_util::client::legacy::connect::HttpConnector;
use hyper_util::rt::TokioIo;
use tokio::io::{AsyncRead, AsyncReadExt as _, AsyncWrite, AsyncWriteExt as _};
use tokio::sync::mpsc;

use crate::computer::{Body, answer};

pub(crate) const MARK: &str = "x-wisp-upgrade";
const CHUNK: usize = 16 * 1024;

/// Bytes from a channel, as a body: it ends when the sender goes.
struct Feed(mpsc::Receiver<Bytes>);

impl hyper::body::Body for Feed {
    type Data = Bytes;
    type Error = std::io::Error;

    fn poll_frame(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<std::io::Result<Frame<Bytes>>>> {
        self.0.poll_recv(cx).map(|b| b.map(|b| Ok(Frame::data(b))))
    }
}

/// What's read goes into the channel, until either end is over.
async fn read_into(mut from: impl AsyncRead + Unpin, to: mpsc::Sender<Bytes>) {
    let mut buf = BytesMut::with_capacity(CHUNK);
    while from.read_buf(&mut buf).await.is_ok_and(|n| n > 0) {
        if to.send(buf.split().freeze()).await.is_err() {
            break;
        }
        buf.reserve(CHUNK);
    }
}

/// What the body brings is written as it comes.
async fn write_from(mut from: Incoming, mut to: impl AsyncWrite + Unpin) {
    while let Some(Ok(f)) = from.frame().await {
        let Ok(b) = f.into_data() else { continue };
        if to.write_all(&b).await.is_err() || to.flush().await.is_err() {
            break;
        }
    }
}

/// `to`: the page's address here; `headers`: as the page gets them.
pub(crate) async fn open(
    local: &Client<HttpConnector, Body>,
    to: &str,
    headers: &[(String, String)],
    asked: &HeaderValue,
    body: Incoming,
) -> http::Response<Body> {
    let mut b = http::Request::builder().uri(to).header(header::CONNECTION, "Upgrade").header(header::UPGRADE, asked);
    for (k, v) in headers.iter().filter(|(k, _)| k != MARK) {
        b = b.header(k, v);
    }
    let none = http_body_util::Empty::new().map_err(|e: std::convert::Infallible| match e {}).boxed();
    let Ok(ask) = b.body(none) else { return answer(400, &serde_json::json!({ "error": "bad request" })) };
    let mut r = match local.request(ask).await {
        Ok(r) if r.status() == StatusCode::SWITCHING_PROTOCOLS => r,
        Ok(r) => return answer(502, &serde_json::json!({ "error": format!("the page’s server answered {}", r.status()) })),
        Err(e) => return answer(502, &serde_json::json!({ "error": format!("the page’s server didn’t answer: {e}") })),
    };
    let server = hyper::upgrade::on(&mut r);
    let (tx, rx) = mpsc::channel(8);
    let mut out = http::Response::new(Feed(rx).boxed());
    for (k, v) in r.headers() {
        if k.as_str().starts_with("sec-websocket-") {
            out.headers_mut().append(k.clone(), v.clone());
        }
    }
    out.headers_mut().insert(MARK, asked.clone());
    tokio::spawn(async move {
        let Ok(server) = server.await else { return };
        let (read, write) = tokio::io::split(TokioIo::new(server));
        tokio::select! {
            () = read_into(read, tx) => {}
            () = write_from(body, write) => {}
        }
    });
    out
}
