//! The app reaching a peer through this wisp (round 18): `/api/peer/<machine>/…` forwards the sync protocol
//! (`GET` and `POST /api/events`, `POST /api/cmd`) over the machine's own link (its transport, its token), so the
//! app adds the peer by that base and a task there (a sandbox's, another computer's) shows and opens like one here.
//! The app never holds the machine's token; the caller needs `machines:call`.

use std::sync::Arc;

use wisp_kernel::http::{Request, Response, Route};
use wisp_kernel::{Setup, WireError};
use wisp_machines_api::{Body, ChannelRequest};

use crate::{Slot, state};

/// The headers that go along: the client's id and surface (ADR-0159), the command's idempotency key, and the body's type.
const PASS: [&str; 6] = ["content-type", "x-wisp-client", "x-wisp-surface", "idempotency-key", "last-event-id", "accept"];

fn forward(req: &Request, rest: &str) -> ChannelRequest {
    let q: Vec<String> = req.query.iter().map(|(k, v)| format!("{k}={}", encode(v))).collect();
    let path = if q.is_empty() { rest.to_owned() } else { format!("{rest}?{}", q.join("&")) };
    let headers = req.headers.iter().filter(|(k, _)| PASS.contains(&k.to_ascii_lowercase().as_str())).cloned().collect();
    ChannelRequest {
        method: req.method.clone(),
        path,
        headers,
        body: if req.body.is_empty() { Body::Empty } else { Body::Bytes(req.body.clone()) },
        timeout_ms: None,
        // the app watching a peer's tasks is someone watching, never use: forwarded as other links' watches are, it held
        // the peer's box up for as long as the app was open (a cloud computer and its sandboxes stayed up 8 hours, idle)
        passive: watch(&req.method, rest),
    }
}

/// A sync stream (`GET /events`): only a watch, which a grid never counts as use. A write (`POST /events`, `/cmd`) is
/// use when the peer's own wisp says it is.
fn watch(method: &str, rest: &str) -> bool {
    method.eq_ignore_ascii_case("GET") && rest == "/events"
}

/// A sync stream whose hello holds a topic that isn't passive: someone opening one of the peer's tasks (the app sends
/// `passive=1` when every topic is, else the passive ones by name). That is use, so a sleeping box is woken for it.
fn opens_a_task(req: &Request, rest: &str) -> bool {
    watch(&req.method, rest) && req.query.iter().find(|(k, _)| k == "passive").is_none_or(|(_, v)| v != "1")
}

/// How long the wake waits for a sleeping box to start (the grid holds the request until it is up).
const WAKE_MS: u64 = 120_000;

fn encode(v: &str) -> String {
    v.bytes()
        .map(|b| if b.is_ascii_alphanumeric() || b"-_.~,".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") })
        .collect()
}

pub(crate) fn register(s: &mut Setup, slot: &Slot) {
    for (method, pattern, rest) in
        [("GET", "/peer/:id/api/events", "/events"), ("POST", "/peer/:id/api/events", "/events"), ("POST", "/peer/:id/api/cmd", "/cmd")]
    {
        let sl = slot.clone();
        s.route(Route {
            method,
            pattern,
            permission: "machines:call",
            doc: false,
            summary: "A peer's sync protocol, through this wisp's link to it",
            raw: false,
            max_body: Some(8 << 20),
            handler: Arc::new(move |_ctx, _call, req| {
                let sl = sl.clone();
                Box::pin(async move {
                    let st = state(&sl)?;
                    let id = req.param("id").unwrap_or_default().to_owned();
                    // the peer's token read first: right after a restart the cache is empty, and a cloud box's direct
                    // channel went without it, so the grid answered the app's event stream 401 (audit H HS12)
                    let _ = crate::manager::secret_of(&st, &id).await;
                    let ch = st.channel(&id).map_err(WireError::from)?;
                    let mut resp = ch.request(forward(&req, rest)).await?;
                    // a sandbox (or cloud box) asleep answers a passive stream 503 and stays asleep: opening one of its
                    // tasks showed a blank page for good. Woken by one non-passive look, which the grid holds until the
                    // box is up, then the stream again, still passive: an open page never holds the box up.
                    if resp.status == 503 && opens_a_task(&req, rest) {
                        resp.cancel.cancel();
                        // on its own: the app giving up on this connect mustn't cancel a start half-way
                        let (done, woke) = tokio::sync::oneshot::channel();
                        let waker = ch.clone();
                        st.ctx.spawn(async move {
                            let _ = waker.request(ChannelRequest { timeout_ms: Some(WAKE_MS), ..ChannelRequest::get("/health") }).await;
                            let _ = done.send(());
                        });
                        let _ = woke.await;
                        resp = ch.request(forward(&req, rest)).await?;
                    }
                    let ty = resp
                        .headers
                        .iter()
                        .find(|(k, _)| k.eq_ignore_ascii_case("content-type"))
                        .map_or_else(|| "application/json".to_owned(), |(_, v)| v.clone());
                    if ty.starts_with("text/event-stream") {
                        // the stream, as it comes, until the app or the link goes
                        let (tx, out) = Response::stream(ty);
                        tokio::spawn(async move {
                            while let Some(chunk) = resp.body.recv().await {
                                if tx.send(chunk).await.is_err() {
                                    resp.cancel.cancel();
                                    return;
                                }
                            }
                        });
                        return Ok(out);
                    }
                    let mut body = Vec::new();
                    while let Some(chunk) = resp.body.recv().await {
                        body.extend(chunk);
                    }
                    Ok(Response::Bytes { status: resp.status, content_type: ty, body, headers: Vec::new() })
                })
            }),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_apps_watch_of_a_peer_is_passive_and_its_writes_are_not() {
        let req = |method: &str| Request { method: method.into(), ..Request::default() };
        assert!(forward(&req("GET"), "/events").passive, "a watch never keeps the peer's box up");
        assert!(!forward(&req("POST"), "/events").passive);
        assert!(!forward(&req("POST"), "/cmd").passive);
    }

    #[test]
    fn a_stream_that_opens_a_task_wakes_a_sleeping_box_and_a_watch_does_not() {
        let get = |q: &[(&str, &str)]| Request {
            method: "GET".into(),
            query: q.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect(),
            ..Request::default()
        };
        assert!(!opens_a_task(&get(&[("passive", "1")]), "/events"), "the list only: a watch, never wakes the box");
        assert!(opens_a_task(&get(&[("passive", "list,config")]), "/events"), "a task's topic isn't passive: opening it wakes it");
        assert!(opens_a_task(&get(&[]), "/events"), "no passive topic at all");
        assert!(!opens_a_task(&Request { method: "POST".into(), ..Request::default() }, "/events"), "only the stream");
        assert!(!opens_a_task(&get(&[]), "/cmd"));
    }
}
