//! Reaching a computer or a box through the grid: the tunnel a computer holds open, a computer's address, a user's
//! box at `<handle>` and the proxy into it (woken unless passive, counted as use until answered).
use std::sync::Arc;

use http::{HeaderMap, Method};
use http_body_util::BodyExt as _;
use hyper::body::Incoming;
use serde_json::json;

use super::{Grid, PASSIVE, Via, Who, answer, handoff, hook, incoming, media_route, no};
use crate::boxhost::{BoxHost, BoxState};
use crate::error::{Result, bad};
use crate::http::{Resp, empty, header_str, json, json_with};
use crate::rows::{BoxUser, ComputerRow};
use crate::trust::{Credential, Reach, may};
use crate::tunnels::{HOME_HEADER, TUNNEL_PROTOCOL};

impl Grid {
    /// `GET /api/computers/<id>/tunnel` with `Upgrade: wisp-tunnel`: the computer holds its tunnel open.
    pub(super) fn tunnel(self: &Arc<Self>, req: http::Request<Incoming>, who: &Who, id: &str) -> Result<Resp> {
        let c = who.credential().ok_or_else(|| bad("This device isn't signed in.", 401))?;
        if let Some(r) = no(&may(c, Reach::GridTunnel)) {
            return Ok(r);
        }
        let Who::Device(u, d) = who else { return Err(bad("This device isn't signed in.", 401)) };
        let comp = self
            .accounts
            .computer(id)?
            .filter(|c| c.user_id == u.id && c.device_id == d.id)
            .ok_or_else(|| bad("The grid doesn't know this computer any more.", 404))?;
        if !header_str(req.headers(), "upgrade").eq_ignore_ascii_case(TUNNEL_PROTOCOL) {
            return Err(bad(format!("Upgrade: {TUNNEL_PROTOCOL}"), 400));
        }
        let home = header_str(req.headers(), HOME_HEADER).to_owned();
        if self.tunnels.held_elsewhere(&comp.id, &home) {
            return Err(bad(
                "Another wisp is connected as this computer (a copy of its wisp folder, signed in as it). Stop that wisp: this one connects as soon as it's gone.",
                409,
            ));
        }
        let me = self.clone();
        let cid = comp.id.clone();
        let now = self.clock.now_ms();
        let owner = u.id.clone();
        tokio::spawn(async move {
            match hyper::upgrade::on(req).await {
                Ok(up) => {
                    let _ = me.accounts.seen_computer(&cid);
                    // its owner's open pages say Online once the tunnel is up, and Offline once it's gone; webhook
                    // calls held while it was away go to it as soon as it's up, in order (ADR-0147), however long
                    // the handshake took
                    let up_now = || {
                        me.held.kick(&cid);
                        me.notify(&owner);
                    };
                    let _ = me.tunnels.accept(&cid, &home, up, now, up_now).await;
                    me.notify(&owner);
                }
                Err(e) => tracing::warn!("grid: tunnel {cid}: {e}"),
            }
        });
        let mut r = crate::http::respond(
            101,
            "",
            empty(),
            &[("upgrade", TUNNEL_PROTOCOL.to_owned()), ("connection", "Upgrade".to_owned()), ("cache-control", String::new())],
        );
        *r.status_mut() = http::StatusCode::SWITCHING_PROTOCOLS;
        Ok(r)
    }

    /// A computer (or a page on it, `preview`) through its tunnel: only its own user's device reaches it.
    pub(super) async fn computer_reach(&self, req: http::Request<Incoming>, c: &ComputerRow, preview: Option<u16>) -> Result<Resp> {
        let Some(owner) = self.accounts.user_by_id(&c.user_id)?.filter(|u| u.disabled == 0) else {
            return Ok(self.not_found(&req, "No such computer", "Nothing answers at this address."));
        };
        // a webhook trigger's call by its URL's token (edge_hook.rs, ADR-0147): no sign-in
        if preview.is_none()
            && let Some(token) = hook::token_of(req.method(), req.uri().path())
        {
            let token = token.to_owned();
            return self.computer_hook(req, c, &token).await;
        }
        // a page on the computer at its own address (ADR-0199): the one-time link from the computer's address becomes
        // that address's own sign-in, as a box's does (edge_preview.rs)
        if preview.is_some() && req.uri().path() == "/_grid/auth" {
            return self.preview_sign_in(&req, &owner, &c.label);
        }
        let go = format!("/go?computer={}", c.id);
        let req = if preview.is_some() {
            req
        } else {
            match self.address_own(req, &c.label, &owner, &go, !self.tunnels.online(&c.id)) {
                handoff::Own::Done(r) => return Ok(r),
                handoff::Own::Next(r) => r,
            }
        };
        let mut req = req;
        let who = self.who(req.headers());
        let here = match (&who, preview) {
            (Who::Nobody, None) => self.address_user(req.headers(), &c.label, &owner),
            _ => None,
        };
        // the phone's <img> of a link its device asked for (edge_media.rs): checked after every other way in
        let signed = matches!((&who, &here, preview), (Who::Nobody, None, None)) && self.signed_media(&mut req, &c.label, &owner);
        // nobody else signed in at a preview address: its own sign-in (a link from the computer's address), checked as a
        // box's page checks it (a browser without one is sent for a link, a post from elsewhere is refused)
        if let (Some(port), None) = (preview, who.credential())
            && let Some(r) = self.preview_refused(&req, &owner, &c.label, port)?
        {
            return Ok(r);
        }
        let previewed = preview.is_some() && who.credential().is_none();
        let cred = match (who.credential(), &here) {
            (Some(c), _) => c,
            (None, Some(_)) => Credential::Cookie,
            (None, None) if signed => Credential::Device,
            (None, None) if previewed => Credential::Preview,
            (None, None) => {
                let pq = req.uri().path_and_query().map_or("/", |p| p.as_str()).to_owned();
                return Ok(self.sign_in_at(req.method(), req.headers(), &pq, &go));
            }
        };
        if let Some(r) = no(&may(cred, if preview.is_some() { Reach::Preview } else { Reach::Computer }))
            .filter(|_| !(preview.is_some() && cred == Credential::Device))
        {
            return Ok(r);
        }
        if !signed && !previewed && here.is_none() && who.user().is_none_or(|u| u.id != c.user_id) {
            return Err(bad("That computer isn't yours.", 403));
        }
        if preview.is_none() && req.uri().path() == media_route::MEDIA && req.method() == Method::POST {
            return self.sign_media(req, &who, &c.label).await;
        }
        // a page on the computer at its own address: a one-time link there (the phone app's My Stuff apps, ADR-0199)
        if preview.is_none() && req.uri().path() == "/_grid/preview" && req.method() == Method::GET {
            let q = req.uri().query().unwrap_or_default().to_owned();
            return self.preview_link(&q, req.headers(), &owner, cred, &c.label, false);
        }
        if cred == Credential::Cookie && self.foreign_origin(req.method(), req.headers(), &c.label) {
            return Err(bad("forbidden origin", 403));
        }
        if req.uri().path() == "/_grid/state" {
            let state = if self.tunnels.online(&c.id) { "running" } else { "offline" };
            return Ok(json(200, &json!({ "state": state, "name": c.name })));
        }
        // its waiting page (QA round 10 Grid #2): while it's offline, the page; once it's back, what was asked for
        // (a preview's too, on its own address: its page waits the same way)
        if req.uri().path() == answer::WAITING {
            let online = self.tunnels.online(&c.id);
            let store = [("cache-control", "no-store".to_owned())];
            // its poll: 200 {online}, never a 503 in the console every few seconds
            if !answer::Asker::of(req.method(), req.headers()).page {
                return Ok(crate::http::json_with(200, &serde_json::json!({ "online": online }), &store));
            }
            let next = super::query(req.uri().query().unwrap_or_default(), "r").unwrap_or_default();
            if online {
                return Ok(crate::http::redirect(crate::http::safe_path(&next, "/"), &store));
            }
            let here = req.uri().path_and_query().map_or(answer::WAITING, |p| p.as_str()).to_owned();
            return Ok(self.offline(&answer::Asker { page: true, viewer: None }, c, &here));
        }
        let mut req = req;
        bearer_has_no_origin(cred, &mut req);
        // a page's websocket (its live reload, ADR-0244)
        let down = (preview.is_some() && !header_str(req.headers(), "upgrade").is_empty()).then(|| hyper::upgrade::on(&mut req));
        let (mut head, body) = req.into_parts();
        let path = head.uri.path_and_query().map_or("/", |p| p.as_str()).to_owned();
        head.uri = format!("http://{}{path}", c.label).parse().map_err(|_| bad("Bad path.", 400))?;
        computer_marks(&mut head.headers, preview);
        let asker = answer::Asker::of(&head.method, &head.headers);
        if let Some(down) = down {
            return self.tunnels.socket(&c.id, head, down).await.unwrap_or_else(|| Ok(self.offline(&asker, c, &path)));
        }
        let req = http::Request::from_parts(head, incoming(body));
        Ok(self.tunnels.forward(&c.id, req, preview.is_some()).await.unwrap_or_else(|| self.offline(&asker, c, &path)))
    }

    pub(super) async fn edge(&self, req: http::Request<Incoming>, handle: &str) -> Result<Resp> {
        let Some(user) = self.accounts.user_by_handle(handle)?.filter(|u| u.disabled == 0) else {
            return Ok(self.not_found(&req, "Nobody here", "There's nobody with that handle here."));
        };
        // what this address is as an MCP server, and who signs in to it (RFC 9728, ADR-0156): asked before any sign-in
        if let Some(r) = self.mcp_resource_meta(req.method(), req.uri().path(), handle) {
            return Ok(r);
        }
        // a team's hub (ADR-0148): its members by role, and its deploy keys
        if let Some(hub) = self.teams.hub_by_user(&user.id)? {
            return self.hub_edge(req, &user, &hub).await;
        }
        let mut req = match self.address_own(req, handle, &user, "/go", false) {
            handoff::Own::Done(r) => return Ok(r),
            handoff::Own::Next(r) => r,
        };
        let who = self.who(req.headers());
        // an API key opens this address only (never a computer's, a sandbox's or the grid's own API: `trust`)
        let key = match who {
            Who::Nobody => self.keys.check(header_str(req.headers(), "authorization"))?,
            _ => None,
        };
        // a harness's MCP token (ADR-0156), given for this address: its person; one that isn't good is a 401 to refresh on
        let mcp = match (&key, &who) {
            (None, Who::Nobody) => match self.mcp_bearer(req.headers(), handle)? {
                Some(Ok(u)) => Some(u),
                Some(Err(r)) => return Ok(r),
                None => None,
            },
            _ => None,
        };
        // a browser signed in here from the grid's pages (`/go`, `handoff.rs`)
        let here = match (&key, &who, &mcp) {
            (None, Who::Nobody, None) => self.address_user(req.headers(), handle, &user),
            _ => None,
        };
        let (cred, owner) = match (&key, who.credential(), here) {
            (Some((u, _)), _, _) => (Credential::Key, Some(u.id.clone())),
            (None, None, None) if mcp.is_some() => (Credential::Mcp, mcp.as_ref().map(|u| u.id.clone())),
            (None, Some(c), _) => (c, who.user().map(|u| u.id.clone())),
            (None, None, Some(u)) => (Credential::Cookie, Some(u.id)),
            // the phone's <img> of a link its device asked for (edge_media.rs): checked after every other way in
            (None, None, None) if self.signed_media(&mut req, handle, &user) => (Credential::Device, Some(user.id.clone())),
            // an MCP server's webhook delivery (ADR-0146): the box's wisp checks its signature; the box sees it as no one
            (None, None, None) if events_hook(req.method(), req.uri().path()) => (Credential::Hook, Some(user.id.clone())),
            // an MCP client with no token: the 401 it signs in from (RFC 9728), never a sign-in page
            (None, None, None) if req.uri().path() == crate::mcp_oauth::MCP_PATH => return Ok(self.mcp_challenge(handle, false)),
            (None, None, None) => {
                let pq = req.uri().path_and_query().map_or("/", |p| p.as_str()).to_owned();
                return Ok(self.sign_in_at(req.method(), req.headers(), &pq, "/go"));
            }
        };
        if let Some(r) = no(&may(cred, Reach::Box)).filter(|_| cred != Credential::Session) {
            return Ok(r);
        }
        if let Some(r) = mcp_path_only(cred, req.uri().path()) {
            return Ok(r);
        }
        if cred == Credential::Cookie && self.foreign_origin(req.method(), req.headers(), handle) {
            return Err(bad("forbidden origin", 403));
        }
        // another user's key is refused outright, like their device token
        if owner.is_none_or(|id| id != user.id) {
            return Err(bad("That wisp isn't yours.", 403));
        }
        if req.uri().path() == media_route::MEDIA && req.method() == Method::POST {
            return self.sign_media(req, &who, handle).await;
        }
        // a page in the box at its own address: a one-time link there (edge_preview.rs)
        if req.uri().path() == "/_grid/preview" && req.method() == Method::GET {
            let q = req.uri().query().unwrap_or_default().to_owned();
            return self.preview_link(&q, req.headers(), &user, cred, handle, true);
        }
        let mut req = req;
        bearer_has_no_origin(cred, &mut req);
        // the box's wisp speaks for a key with the `apikey` set (never key management), for a hook with `public` (open
        // routes only, never the owner's): wisp-api auth.rs
        if let Some(v) = if key.is_some() { Some("key") } else { (cred == Credential::Hook).then_some("hook") } {
            req.extensions_mut().insert(Via(v));
        }
        self.proxy(req.map(incoming), &BoxUser::user(&user), handle).await
    }

    /// Starts the box in the background (unless a start is under way): what its waiting page waits for.
    fn start_behind(&self, bu: &BoxUser) {
        if self.boxes.state(&bu.id) == BoxState::Starting {
            return;
        }
        let (boxes, who) = (self.boxes.clone(), bu.clone());
        tokio::spawn(async move {
            if let Err(e) = boxes.ensure(&who, false).await {
                tracing::info!("grid: opening {}: {e}", who.handle);
            }
        });
    }

    /// A request into a box (the user's own, or a sandbox): woken unless passive, counted as use until answered.
    pub(super) async fn proxy(&self, req: http::Request<crate::http::Body>, bu: &BoxUser, handle: &str) -> Result<Resp> {
        let path = req.uri().path().to_owned();
        if path == "/_grid/state" {
            // what its waiting page shows: its place in line, or why its last start didn't work
            // a page still asking: whoever waits in line for it is still there
            self.boxes.still_waiting(&bu.id);
            let mut s = json!({ "state": self.boxes.state(&bu.id).as_str() });
            if let Some(at) = self.boxes.queued_at(&bu.id) {
                s["position"] = json!(at);
            }
            if let Some(e) = self.boxes.last_error(&bu.id) {
                s["error"] = json!(e);
            }
            return Ok(json_with(200, &s, &[("cache-control", "no-store".into())]));
        }
        if path == "/_grid/start" && req.method() == Method::POST {
            // its waiting page's Try again: the old failure forgotten now, the start behind it
            self.boxes.forget_failure(&bu.id);
            self.start_behind(bu);
            return Ok(json_with(202, &json!({ "state": self.boxes.state(&bu.id).as_str() }), &[("cache-control", "no-store".into())]));
        }
        if path == "/_grid/stop" && req.method() == Method::POST {
            let was = self.boxes.stop(&bu.id, "stopped").await?;
            return Ok(json(200, &json!({ "stopped": was })));
        }
        let h = req.headers();
        let passive = header_str(h, PASSIVE) == "1" || header_str(h, "x-wisp-relay") == "1";
        if passive && self.boxes.state(&bu.id) != BoxState::Running {
            return Ok(json_with(503, &json!({ "error": "This box is asleep.", "asleep": true }), &[("retry-after", "20".into())]));
        }
        self.boxes.reap_if_exited(&bu.id);
        // a browser opening a box that isn't up: its waiting page at once, the start in the background (not a blank
        // tab for up to `startMs`); the page follows `/_grid/state` and opens what was asked for once it's running
        if self.boxes.state(&bu.id) != BoxState::Running && crate::http::wants_html(req.method(), h) {
            // a start that just failed: the page says why, with Try again (`/_grid/start`), not another start
            if let Some(why) = self.boxes.failed_lately(&bu.id) {
                return Ok(self.waking_failed(why));
            }
            self.boxes.forget_failure(&bu.id);
            self.start_behind(bu);
            return Ok(self.waking(&bu.id));
        }
        let watching = passive && path == "/api/events" && req.method() == Method::GET;
        // a command or a sync message is use only if it writes, which the box's wisp knows and the grid can't (it never
        // reads the body): the box's own `lastActivityAt` says it, read at every tick. Otherwise a link's sub, or a
        // read-only command (a hub asking its sandbox about its task each minute), kept the box up forever.
        let box_says = req.method() == Method::POST && matches!(path.as_str(), "/api/cmd" | "/api/events");
        // reaching a box that's up is use only for a request that is (a start always is: the box counts it)
        let quiet = (passive || box_says) && self.boxes.state(&bu.id) == BoxState::Running;
        // in a task of its own: a caller that hangs up mid-start (an app's connect given up on, a closed tab) dropped the
        // start half-way, and the box stayed `Starting` for good: never started again (`start_behind` waits on a start
        // under way), every passive look 503 asleep, its sandbox task a blank page
        let (boxes, who) = (self.boxes.clone(), bu.clone());
        let ensured =
            tokio::spawn(async move { boxes.ensure(&who, quiet).await }).await.map_err(|e| bad(format!("The start stopped: {e}"), 503));
        let running = match ensured.and_then(|r| r) {
            Ok(r) => r,
            // in line for room: a caller that isn't a page hears when to ask again
            Err(e) if self.boxes.state(&bu.id) == BoxState::Queued => {
                let body = json!({ "error": e.to_string(), "queued": true, "position": self.boxes.queued_at(&bu.id) });
                return Ok(json_with(503, &body, &[("retry-after", "10".into()), ("cache-control", "no-store".into())]));
            }
            Err(e) => return Err(e),
        };
        // a passive event stream is someone watching (another wisp's link, a hub's to its sandbox): it never holds the
        // box up, so a link that stays open all day doesn't keep its peer awake all day; the box stops, the stream ends,
        // and the watcher looks every 20 s without waking it. Any other request is in flight until it's answered.
        let busy =
            std::sync::Mutex::new(if watching { crate::boxhost::Busy::none() } else { self.boxes.begin(&bu.id, !passive && !box_says) });
        let secret = self.boxes.secret(&bu.id).unwrap_or_default();
        let (mut head, body) = req.into_parts();
        let via = head.extensions.remove::<Via>();
        // who is asking (Caddy's X-Forwarded-For), read before the marks go: the box's usage stats are counted
        // from the grid's address otherwise, so every user looked like they were in Falkenstein
        let client = crate::http::client_ip(head.extensions.get::<super::common::Peer>().map(|p| p.0), &head.headers);
        let pq = head.uri.path_and_query().map_or("/", |p| p.as_str()).to_owned();
        head.uri = format!("http://127.0.0.1:{}{pq}", running.port).parse().map_err(|_| bad("Bad path.", 400))?;
        let public = self.cfg.instance_url(handle);
        let fwd_host = public.split("://").nth(1).unwrap_or_default().to_owned();
        // every one of the grid's marks a client sent (`trust::MARKS`): the box's wisp believes x-wisp-preview
        // from behind its proxy secret and would pass the request to that port on its loopback
        let marks: Vec<_> = head.headers.keys().filter(|k| crate::trust::is_mark(k.as_str())).cloned().collect();
        for k in marks {
            head.headers.remove(k);
        }
        for k in ["authorization", "cookie", PASSIVE, "x-wisp-relay"] {
            head.headers.remove(k);
        }
        let set = |h: &mut HeaderMap, k: &'static str, v: &str| {
            if let Ok(v) = v.parse() {
                h.insert(k, v);
            }
        };
        set(&mut head.headers, "x-wisp-proxy-secret", &secret);
        set(&mut head.headers, "x-forwarded-host", &fwd_host);
        set(&mut head.headers, "x-forwarded-proto", &self.cfg.scheme);
        if client.parse::<std::net::IpAddr>().is_ok_and(|ip| !ip.is_loopback()) {
            set(&mut head.headers, "x-wisp-proxy-client-ip", &client);
        }
        if let Some(Via(v)) = via {
            set(&mut head.headers, "x-wisp-proxy-via", v);
        }
        set(&mut head.headers, "host", &format!("127.0.0.1:{}", running.port));
        let up = self
            .client
            .request(http::Request::from_parts(head, body))
            .await
            .map_err(|e| bad(format!("Your wisp didn't answer: {e}"), 502))?;
        let (mut parts, b) = up.into_parts();
        // a page in the box sets cookies for its own address only, never for the grid's other names (cookie tossing)
        crate::tunnels::host_only_cookies(&mut parts.headers);
        // the request counts as open (and, unless passive, as use) until its answer has been read
        let b = b.map_err(std::io::Error::other).map_frame(move |f| {
            let _ = &busy;
            f
        });
        Ok(http::Response::from_parts(parts, b.boxed()))
    }
}

/// The one way into a box without signing in: an MCP server's webhook delivery to a connector's subscription
/// (`POST /api/connectors/events/<token>`, wisp.connectors, ADR-0146). The token is random and the body is signed
/// (Standard Webhooks), both checked by the box's wisp; anything else here still asks for a sign-in.
pub fn events_hook(method: &Method, path: &str) -> bool {
    *method == Method::POST
        && path
            .strip_prefix("/api/connectors/events/")
            .is_some_and(|t| (8..=64).contains(&t.len()) && t.bytes().all(|b| b.is_ascii_alphanumeric()))
}

/// An MCP token opens its address's MCP server only (ADR-0156): anything else there is refused, never passed on.
pub fn mcp_path_only(cred: Credential, path: &str) -> Option<Resp> {
    (cred == Credential::Mcp && path != crate::mcp_oauth::MCP_PATH)
        .then(|| crate::http::json(403, &serde_json::json!({ "error": "an MCP token opens /api/mcp at its address, nothing else" })))
}

/// A device token or an API key was checked here, and a bearer token is never sent by a browser on its own, so the
/// request can't be a forged cross-site one: it goes on without the caller's Origin. The phone app's webview says
/// `Origin: https://localhost`, which the box's wisp refuses on every write (`forbidden origin`, 403): its sync POSTs
/// failed, the client reopened the stream for each, and the box showed online/offline over and over (2026-11-23).
/// A cookie keeps its Origin (`foreign_origin` and the box's own check are what stop CSRF there).
fn bearer_has_no_origin<B>(cred: Credential, req: &mut http::Request<B>) {
    if matches!(cred, Credential::Device | Credential::Key | Credential::Mcp) {
        req.headers_mut().remove(http::header::ORIGIN);
    }
}

/// What a computer's wisp gets: never the grid's sign-in nor a mark someone else set; for a page, its port and its own
/// cookies.
fn computer_marks(h: &mut http::HeaderMap, preview: Option<u16>) {
    let own = preview.and_then(|_| super::preview::page_cookies(h)).and_then(|c| c.parse().ok());
    // only the grid's own route marks a request to a computer as a routed message (`route.rs`)
    for k in ["authorization", "cookie", "x-wisp-tunnel", "x-wisp-preview", crate::page_socket::MARK, crate::route::ROUTE_MARK] {
        h.remove(k);
    }
    if let Some(v) = own {
        h.insert("cookie", v);
    }
    if let Some(v) = preview.and_then(|p| p.to_string().parse().ok()) {
        h.insert("x-wisp-preview", v);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_connectors_event_delivery_comes_in_unsigned_in() {
        let token = "AbCdEf0123456789xyzXYZ01";
        assert!(events_hook(&Method::POST, &format!("/api/connectors/events/{token}")));
        assert!(!events_hook(&Method::GET, &format!("/api/connectors/events/{token}")), "a POST only");
        assert!(!events_hook(&Method::POST, "/api/connectors/events/"), "no token");
        assert!(!events_hook(&Method::POST, "/api/connectors/events/short"), "too short to be one");
        assert!(!events_hook(&Method::POST, &format!("/api/connectors/events/{token}/more")), "nothing under it");
        assert!(!events_hook(&Method::POST, "/api/connectors/events/../../cmd"));
        assert!(!events_hook(&Method::POST, &format!("/api/connectors/list/{token}")));
        assert!(!events_hook(&Method::POST, "/api/cmd"));
    }
}
