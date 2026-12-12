//! A port on another computer, here (ADR-0205): what a task on a sandbox (or any computer this wisp keeps) serves on
//! its loopback, a dev server or its preview's proxy, loads in this window as `http://localhost:<port>` of this
//! computer, as a local task's does. Every transport carries it, so it works for every sandbox provider: the request
//! goes over the machine's own link (`Channel`), to `/api/machine/page/<port>/<path>` on the wisp there: wisp.machine's
//! route (ADR-0212, `wisp_machine_api::page`), in every plugin set, a grid box's and a sandbox's too, passes it to that
//! port on its own loopback.
//!
//! - **Here** (`machines.forward`): a listener on this loopback per machine and port, opened the first time and kept
//!   while this wisp runs, on the plugin's scope. It answers only a loopback `Host` (a page on another site can't
//!   rebind a name to it). Whole bodies, both ways: pages and their assets; a websocket (a dev server's live reload)
//!   goes as a socket of its own (`sockets.rs`, ADR-0206).
use std::collections::HashMap;
use std::convert::Infallible;
use std::sync::{Arc, Mutex};

use bytes::Bytes;
use http_body_util::{BodyExt as _, Full, Limited};
use hyper::body::Incoming;
use hyper::service::service_fn;
use hyper_util::rt::{TokioExecutor, TokioIo};
use wisp_kernel::WireError;
use wisp_machine_api::page::{ANSWER_MS, CARRIED, HOP, MAX_BODY, PAGE, STATUS};
use wisp_machines_api::{Body, ChannelRequest};

use crate::{State, lock};

/// The forwards this wisp holds: machine and port there → port here.
pub(crate) type Forwards = Mutex<HashMap<(String, u16), u16>>;

fn loopback_host(host: &str) -> bool {
    let name = host.rsplit_once(':').filter(|(_, p)| p.bytes().all(|b| b.is_ascii_digit())).map_or(host, |(h, _)| h);
    matches!(name, "localhost" | "[::1]") || name.starts_with("127.")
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
        path: format!("{PAGE}{port}{path}"),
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
    fn only_a_loopback_host_opens_a_forward() {
        assert!(loopback_host("localhost:61234") && loopback_host("127.0.0.1:61234") && loopback_host("[::1]:61234"));
        assert!(!loopback_host("evil.example:61234") && !loopback_host("localhost.evil.example"));
    }
}
