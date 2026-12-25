//! A page's websocket through a computer's tunnel (ADR-0244). HTTP/2 has no `Upgrade`, so it goes as one request whose
//! body is what the browser says and whose answer is what the page's server says: `x-wisp-upgrade` names what was asked
//! for, and the answer carries it back once that server agreed. A wisp from before this answers without it.
use std::pin::Pin;
use std::task::{Context, Poll};

use bytes::{Bytes, BytesMut};
use http::{HeaderValue, StatusCode, header};
use http_body_util::BodyExt as _;
use hyper::body::{Frame, Incoming};
use hyper_util::rt::TokioIo;
use tokio::io::{AsyncRead, AsyncReadExt as _, AsyncWrite, AsyncWriteExt as _};
use tokio::sync::mpsc;

use crate::error::{Result, bad};
use crate::http::{Resp, empty};
use crate::tunnels::{HOP, Tunnels};

pub const MARK: &str = "x-wisp-upgrade";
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

impl Tunnels {
    /// `head` as the computer gets it (its marks set), `down` the browser's connection once it's answered. None: the
    /// computer isn't online.
    pub async fn socket(&self, id: &str, mut head: http::request::Parts, down: hyper::upgrade::OnUpgrade) -> Option<Result<Resp>> {
        let mut send = self.sending(id)?;
        let asked = head.headers.get(header::UPGRADE).cloned().unwrap_or_else(|| HeaderValue::from_static("websocket"));
        for h in HOP {
            head.headers.remove(*h);
        }
        head.headers.insert(MARK, asked.clone());
        head.version = http::Version::HTTP_2;
        let (tx, rx) = mpsc::channel(8);
        if send.ready().await.is_err() {
            return None;
        }
        let r = match send.send_request(http::Request::from_parts(head, Feed(rx).boxed())).await {
            Ok(r) => r,
            Err(e) => return Some(Err(bad(format!("The computer didn’t answer: {e}"), 502))),
        };
        if !r.headers().contains_key(MARK) {
            return Some(Err(bad("The page’s server didn’t open the connection.", 502)));
        }
        let mut out = http::Response::new(empty());
        *out.status_mut() = StatusCode::SWITCHING_PROTOCOLS;
        for (k, v) in r.headers() {
            if k.as_str().starts_with("sec-websocket-") {
                out.headers_mut().append(k.clone(), v.clone());
            }
        }
        out.headers_mut().insert(header::CONNECTION, HeaderValue::from_static("Upgrade"));
        out.headers_mut().insert(header::UPGRADE, asked);
        let said = r.into_body();
        tokio::spawn(async move {
            let Ok(browser) = down.await else { return };
            let (read, write) = tokio::io::split(TokioIo::new(browser));
            tokio::select! {
                () = read_into(read, tx) => {}
                () = write_from(said, write) => {}
            }
        });
        Some(Ok(out))
    }
}
