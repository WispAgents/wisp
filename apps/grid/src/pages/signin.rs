//! The signed-out site: one page that says what a grid is, the way in, and what you get (`/`, `/signin`), and the
//! dev grid's any-email sign-in.

use super::icons::{ARROW, CHEV};
use super::in_app::in_app_browser;
use super::join::{Join, in_app_box, join_box};
use super::scripts::INAPP_JS;
use super::site::{site_foot, site_head};
use super::{PageCfg, Provider, esc};
use crate::http::encode_component;

/// One of trywisp.dev's spirits, standing still: the site's own drawing (docs/assets/field/spirits.js).
const SPIRIT: &str = r##"<svg class="spirit" viewBox="0 0 64 64" aria-hidden="true"><path d="M13.5 34C13.5 21 22 13 32 13s18.5 8 18.5 21v22l-4.6-4-4.6 4-4.6-4-4.7 4-4.6-4-4.6 4-4.6-4-4.7 4z" fill="#2fb39f"/><path d="M21.5 36q3.5-4.5 7 0M35.5 36q3.5-4.5 7 0M28 43q4 4 8 0" fill="none" stroke="#15131c" stroke-width="2.4" stroke-linecap="round"/></svg>"##;

/// Whether the grid has room (no counts: see `join_box`).
#[derive(Debug, Clone, Default)]
pub struct Seats {
    /// Seats left, when the grid has a cap; `Some(0)` is full.
    pub left: Option<i64>,
    /// An allow list decides who gets in.
    pub invite: bool,
    /// Sign-ups are closed.
    pub closed: bool,
}

/// The sign-in page (`/` signed out, `/signin`).
#[derive(Debug, Clone, Default)]
#[allow(clippy::struct_excessive_bools)] // what the page shows, each on its own
pub struct SignInPage {
    /// The grid's ways to sign in, in its order.
    pub providers: Vec<Provider>,
    pub seats: Seats,
    /// Where to go once signed in (a safe path), or empty.
    pub ret: String,
    pub error: String,
    /// Signing in to link a second way to an account.
    pub linking: bool,
    /// Turned away at sign-in with a verified email that's on the waitlist.
    pub waitlisted: bool,
    /// The `PostHog` project key, on the hosted grid only.
    pub analytics: Option<String>,
    /// The caller's user agent (an app's own browser gets the way out).
    pub ua: String,
    /// The way this browser signed in last (#10): first, with a Last used tag.
    pub last: String,
    /// `/signin` itself: the page opens at the way in, its first button focused.
    pub focus: bool,
    /// Teams may sign in with their own SSO here (ADR-0152): the page asks for the team.
    pub team_sso: bool,
    /// The grid has a reviewer's password sign-in (ADR-0170): a quiet link to it under the ways in.
    pub password: bool,
}

pub fn sign_in_page(cfg: &PageCfg, p: &SignInPage) -> String {
    let in_app = in_app_browser(&p.ua);
    let here = if p.ret.is_empty() {
        format!("{}/", cfg.public_url)
    } else {
        format!("{}/signin?return={}", cfg.public_url, encode_component(&p.ret))
    };
    let join = join_box(&Join {
        cfg,
        providers: &p.providers,
        seats: &p.seats,
        ret: &p.ret,
        error: &p.error,
        linking: p.linking,
        waitlisted: p.waitlisted,
        in_app: in_app.as_ref(),
        last: &p.last,
        apple_device: super::join::apple_device(&p.ua),
    });
    let mut more = if p.team_sso && !p.linking { team_sso_box(&p.ret) } else { String::new() };
    if p.password && !p.linking {
        more += &format!(
            r#"<p class="fine"><a href="/signin/password?return={}">Sign in with a password</a> (app reviewers)</p>"#,
            esc(&encode_component(&p.ret))
        );
    }
    let title = format!("{} · your agents keep working when your laptop closes", cfg.name);
    let mut out = site_head(&title, cfg, p.analytics.as_deref());
    out += &format!(
        r#"
<main class="narrow in">{SPIRIT}<h1 class="h1">Close the laptop. Your agents keep going.</h1>
<p class="sub">Your own wisp, running on a server. Give Claude Code, Codex or opencode a task, shut the lid, and read the answer from your phone.</p>
{}{join}{more}
{}</main>
"#,
        in_app.as_ref().map(|a| in_app_box(a, &here)).unwrap_or_default(),
        facts(cfg),
    );
    if in_app.is_some() {
        out += INAPP_JS;
    }
    if p.focus {
        out += r"<script>(()=>{const b=document.querySelector('#join .btn');if(b){b.scrollIntoView({block:'center'});b.focus({preventScroll:true})}})()</script>";
    }
    out + &site_foot(cfg)
}

/// A team that signs in with its own SSO (ADR-0152): its name, then its identity provider.
fn team_sso_box(ret: &str) -> String {
    format!(
        r#"<details class="sso"><summary>Your team signs in with its own SSO{CHEV}</summary><form method="get" action="/sso" id="sso">
    <label class="f" for="ssoTeam">Your team’s name<input class="input" id="ssoTeam" name="team" required minlength="2" maxlength="40" pattern="[a-z0-9-]+" placeholder="acme" autocomplete="organization" autocapitalize="none"></label>
    <input type="hidden" name="return" value="{}"><button class="btn" type="submit">{ARROW}Continue with SSO</button></form></details>"#,
        esc(ret)
    )
}

/// What a grid gives you, in as few words as say it.
fn facts(cfg: &PageCfg) -> String {
    let domain = esc(&cfg.domain);
    format!(
        r#"<section class="facts" id="how"><h2 class="sec">What you get</h2><ul>
<li><b>A wisp of your own</b><p>At <code>you.{domain}</code>, in a sandbox nobody else can reach. It sleeps when idle and wakes for you and your schedules.</p></li>
<li id="private"><b>Your agents, your accounts</b><p>Sign in to Claude Code, Codex and GitHub from Settings → Agents: a link and a code, no terminal. The sign-ins stay in your sandbox.</p></li>
<li id="report"><b>An answer, not a transcript</b><p>What changed and why, the tests it ran and what it couldn’t do. If it has a question, it waits on your phone.</p></li>
<li><b>From anywhere</b><p>The browser, wisp on your computer or the phone app.</p></li>
<li><b>Open source</b><p>Run the same grid on a server of yours: <code>npx wisp-agents grid init</code></p></li>
</ul></section>"#
    )
}

/// Only on a grid started with `wisp grid dev`: any email, no password.
pub fn dev_sign_in_page(cfg: &PageCfg, ret: &str, csrf: &str) -> String {
    let head = site_head(&format!("Dev sign-in · {}", cfg.name), cfg, None);
    format!(
        r#"{head}<main class="narrow"><h1 class="h1">Dev sign-in</h1>
    <p class="sub">Only on a grid started with <code>wisp grid dev</code>: any email, no password.</p>
    <form method="post" action="/auth/dev/callback">
      <input type="hidden" name="csrf" value="{}"><input type="hidden" name="return" value="{}">
      <label class="f">Email<input class="input" name="email" type="email" required autofocus placeholder="ada@example.com"></label>
      <label class="f">Name<input class="input" name="name" placeholder="Ada"></label>
      <button class="primary tall" type="submit">Sign in</button>
    </form></main>{}"#,
        esc(csrf),
        esc(ret),
        site_foot(cfg)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(last: &str, focus: bool) -> String {
        let way = |id: &str, label: &str| Provider { id: id.into(), label: label.into() };
        let p = SignInPage {
            providers: vec![way("google", "Google"), way("github", "GitHub"), way("oidc:corp", "Corp SSO")],
            last: last.into(),
            focus,
            ..SignInPage::default()
        };
        sign_in_page(&PageCfg { name: "wisp Grid".into(), domain: "grid.test".into(), public_url: "https://grid.test".into() }, &p)
    }

    #[test]
    fn the_way_used_last_comes_first_with_its_tag() {
        let fresh = page("", false);
        let gh = fresh.find("/auth/github/start").unwrap_or(usize::MAX);
        assert!(gh < fresh.find("/auth/google/start").unwrap_or(0), "GitHub first by default");
        assert!(!fresh.contains("Last used"));
        let back = page("google", false);
        let g = back.find("/auth/google/start").unwrap_or(usize::MAX);
        assert!(g < back.find("/auth/github/start").unwrap_or(0), "the last way first");
        assert!(back.contains(r#"<span class="cw">Continue with </span>Google</span><span class="last">Last used</span>"#), "{back}");
        assert!(back.contains(r#"<a class="btn first used" href="/auth/google/start">"#), "filled, with its tag beside the words");
        assert!(!fresh.contains(" used\""));
    }

    #[test]
    fn signin_lands_on_the_way_in() {
        assert!(page("", true).contains("querySelector('#join .btn')"));
        assert!(!page("", false).contains("querySelector('#join .btn')"));
    }
}
