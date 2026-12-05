//! The reviewer's sign-in (ADR-0169): `GET /signin/password` is a username and password form, `POST` checks them
//! against grid.json's `auth.reviewer` and signs in to its one account. App store reviewers can't use their own
//! accounts or make one, and every other way in here is a provider. With no `auth.reviewer` both answer 404, and
//! `/signin` shows no link to them.
//!
//! A guess costs scrypt (~50 ms), so: at most 5 tries a minute per address and 20 a minute in all, the username is
//! compared before any hashing, and the hash runs off the async workers (`off_the_workers`, the shares' pool).

use http::HeaderMap;
use subtle::ConstantTimeEq as _;

use super::{COOKIE, Grid, query};
use crate::error::{Result, bad};
use crate::http::{CookieOptions, Resp, add_cookie, client_ip, cookie, html, parse_body, redirect, safe_path, str_of};
use crate::pages::{self, MessagePage, Tone};

/// The provider name of the reviewer's identity: `password:<username>` signs in to the same account every time.
pub const PROVIDER: &str = "password";

impl Grid {
    /// `GET /signin/password?return=…`
    pub(super) fn reviewer_form(&self, q: &str, error: &str, status: u16) -> Result<Resp> {
        if self.signin.live().cfg.reviewer.is_none() {
            return Err(bad("This grid has no password sign-in.", 404));
        }
        let ret = safe_path(&query(q, "return").unwrap_or_default(), "").to_owned();
        let error = if error.is_empty() { String::new() } else { format!(r#"<p class="err" role="alert">{}</p>"#, pages::esc(error)) };
        let body = format!(
            r#"{error}<form method="post" action="/signin/password" class="join"><label class="f">Username<input class="input" name="username" autocomplete="username" autocapitalize="none" required maxlength="100" autofocus></label><label class="f">Password<input class="input" type="password" name="password" autocomplete="current-password" required maxlength="200"></label><input type="hidden" name="return" value="{}"><button class="primary tall">Sign in</button></form>"#,
            pages::esc(&ret)
        );
        let page = pages::message_page(
            &self.page,
            &MessagePage {
                title: "Sign in with a password".into(),
                text: "For app reviewers. Everyone else signs in with GitHub or Google.".into(),
                link: None,
                tone: Tone::Plain,
                user: None,
            },
        );
        Ok(html(status, page.replacen("</p>", &format!("</p>{body}"), 1), &[]))
    }

    /// `POST /signin/password` (a form: username, password, return)
    pub(super) async fn reviewer_sign_in(&self, h: &HeaderMap, peer: Option<std::net::IpAddr>, bytes: &[u8]) -> Result<Resp> {
        let live = self.signin.live();
        let Some(rev) = live.cfg.reviewer.clone() else { return Err(bad("This grid has no password sign-in.", 404)) };
        let now = self.clock.now_ms();
        self.limits.hit(&format!("pwsignin|{}", client_ip(peer, h)), 5, now)?;
        self.limits.hit("pwsignin", 20, now)?;
        let form = parse_body(h, bytes)?;
        let (user, pass, ret) = (str_of(form.get("username")), str_of(form.get("password")), str_of(form.get("return")));
        let back = format!("return={}", crate::http::encode_component(&ret));
        let wrong = "That username and password don't match.";
        let name_ok = bool::from(user.trim().as_bytes().ct_eq(rev.username.as_bytes())) && !rev.username.is_empty();
        if !name_ok || !crate::shares::could_be_password(&pass) {
            return self.reviewer_form(&back, wrong, 401);
        }
        let kept = rev.password_hash.clone();
        let Ok(ok) = self.off_the_workers(move || crate::shares::check_password(&kept, &pass)).await else {
            return Err(bad("Busy. Try again in a moment.", 503));
        };
        if !ok {
            tracing::info!("grid: a wrong reviewer password");
            return self.reviewer_form(&back, wrong, 401);
        }
        let idn = crate::auth::Identity {
            provider: PROVIDER.into(),
            subject: rev.username.clone(),
            email: rev.email.trim().to_lowercase(),
            email_verified: !rev.email.trim().is_empty(),
            name: if rev.name.is_empty() { rev.username.clone() } else { rev.name.clone() },
            login: rev.username.clone(),
            avatar: String::new(),
            orgs: None,
            claims: serde_json::Value::Null,
        };
        let user = self.accounts.sign_in(&live.cfg, &idn, None)?;
        let token = self.accounts.new_session(&user.id)?;
        let mut r = redirect(safe_path(&ret, "/"), &[]);
        add_cookie(
            &mut r,
            &cookie(
                COOKIE,
                &token,
                CookieOptions { secure: self.cfg.secure, max_age: Some(self.cfg.session_days * 86_400), path: None, framed: false },
            ),
        );
        Ok(r)
    }
}
