//! This computer on the grid (v1 server/grid-tunnel.js): `wisp computer on` adds it to the account (once)
//! and holds a tunnel open: it dials out (`GET /api/computers/<id>/tunnel`, `Upgrade: wisp-tunnel`, the
//! device token), then serves HTTP/2 on that connection. Each request the grid sends is handed to wisp
//! here on its loopback, as a page on this computer would make it (core's `local_headers`): the grid
//! already checked it's you asking. Nothing listens on this computer.
//!
//! - A stream with `x-wisp-preview: <port>` is a page on this computer, passed to that port unless
//!   "Show local pages from your other devices" (`grid-client.previews`, on by default, ADR-0243) was turned off: 403
//!   with why then. Never wisp's own port.
//! - It redials after a drop (Wi-Fi, sleep, a grid restart) after 1, 2, 5, 15, then every 30 s, and gives
//!   up only when the grid says this device or computer is gone (401/404). A computer removed on the Grid's Home
//!   (404) is off here too and its registration forgotten, so turning it on again adds it anew (QA round 9 #1).
//! - The tunnel is the current account's (ADR-0061): switching accounts closes it and dials the new one's grid
//!   if this computer is on there.
//! - **A box never gets a laptop token:** on a grid box (`WISP_BOX`) this refuses to run.
use std::sync::Arc;
use std::time::Duration;

use bytes::Bytes;
use http_body_util::BodyExt as _;
use hyper::body::Incoming;
use hyper_util::client::legacy::Client;
use hyper_util::client::legacy::connect::HttpConnector;
use hyper_util::rt::{TokioExecutor, TokioIo, TokioTimer};
use serde_json::{Value, json};
use wisp_grid_client_api::{self as api, ComputerState, PREVIEWS};
use wisp_grid_client_core::{
    Dialed, HOME_HEADER, TUNNEL_PROTOCOL, dialed, local_headers, page_headers, page_location, preview_port, retry_ms,
};
use wisp_kernel::{CancellationToken, Result, WireError};

use crate::net;
use crate::state::{St, lock};

pub(crate) type Body = http_body_util::combinators::BoxBody<Bytes, std::io::Error>;

/// The reason on a refusal that signing in again would fix (no sign-in here, or the grid ended it).
pub const SIGN_IN: &str = "sign_in";

pub const BOX_REFUSAL: &str = "A box never gets a laptop token: a grid box can't be one of your computers.";

pub(crate) fn on_a_box() -> bool {
    std::env::var("WISP_BOX").is_ok_and(|v| !v.is_empty() && v != "0")
}

fn set_state(st: &Arc<St>, state: &str, error: &str, retry: Option<u64>) {
    {
        let mut c = lock(&st.computer);
        c.state = state.into();
        c.error = error.into();
        c.retry_in_ms = retry;
    }
    crate::view::publish(st);
}

pub fn view(st: &St) -> ComputerState {
    let mut c = lock(&st.computer).clone();
    if let Some(a) = st.account() {
        c.on = a.computer_on;
        c.label = a.computer_label;
        c.url = if !a.computer_url.is_empty() {
            a.computer_url
        } else if c.label.is_empty() {
            String::new()
        } else {
            wisp_grid_client_core::label_host(&a.grid, &c.label)
                .map(|h| format!("{}://{h}", a.grid.split("://").next().unwrap_or("https")))
                .unwrap_or_default()
        };
    }
    c
}

/// Turns this computer on (or off) on the grid.
pub async fn set(st: &Arc<St>, on: bool, name: Option<String>) -> Result<ComputerState> {
    if on && on_a_box() {
        return Err(WireError::forbidden(BOX_REFUSAL));
    }
    if !on {
        stop(st);
        if let Some(mut a) = st.account() {
            a.computer_on = false;
            st.save_account(a).await?;
        }
        set_state(st, "off", "", None);
        return Ok(view(st));
    }
    // reason `sign_in` (`/api/cmd` passes an error's reason on): the CLI's `wisp computer on` signs in and tries again
    let (mut a, token) = st.signed_in().await.map_err(|m| WireError::invalid(m).with_details(json!({ "reason": SIGN_IN })))?;
    let name = match name {
        Some(n) => n,
        None => crate::signin::label_of(crate::signin::host_name(st).await.as_deref()),
    };
    // always asked, not only the first time: the grid adds a computer once per device and answers the same one after
    // that, and one removed on its Home (QA round 9 #1) is added anew, a new registration under the same name
    let (status, c) =
        net::call(&st.http, "POST", &format!("{}/api/computers", a.grid), Some(&token), Some(&json!({ "name": name })), &[]).await?;
    if status == 401 {
        return Err(net::refused(status, &c).with_details(json!({ "reason": SIGN_IN })));
    }
    if status >= 400 {
        return Err(net::refused(status, &c));
    }
    let s = |k: &str| c.get(k).and_then(Value::as_str).unwrap_or_default().to_owned();
    (a.computer_id, a.computer_label, a.computer_url, a.computer_name) = (s("id"), s("label"), s("url"), name);
    a.computer_on = true;
    // the account may have been switched from or signed out of while the grid answered: the tunnel is the
    // current account's only (ADR-0061), and a signed-out token never dials
    let key = a.key();
    let saved = a.clone();
    if !st.change(move |x| x.current == key && x.update(saved)).await? {
        return Err(WireError::conflict("The current grid account changed meanwhile: try again."));
    }
    start(st, &a.grid, &a.computer_id, &token);
    Ok(view(st))
}

pub fn stop(st: &St) {
    if let Some(c) = lock(&st.dialer).take() {
        c.cancel();
    }
}

/// Starts (or restarts) the dialer.
pub fn start(st: &Arc<St>, grid: &str, id: &str, token: &str) {
    stop(st);
    // connecting from now, before `set` answers: never the last dial's state (a removed computer's "gone", QA
    // round 10 #3)
    set_state(st, "connecting", "", None);
    let cancel = CancellationToken::new();
    *lock(&st.dialer) = Some(cancel.clone());
    let (st2, grid, id, token) = (st.clone(), grid.to_owned(), id.to_owned(), token.to_owned());
    st.ctx.spawn(async move { dial_loop(st2, grid, id, token, cancel).await });
}

enum Ended {
    /// the grid doesn't know us any more: this device's sign-in (401), or the computer, removed on its Home (`true`)
    Gone(String, bool),
    /// it was up and dropped, or never came up
    Retry(String),
    Closed,
}

async fn dial_loop(st: Arc<St>, grid: String, id: String, token: String, cancel: CancellationToken) {
    let mut attempt = 0usize;
    loop {
        set_state(&st, "connecting", "", None);
        let (ended, was_up) = dial_once(&st, &grid, &id, &token, &cancel).await;
        if was_up {
            attempt = 0;
        }
        match ended {
            Ended::Closed => return,
            Ended::Gone(why, removed) => {
                if removed {
                    forget(&st, &id).await;
                }
                set_state(&st, "gone", &why, None);
                return;
            }
            Ended::Retry(why) => {
                let wait = retry_ms(attempt);
                attempt += 1;
                set_state(&st, "retrying", &why, Some(wait));
                tokio::select! {
                    () = cancel.cancelled() => return,
                    () = tokio::time::sleep(Duration::from_millis(wait)) => {}
                }
            }
        }
    }
}

/// The grid doesn't know this computer any more (removed on its Home, QA round 9 #1): it's off here too, its old
/// registration forgotten, so turning it on again (the CLI, Settings) adds it anew. Only if the account still holds
/// that registration: a newer one, made meanwhile, stays.
async fn forget(st: &Arc<St>, id: &str) {
    let id = id.to_owned();
    // looked up and cleared in one change: a `set` saving a newer registration meanwhile is never overwritten
    let forgot = st.change(move |x| {
        let Some(mut a) = x.list.iter().find(|a| a.computer_id == id).cloned() else { return false };
        a.computer_on = false;
        a.computer_id.clear();
        a.computer_label.clear();
        a.computer_url.clear();
        x.update(a)
    });
    if let Err(e) = forgot.await {
        tracing::warn!(error = %e.message, "couldn't forget a removed computer");
    }
}

/// Why a dial got no answer, in words (audit H: the retry line read "The grid didn’t answer: error sending request for url
/// (http://…/tunnel)"): the request error itself goes to the log, never the pane.
pub(crate) fn no_answer(timed_out: bool) -> String {
    if timed_out {
        "The grid didn’t answer in time: wisp tries again.".to_owned()
    } else {
        "Can’t reach the grid (it may be restarting, or this computer is offline): wisp tries again.".to_owned()
    }
}

/// One dial: the tunnel held until it drops. → why it ended, and whether it was up.
async fn dial_once(st: &Arc<St>, grid: &str, id: &str, token: &str, cancel: &CancellationToken) -> (Ended, bool) {
    let client = net::client(true);
    let req = client
        .get(format!("{grid}/api/computers/{id}/tunnel"))
        .header("connection", "Upgrade")
        .header("upgrade", TUNNEL_PROTOCOL)
        .header(HOME_HEADER, home_key(st))
        .bearer_auth(token)
        .timeout(Duration::from_secs(20))
        .send();
    let resp = tokio::select! {
        () = cancel.cancelled() => return (Ended::Closed, false),
        r = req => match r {
            Ok(r) => r,
            Err(e) => {
                tracing::debug!(error = %e, "grid-client: the tunnel's dial got no answer");
                return (Ended::Retry(no_answer(e.is_timeout())), false);
            }
        },
    };
    let status = resp.status().as_u16();
    match dialed(status) {
        Dialed::Up => {}
        Dialed::Gone => {
            let v: Value = resp.json().await.unwrap_or_default();
            let why = v.get("error").and_then(Value::as_str).unwrap_or("The grid doesn’t know this computer any more.").to_owned();
            return (Ended::Gone(why, status != 401), false);
        }
        Dialed::Held => {
            let v: Value = resp.json().await.unwrap_or_default();
            let why = v.get("error").and_then(Value::as_str).unwrap_or("Another wisp is connected as this computer.").to_owned();
            return (Ended::Retry(why), false);
        }
        Dialed::Retry => return (Ended::Retry(format!("The grid said {status}.")), false),
    }
    let up = match resp.upgrade().await {
        Ok(u) => u,
        Err(e) => {
            tracing::debug!(error = %e, "grid-client: the tunnel didn't open");
            return (Ended::Retry("The tunnel to the grid didn’t open: wisp tries again.".to_owned()), false);
        }
    };
    set_state(st, "online", "", None);
    let port = local_port(st);
    let local: Client<HttpConnector, Body> = Client::builder(TokioExecutor::new()).build_http();
    let st2 = st.clone();
    let svc = hyper::service::service_fn(move |req: http::Request<Incoming>| {
        let (st, local) = (st2.clone(), local.clone());
        async move { Ok::<_, std::convert::Infallible>(serve(&st, &local, port, req).await) }
    });
    let conn = hyper::server::conn::http2::Builder::new(TokioExecutor::new())
        .timer(TokioTimer::new())
        .keep_alive_interval(Some(Duration::from_secs(30)))
        .keep_alive_timeout(Duration::from_secs(40))
        .initial_stream_window_size(1 << 20)
        .serve_connection(TokioIo::new(up), svc);
    tokio::select! {
        () = cancel.cancelled() => (Ended::Closed, true),
        r = conn => {
            if let Err(e) = &r {
                tracing::debug!(error = %e, "grid-client: the tunnel dropped");
            }
            (Ended::Retry("The connection to the grid dropped: wisp tries again.".to_owned()), true)
        }
    }
}

/// This wisp's home key for the grid (`x-wisp-home`): a hash of its home folder, so a copy of the folder (same
/// sign-in, same computer) is told apart from it and can't take its tunnel. Never the path itself.
fn home_key(st: &St) -> String {
    let Ok(p) = st.ctx.service::<wisp_kernel::services::Paths>() else { return String::new() };
    home_key_of(p.home())
}

fn home_key_of(home: &std::path::Path) -> String {
    use sha2::Digest as _;
    // canonicalize: only hashed, never handed to git or a shell
    let canon = std::fs::canonicalize(home).unwrap_or_else(|_| home.to_owned());
    let mut h = sha2::Sha256::new();
    h.update(b"wisp-tunnel-home\0");
    h.update(canon.as_os_str().as_encoded_bytes());
    h.finalize().iter().take(16).fold(String::with_capacity(32), |mut out, b| {
        use std::fmt::Write as _;
        let _ = write!(out, "{b:02x}");
        out
    })
}

/// This wisp's own port (its loopback address, from the agent access service).
fn local_port(st: &St) -> u16 {
    st.ctx
        .service::<Arc<dyn wisp_runtime_api::points::AgentAccess>>()
        .ok()
        .map(|a| a.url())
        .and_then(|u| u.rsplit(':').next().and_then(|p| p.trim_end_matches('/').parse().ok()))
        .unwrap_or(4477)
}

pub(crate) fn answer(status: u16, body: &Value) -> http::Response<Body> {
    let mut r = http::Response::new(http_body_util::Full::new(Bytes::from(body.to_string())).map_err(|e| match e {}).boxed());
    *r.status_mut() = http::StatusCode::from_u16(status).unwrap_or(http::StatusCode::BAD_GATEWAY);
    r.headers_mut().insert("content-type", http::HeaderValue::from_static("application/json"));
    r
}

/// Where a stream from the grid goes: wisp here (`To(None)`), a page on this computer (`To(Some(port))`), or
/// refused. A preview needs `grid-client.previews` on, except a port My Stuff serves one of your apps on.
#[derive(Debug, PartialEq, Eq)]
enum Gate {
    To(Option<u16>),
    Off,
    NotFound,
}

/// `previewed`: the grid marked it a preview (`x-wisp-preview`); `port`: the port it named, if a real one; `own`: this
/// wisp's, which is no page (asked there, wisp would take the request for one of this computer's own).
fn preview_gate(previewed: bool, port: Option<u16>, own: u16, shown: bool, my_app: impl FnOnce(u16) -> bool) -> Gate {
    match (previewed, port) {
        (false, _) => Gate::To(None),
        (true, None) => Gate::NotFound,
        (true, Some(p)) if p == own => Gate::NotFound,
        (true, Some(p)) if shown || my_app(p) => Gate::To(Some(p)),
        (true, Some(_)) => Gate::Off,
    }
}

/// A port My Stuff serves one of your apps on (`stuff.apps`, ADR-0199): you launched it, so it shows on your phone
/// even when this computer shows no other local page through the grid.
fn my_app(st: &St, port: u16) -> bool {
    st.ctx.use_service::<wisp_stuff_api::commands::AppsService>().is_ok_and(|a| a.serves(port))
}

fn previews_on(st: &St) -> bool {
    matches!(st.ctx.setting(PREVIEWS), Some(Value::Bool(true))) || st.ctx.setting(PREVIEWS).as_ref().and_then(Value::as_str) == Some("on")
}

const OFF: &str = "This computer’s local pages are off for your other devices. Turn on “Show local pages from your other devices” in wisp’s settings there.";

/// Why a page isn't shown: words in the page's place for a browser, JSON for the rest.
fn no_page(headers: &http::HeaderMap) -> http::Response<Body> {
    if !headers.get("accept").and_then(|v| v.to_str().ok()).is_some_and(|a| a.contains("text/html")) {
        return answer(403, &json!({ "error": OFF }));
    }
    let page = format!(
        "<!doctype html><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width\"><title>Local pages are off</title><style>body{{font:15px/1.5 system-ui,sans-serif;margin:0;min-height:100vh;display:grid;place-items:center;color:#888}}p{{max-width:30em;padding:24px;text-align:center}}</style><p>{OFF}</p>"
    );
    let mut r = http::Response::new(http_body_util::Full::new(Bytes::from(page)).map_err(|e| match e {}).boxed());
    *r.status_mut() = http::StatusCode::FORBIDDEN;
    r.headers_mut().insert("content-type", http::HeaderValue::from_static("text/html; charset=utf-8"));
    r.headers_mut().insert("cache-control", http::HeaderValue::from_static("no-store"));
    r
}

/// The address the grid gives the page on `port` here: `https://p5173--studio--ada.grid.example`.
fn page_origin(st: &St, port: u16) -> String {
    let Some(a) = st.account().filter(|a| !a.computer_label.is_empty()) else { return String::new() };
    let host = wisp_grid_client_core::label_host(&a.grid, &format!("p{port}--{}", a.computer_label));
    host.zip(a.grid.split_once("://")).map_or_else(String::new, |(h, (scheme, _))| format!("{scheme}://{}", h.trim_end_matches('/')))
}

/// One stream from the grid: to wisp here, or (a preview) to a page on this computer.
async fn serve(st: &St, local: &Client<HttpConnector, Body>, port: u16, req: http::Request<Incoming>) -> http::Response<Body> {
    let (parts, body) = req.into_parts();
    // a message the grid routed here (`on <this computer> …`): marked by the grid alone (its edge drops the mark
    // from everything else it forwards), handed to wisp.channels, never to wisp's HTTP as the user
    if parts.headers.get("x-wisp-route").and_then(|v| v.to_str().ok()) == Some("grid") {
        if parts.uri.path() != "/api/channels/routed" || parts.method != http::Method::POST {
            return answer(404, &json!({ "error": "not found" }));
        }
        let Ok(b) = http_body_util::Limited::new(body, 64 * 1024).collect().await.map(http_body_util::Collected::to_bytes) else {
            return answer(413, &json!({ "reply": "That message was too big." }));
        };
        let args: Value = serde_json::from_slice(&b).unwrap_or(Value::Null);
        return match crate::calls::routed(&st.ctx, args).await {
            Ok(out) => answer(out.status, &out.body),
            Err(e) => answer(e.status(), &json!({ "reply": e.message })),
        };
    }
    let from: Vec<(String, String)> =
        parts.headers.iter().filter_map(|(k, v)| Some((k.as_str().to_owned(), v.to_str().ok()?.to_owned()))).collect();
    // a webhook trigger's call the grid let in by its URL's token (ADR-0147): to that trigger only, as no one
    if parts.headers.get("x-wisp-route").and_then(|v| v.to_str().ok()) == Some("hook") {
        return crate::hooks::forward(local, port, &parts, &from, body).await;
    }
    // a guest watching one task by its link (ADR-0181): its three doors only, as no one
    if parts.headers.get("x-wisp-route").and_then(|v| v.to_str().ok()) == Some("guest") {
        return crate::hooks::forward_guest(local, port, &parts, &from, body).await;
    }
    let preview = parts.headers.get("x-wisp-preview").map(|v| preview_port(v.to_str().ok()));
    let target = match preview_gate(preview.is_some(), preview.flatten(), port, previews_on(st), |p| my_app(st, p)) {
        Gate::To(p) => p.unwrap_or(port),
        Gate::Off => return no_page(&parts.headers),
        Gate::NotFound => return answer(404, &json!({ "error": "not found" })),
    };
    let headers =
        if preview.is_some() { page_headers(&from, target, &page_origin(st, target)) } else { local_headers(&from, port, &st.mark) };
    let pq = parts.uri.path_and_query().map_or("/", |p| p.as_str());
    let to = format!("http://{}:{target}{pq}", if preview.is_some() { "localhost" } else { "127.0.0.1" });
    if let Some(asked) = parts.headers.get(crate::page_socket::MARK).filter(|_| preview.is_some()) {
        return crate::page_socket::open(local, &to, &headers, asked, body).await;
    }
    let mut b = http::Request::builder().method(parts.method.clone()).uri(to);
    for (k, v) in &headers {
        b = b.header(k, v);
    }
    let Ok(out) = b.body(body.map_err(std::io::Error::other).boxed()) else { return answer(400, &json!({ "error": "bad request" })) };
    match local.request(out).await {
        Ok(r) => {
            let (mut p, b) = r.into_parts();
            for h in wisp_grid_client_core::HOP {
                p.headers.remove(*h);
            }
            let back = p.headers.get("location").and_then(|v| v.to_str().ok()).filter(|_| preview.is_some());
            if let Some(v) = back.and_then(|l| page_location(l, target)).and_then(|l| l.parse().ok()) {
                p.headers.insert("location", v);
            }
            http::Response::from_parts(p, b.map_err(std::io::Error::other).boxed())
        }
        Err(e) => answer(502, &json!({ "error": format!("wisp here didn’t answer: {e}") })),
    }
}

/// The current account changed (switched, added, signed out of): the tunnel goes with it. It dials the new
/// current account's grid if this computer was on there, else it's off.
pub async fn follow_current(st: &Arc<St>) {
    stop(st);
    set_state(st, "off", "", None);
    resume(st).await;
}

/// At start: a computer that was on dials again.
pub async fn resume(st: &Arc<St>) {
    if let (Some(a), Some(t)) = (st.account(), st.token().await)
        && a.computer_on
        && !a.computer_id.is_empty()
        && !on_a_box()
    {
        start(st, &a.grid, &a.computer_id, &t);
    }
}

/// `grid-client.reply`: `POST /api/channels/reply {thread, text}` with this computer's device token (grid
/// `edge_route.rs`). Always answers what the grid said, so the caller decides whether to try again.
pub async fn reply(st: &St, a: &api::ReplyArgs) -> api::Replied {
    let Ok((acct, token)) = st.signed_in().await else { return api::Replied { status: 401, error: "Not signed in to wisp Cloud".into() } };
    let url = format!("{}/api/channels/reply", acct.grid.trim_end_matches('/'));
    match net::call(&st.http, "POST", &url, Some(&token), Some(&json!({ "thread": a.thread, "text": a.text })), &[]).await {
        Ok((status, v)) => {
            api::Replied { status, error: if status < 300 { String::new() } else { v["error"].as_str().unwrap_or_default().to_owned() } }
        }
        Err(e) => api::Replied { status: 0, error: e.message },
    }
}

#[cfg(test)]
mod home_key_tests {
    use super::home_key_of;

    /// A copy of the home folder (same sign-in, same computer) has another key, so the grid keeps the two apart;
    /// one folder however it's spelled has one; the key never shows the path.
    #[test]
    fn a_copied_home_has_its_own_key_and_never_shows_its_path() {
        let dir = std::env::temp_dir().join(format!("wisp-home-key-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("a")).unwrap();
        std::fs::create_dir_all(dir.join("b")).unwrap();
        let a = home_key_of(&dir.join("a"));
        assert_eq!(a, home_key_of(&dir.join("b/../a")));
        assert_ne!(a, home_key_of(&dir.join("b")));
        assert_eq!(a.len(), 32);
        assert!(!a.contains("wisp-home-key"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

#[cfg(test)]
mod preview_gate_tests {
    use super::{Gate, preview_gate};

    /// ADR-0199: an app you launched from My Stuff opens on your phone through the grid even with Show local pages in
    /// previews off; any other port stays refused, a bad one is 404, and wisp's own requests go to wisp.
    #[test]
    fn a_my_stuff_app_shows_through_the_grid_with_local_pages_off_adr_0199() {
        let app = |p: u16| p == 4180;
        assert_eq!(preview_gate(true, Some(4180), 4477, false, app), Gate::To(Some(4180)));
        assert_eq!(preview_gate(true, Some(5173), 4477, false, app), Gate::Off, "another local page needs the setting");
        assert_eq!(preview_gate(true, Some(5173), 4477, true, app), Gate::To(Some(5173)));
        assert_eq!(preview_gate(true, Some(4477), 4477, true, |_| true), Gate::NotFound, "never wisp itself");
        assert_eq!(preview_gate(true, None, 4477, true, app), Gate::NotFound);
        assert_eq!(preview_gate(true, None, 4477, false, app), Gate::NotFound);
        assert_eq!(preview_gate(false, None, 4477, false, |_| unreachable!()), Gate::To(None));
    }
}

#[cfg(test)]
mod no_answer_tests {
    use super::no_answer;

    /// Audit H (a smaller note): Settings → Cloud's retry line showed reqwest's words ("error sending request for url
    /// (http://…/tunnel)"). It says what happened and that wisp tries again, never the request's error.
    #[test]
    fn a_dial_with_no_answer_is_said_in_words_not_the_request_error_audit_h() {
        for t in [no_answer(true), no_answer(false)] {
            assert!(t.ends_with("wisp tries again.") && !t.contains("http") && !t.contains("error sending"), "{t}");
        }
    }
}
