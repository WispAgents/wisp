//! A guest's door into one task on a computer (ADR-0181): `<computer>--<handle>/_guest/<token>[/events|/send]`, before
//! any sign-in. Counted per address and per link before any lookup; a link that isn't live is the same 404 whatever the
//! reason; the first browser binds it (`guests.rs`) and any other is refused. What goes through: the method, the path,
//! `accept`, `content-type`, `last-event-id` and the body (16 KB at most), marked `x-wisp-route: guest`; never a cookie,
//! a credential, a grid mark or `x-forwarded-*`. wisp on the computer checks the token again itself.
//!
//! `/api/guests` and `/api/guests/<id>`: wisp on a computer (its device token) makes, lists and revokes its links.

use http::{HeaderMap, Method};
use hyper::body::Incoming;
use serde_json::{Value, json};

use super::{Grid, Who, no};
use crate::error::{Result, bad};
use crate::guests::{Browser, CREATES_PER_MINUTE, PER_IP_PER_MINUTE, PER_LINK_PER_MINUTE, cookie_of, path_of, set_cookie, task_id};
use crate::http::{Resp, header_str, html, json, json_with, parse_body, read_bytes};
use crate::pages::{self, MessagePage, Tone};
use crate::rows::ComputerRow;
use crate::trust::{Credential, Reach, may};

/// What the grid marks a guest's request with (`x-wisp-route: guest`).
pub const GUEST_MARK: &str = "guest";
/// A guest's message, as wisp takes it (4 000 characters, with room for JSON).
pub const SEND_MAX: usize = 16 * 1024;
/// The headers a guest's request keeps.
const KEEP: &[&str] = &["accept", "content-type", "last-event-id", "accept-language"];

/// Whether this request is for a guest's door (any method: the door itself says what it takes).
pub fn is_guest_path(path: &str) -> bool {
    path.starts_with("/_guest/")
}

impl Grid {
    fn guest_page(&self, status: u16, title: &str, text: &str, extra: &[(&'static str, String)]) -> Resp {
        let m = MessagePage { title: title.into(), text: text.into(), link: None, tone: Tone::Plain, user: None };
        let mut h: Vec<(&'static str, String)> = vec![
            ("cache-control", "no-store".to_owned()),
            ("referrer-policy", "no-referrer".to_owned()),
            ("x-robots-tag", "noindex".to_owned()),
        ];
        h.extend_from_slice(extra);
        html(status, pages::message_page(&self.page, &m), &h)
    }

    fn guest_ended(&self, page: bool) -> Resp {
        if page {
            return self.guest_page(404, "This link has ended", "Ask whoever shared it for a new one.", &[]);
        }
        json(404, &json!({ "error": "This link has ended.", "ended": true }))
    }

    /// `<computer>--<handle>/_guest/…`: one task, live, for whoever holds the link, in one browser.
    pub(super) async fn computer_guest(&self, req: http::Request<Incoming>, c: &ComputerRow, ip: &str) -> Result<Resp> {
        if let Some(r) = no(&may(Credential::Webhook, Reach::Guest)) {
            return Ok(r);
        }
        let page = *req.method() == Method::GET && header_str(req.headers(), "accept").contains("text/html");
        let Some((token, what)) = path_of(req.uri().path()).map(|(t, w)| (t.to_owned(), w.to_owned())) else {
            return Ok(self.guest_ended(page));
        };
        let what = what.as_str();
        let allowed = matches!((req.method().as_str(), what), ("GET", "" | "events") | ("POST", "send"));
        if !allowed {
            return Ok(self.guest_ended(page));
        }
        let now = self.clock.now_ms();
        // counted before any hashing or lookup, so guessing costs the guesser
        self.limits.hit(&format!("guest|{ip}"), PER_IP_PER_MINUTE, now)?;
        let Some(link) = self.guests.check(&token)?.filter(|g| g.computer_id == c.id && g.user_id == c.user_id) else {
            return Ok(self.guest_ended(page));
        };
        self.limits.hit(&format!("guestlink|{}", link.id), PER_LINK_PER_MINUTE, now)?;
        let owner = self.accounts.user_by_id(&c.user_id)?.map(|u| u.handle).unwrap_or_default();
        let secret = cookie_of(header_str(req.headers(), "cookie")).map(str::to_owned);
        let bind = match self.guests.browser(&link, secret.as_deref(), ip)? {
            Browser::Same => None,
            Browser::First(s) => Some(set_cookie(&s)),
            Browser::Other => {
                let text = format!("A guest link works in one browser. Ask {owner} for a new one.");
                if page {
                    return Ok(self.guest_page(403, "This link is open in another browser", &text, &[]));
                }
                return Ok(json(403, &json!({ "error": text, "otherBrowser": true })));
            }
        };
        let (head, body) = req.into_parts();
        let body = if what == "send" {
            match read_bytes(body, SEND_MAX).await {
                Ok(b) => crate::http::full(b),
                Err(_) => return Ok(json(413, &json!({ "error": "That message is too long." }))),
            }
        } else {
            crate::http::empty()
        };
        if !self.tunnels.online(&c.id) {
            return Ok(self.guest_offline(page, &c.name, bind));
        }
        let mut b = http::Request::builder().method(head.method.clone()).uri(format!("http://{}{}", c.label, head.uri.path()));
        for k in KEEP {
            if let Some(v) = head.headers.get(*k) {
                b = b.header(*k, v.clone());
            }
        }
        b = b.header(crate::route::ROUTE_MARK, GUEST_MARK);
        let out = b.body(body).map_err(|_| bad("Bad request.", 400))?;
        let Some(mut r) = self.tunnels.forward(&c.id, out, false).await else {
            return Ok(self.guest_offline(page, &c.name, bind));
        };
        if let Some(v) = bind.and_then(|v| v.parse().ok()) {
            r.headers_mut().append("set-cookie", v);
        }
        Ok(r)
    }

    fn guest_offline(&self, page: bool, name: &str, bind: Option<String>) -> Resp {
        let mut extra: Vec<(&'static str, String)> = vec![("refresh", "15".to_owned())];
        if let Some(c) = bind {
            extra.push(("set-cookie", c));
        }
        if page {
            let text = format!("{name} is offline. This page comes back by itself when it’s on again.");
            return self.guest_page(503, "Offline for now", &text, &extra);
        }
        extra.retain(|(k, _)| *k == "set-cookie");
        extra.push(("retry-after", "15".to_owned()));
        extra.push(("cache-control", "no-store".to_owned()));
        json_with(503, &json!({ "error": format!("{name} is offline."), "offline": true }), &extra)
    }

    /// `/api/guests` and `/api/guests/<id>`: the calling device's computer's live guest links.
    pub(super) fn guests_route(&self, method: &Method, id: Option<&str>, h: &HeaderMap, bytes: &[u8], who: &Who) -> Result<Resp> {
        let cred = who.credential().ok_or_else(|| bad("Sign in first.", 401))?;
        if let Some(r) = no(&may(cred, Reach::GridGuests)) {
            return Ok(r);
        }
        let Who::Device(user, dev) = who else { return Err(bad("Sign in with wisp on a computer first.", 401)) };
        let Some(c) = self.accounts.computers(&user.id)?.into_iter().find(|c| c.device_id == dev.id) else {
            return Err(bad("Put this computer on the grid first (wisp computer on).", 409));
        };
        match (method.as_str(), id) {
            ("GET", None) => Ok(json(200, &json!({ "guests": self.guests.list(&c.id)? }))),
            ("POST", None) => {
                self.limits.hit(&format!("guestmake|{}", user.id), CREATES_PER_MINUTE, self.clock.now_ms())?;
                let task = task_id(parse_body(h, bytes)?.get("task"))?;
                let (view, token) = self.guests.create(&user.id, &c.id, &task)?;
                tracing::info!("grid: {} made guest link {} on {}", user.handle, view.id, c.label);
                let mut v = serde_json::to_value(&view)?;
                v["url"] = Value::String(format!("{}/_guest/{token}", self.cfg.instance_url(&c.label)));
                Ok(json(201, &v))
            }
            ("DELETE", Some(id)) => {
                if self.guests.revoke(&user.id, &c.id, id)? {
                    tracing::info!("grid: {} revoked guest link {id}", user.handle);
                    Ok(json(200, &json!({ "ok": true })))
                } else {
                    Ok(json(404, &json!({ "error": "No such link." })))
                }
            }
            _ => Ok(json(404, &json!({ "error": "not found" }))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_guest_paths_are_the_door() {
        assert!(is_guest_path("/_guest/wgg_x"));
        assert!(!is_guest_path("/_guestx"));
        assert!(!is_guest_path("/api/guests"));
    }
}
