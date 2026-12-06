//! The phone apps from inside wisp (ADR-0169): Home's set-up card and Settings → General's Phone app row open one
//! dialog that joins the iPhone app's waitlist or asks for the Android app's early access, without the site. Both go
//! to wisp's own grid's `POST /api/waitlist` (the list trywisp.dev's form fills), whatever grid this wisp is signed
//! in to, or none: the phone apps are wisp's, not a team grid's. For Android the grid adds the address to the Play testers
//! group and emails the link, and answers `added` with it, or `requested` when that waits.
//!
//! What was asked is kept in grid-client's own doc (`phone-app`) and on Settings → Cloud's row (`phone`), so the card
//! leaves Home and the row says where you are, on every client, without asking the grid again.

use serde_json::{Value, json};
use wisp_grid_client_api as api;
use wisp_kernel::{Result, WireError};

use crate::net;
use crate::state::St;

/// wisp's own grid, where the phone apps' list is (`WISP_PHONE_APP_GRID` points a test or a staging grid elsewhere).
pub const OFFICIAL: &str = "https://grid.trywisp.dev";

fn grid_url(env: &dyn Fn(&str) -> Option<String>) -> String {
    env("WISP_PHONE_APP_GRID").filter(|v| !v.trim().is_empty()).unwrap_or_else(|| OFFICIAL.into()).trim_end_matches('/').to_owned()
}

/// The grid's waitlist rule (`apps/grid/src/waitlist.rs` `is_email`), so a typo is refused here, in the field.
pub fn is_email(s: &str) -> bool {
    let ok = |c: char| !(c == '@' || c.is_whitespace() || matches!(c, '<' | '>' | '"' | '\''));
    let Some((local, domain)) = s.split_once('@') else { return false };
    let Some((name, tld)) = domain.rsplit_once('.') else { return false };
    s.len() <= 254
        && (1..=64).contains(&local.chars().count())
        && local.chars().all(ok)
        && !name.is_empty()
        && name.chars().all(ok)
        && tld.chars().count() >= 2
        && tld.chars().all(ok)
}

/// What the grid answered, on top of what was kept: each phone takes the grid's access and its link (Android's at the
/// top, the iPhone's under `ios`, ADR-0174); none from a grid without that phone's early access: requested, on the list.
pub fn merged(mut kept: api::PhoneApp, email: &str, platform: &str, answer: &Value) -> api::PhoneApp {
    if kept.email != email {
        // another address: what was asked for the old one isn't this one's
        kept = api::PhoneApp { email: email.to_owned(), ..api::PhoneApp::default() };
    }
    if platform == "ios" {
        kept.ios = true;
        let ios = answer.get("ios").unwrap_or(&Value::Null);
        // added stays added, as Android's
        if kept.ios_access != "added" {
            kept.ios_access = if ios.get("access").and_then(Value::as_str) == Some("added") { "added".into() } else { "requested".into() };
        }
        if let Some(l) = ios.get("link").and_then(Value::as_str).filter(|l| l.starts_with("https://testflight.apple.com/")) {
            l.clone_into(&mut kept.ios_link);
            kept.ios_qr = wisp_grid_client_core::qr(l);
        }
    } else {
        let access = answer.get("access").and_then(Value::as_str).unwrap_or("requested");
        // added stays added: a later `requested` (the grid down for a moment) never takes a working link away
        if kept.android != "added" {
            kept.android = if access == "added" { "added".into() } else { "requested".into() };
        }
        if let Some(l) = answer.get("link").and_then(Value::as_str).filter(|l| l.starts_with("https://")) {
            l.clone_into(&mut kept.link);
            kept.qr = wisp_grid_client_core::qr(l);
        }
    }
    kept.suggested = String::new();
    kept
}

/// `grid-client.phoneApp`: what's kept, and the signed-in account's address to offer before any is used.
pub async fn get(st: &St) -> Result<api::PhoneApp> {
    let mut p = st.phone_app().await?;
    if p.email.is_empty()
        && let Ok((a, token)) = st.signed_in().await
        && let Ok((200, me)) = net::call(&st.http, "GET", &format!("{}/api/me", a.grid), Some(&token), None, &[]).await
    {
        me.pointer("/user/email").and_then(Value::as_str).filter(|e| is_email(e)).unwrap_or_default().clone_into(&mut p.suggested);
    }
    Ok(p)
}

/// `grid-client.phoneAppJoin`: the address in the iPhone's or Android's early access.
pub async fn join(st: &std::sync::Arc<St>, a: &api::PhoneAppArgs) -> Result<api::PhoneApp> {
    let email = a.email.trim().to_lowercase();
    if !is_email(&email) {
        return Err(WireError::invalid("That doesn't look like an email address."));
    }
    let platform @ ("ios" | "android") = a.platform.as_str() else {
        return Err(WireError::invalid("platform: ios or android"));
    };
    let url = format!("{}/api/waitlist", grid_url(&|k| std::env::var(k).ok()));
    let body = json!({ "email": email, "kind": "phone-app", "platform": platform, "source": "in-app" });
    let (status, v) = net::call(&st.http, "POST", &url, None, Some(&body), &[]).await?;
    if status != 200 {
        return Err(net::refused(status, &v));
    }
    let p = merged(st.phone_app().await?, &email, platform, &v);
    st.save_phone_app(p.clone()).await?;
    crate::view::publish(st);
    Ok(p)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn addresses_are_checked_as_the_grid_checks_them() {
        for ok in ["ada@x.dev", "a.b+c@mail.example.co"] {
            assert!(is_email(ok), "{ok}");
        }
        for bad in ["", "ada", "ada@x", "ada@x.d", "a b@x.dev", "ada@@x.dev", "<ada>@x.dev"] {
            assert!(!is_email(bad), "{bad}");
        }
    }

    #[test]
    fn the_official_grid_unless_a_test_points_elsewhere() {
        assert_eq!(grid_url(&|_| None), "https://grid.trywisp.dev");
        assert_eq!(grid_url(&|_| Some("http://wisp.localhost:8080/".into())), "http://wisp.localhost:8080");
        assert_eq!(grid_url(&|_| Some(" ".into())), "https://grid.trywisp.dev");
    }

    #[test]
    fn each_answer_lands_where_it_belongs() {
        let none = api::PhoneApp::default();
        // iPhone: on the list, nothing about Android
        let p = merged(none.clone(), "ada@x.dev", "ios", &json!({ "ok": true }));
        assert_eq!((p.ios, p.android.as_str(), p.email.as_str()), (true, "", "ada@x.dev"));
        // then Android, added with its link; iPhone kept
        let link = "https://play.google.com/apps/testing/dev.trywisp.mobile";
        let p = merged(p, "ada@x.dev", "android", &json!({ "access": "added", "link": link }));
        assert_eq!((p.ios, p.android.as_str(), p.link.as_str()), (true, "added", link));
        assert!(!p.qr.is_empty(), "the link as a QR code");
        // a later requested never takes the working link away
        let p = merged(p, "ada@x.dev", "android", &json!({ "access": "requested" }));
        assert_eq!((p.android.as_str(), p.link.as_str()), ("added", link));
        // a grid without early access says nothing: requested
        let p = merged(none.clone(), "bob@x.dev", "android", &json!({ "ok": true }));
        assert_eq!((p.android.as_str(), p.link.as_str()), ("requested", ""));
        // another address starts over; a link that isn't https is never kept
        let p = merged(p, "cyd@x.dev", "android", &json!({ "access": "added", "link": "javascript:alert(1)" }));
        assert_eq!((p.email.as_str(), p.android.as_str(), p.link.as_str(), p.ios), ("cyd@x.dev", "added", "", false));
    }

    #[test]
    fn the_iphones_testflight_link_lands_with_its_qr_and_a_grid_without_it_keeps_the_list() {
        let none = api::PhoneApp::default();
        let tf = "https://testflight.apple.com/join/AbC123xy";
        // a grid without iPhone early access: on the list, no link
        let p = merged(none.clone(), "ada@x.dev", "ios", &json!({ "ok": true }));
        assert_eq!((p.ios, p.ios_access.as_str(), p.ios_link.as_str()), (true, "requested", ""));
        // with it: added, the TestFlight link and its QR code; Android untouched
        let p = merged(p, "ada@x.dev", "ios", &json!({ "ios": { "access": "added", "link": tf } }));
        assert_eq!((p.ios_access.as_str(), p.ios_link.as_str(), p.android.as_str()), ("added", tf, ""));
        assert!(!p.ios_qr.is_empty(), "the TestFlight link as a QR code");
        // a later answer without it never takes the link away
        let p = merged(p, "ada@x.dev", "ios", &json!({ "ok": true }));
        assert_eq!((p.ios_access.as_str(), p.ios_link.as_str()), ("added", tf));
        // only TestFlight's links are kept
        let p = merged(none, "bob@x.dev", "ios", &json!({ "ios": { "access": "added", "link": "https://evil.example/x" } }));
        assert_eq!((p.ios_access.as_str(), p.ios_link.as_str()), ("added", ""));
    }
}
