//! One GitLab request: with the token saved for that host through the kernel's net, else as `glab`, whose sign-in the
//! user already has. A token is only ever a header here: never in an error, a log or a command line.

use std::time::Duration;

use serde_json::Value;
use wisp_gitlab_core::{Site, words};
use wisp_kernel::Ctx;
use wisp_kernel::services::{self, NetRequest};
use wisp_proc::{Env, ExecOpts, Proc, ProcError};
use wisp_ship_api::{ForgeError, ForgeResult};

const TIMEOUT: Duration = Duration::from_secs(60);
/// glab reads these ahead of its own sign-in, whatever the host.
const TOKEN_ENV: [&str; 3] = ["GITLAB_TOKEN", "GITLAB_ACCESS_TOKEN", "OAUTH_TOKEN"];

#[derive(Clone)]
pub struct Api {
    pub ctx: Ctx,
}

#[derive(Debug, Default)]
pub struct Answer {
    pub status: u16,
    /// the next page's number, "" on the last
    next: String,
    pub body: Vec<u8>,
    /// signed in with the saved token, not as glab
    pub by_token: bool,
}

impl Answer {
    pub fn ok(&self) -> bool {
        (200..300).contains(&self.status)
    }
    pub fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap_or_default()
    }
}

pub fn said(m: impl Into<String>) -> ForgeError {
    ForgeError::Said(m.into())
}

impl Api {
    /// Whatever GitLab answered; an error only when it wasn't reached. `path`: under `/api/v4`.
    pub async fn send(&self, site: &Site, method: &str, path: &str, body: Option<&Value>) -> ForgeResult<Answer> {
        match self.token(site).await? {
            Some(token) => self.with_token(site, method, path, body, &token).await,
            None => self.with_glab(site, method, path, body).await,
        }
    }

    async fn token(&self, site: &Site) -> ForgeResult<Option<String>> {
        for name in [site.secret(), site.old_secret()] {
            let token = services::reveal(&self.ctx, &name).await.map_err(|e| said(format!("{name}: {}", e.message)))?;
            if let Some(t) = token.map(|t| t.trim().to_owned()).filter(|t| !t.is_empty()) {
                return Ok(Some(t));
            }
        }
        Ok(None)
    }

    async fn with_token(&self, site: &Site, method: &str, path: &str, body: Option<&Value>, token: &str) -> ForgeResult<Answer> {
        let mut headers = vec![("Authorization".to_owned(), format!("Bearer {token}"))];
        if body.is_some() {
            headers.push(("Content-Type".into(), "application/json".into()));
        }
        let req = NetRequest {
            method: method.into(),
            url: format!("{}/api/v4{path}", site.web),
            headers,
            body: body.map(|b| b.to_string().into_bytes()).unwrap_or_default(),
            timeout_ms: u64::try_from(TIMEOUT.as_millis()).unwrap_or(0),
        };
        let net = services::net(&self.ctx).map_err(|e| said(e.message))?;
        let r = net.fetch(req).await.map_err(|e| said(format!("{} isn't answering: {}", site.host, e.message)))?;
        Ok(Answer { status: r.status, next: r.header("x-next-page").unwrap_or_default().to_owned(), body: r.body, by_token: true })
    }

    async fn with_glab(&self, site: &Site, method: &str, path: &str, body: Option<&Value>) -> ForgeResult<Answer> {
        if !site.sub().is_empty() {
            return Err(said(words::sign_in(site)));
        }
        let mut args: Vec<String> =
            ["api", path.trim_start_matches('/'), "--hostname", &site.host, "--include", "--method", method].map(str::to_owned).into();
        if body.is_some() {
            args.extend(["--header", "Content-Type: application/json", "--input", "-"].map(str::to_owned));
        }
        let mut env = Env::default().with("NO_PROMPT", "1").with("GLAB_CHECK_UPDATE", "false").with("NO_COLOR", "1");
        if !env_token_is_for(site, std::env::var("GITLAB_HOST").ok().as_deref()) {
            env = TOKEN_ENV.iter().fold(env, |e, k| e.without(*k));
        }
        let opts = ExecOpts { env, input: body.map(|b| b.to_string().into_bytes()), timeout: Some(TIMEOUT), ..ExecOpts::default() };
        let bin = std::env::var("WISP_GLAB_BIN").ok().filter(|b| !b.is_empty()).unwrap_or_else(|| "glab".into());
        let proc = self.ctx.service::<Proc>().map_err(|e| said(e.message))?;
        let out = match proc.exec(&bin, &args, opts).await {
            Ok(out) => out,
            Err(ProcError::NotFound(_)) => return Err(said(words::sign_in(site))),
            Err(e) => return Err(said(format!("glab: {e}"))),
        };
        if out.timed_out {
            return Err(said(format!("{} isn't answering: glab gave up after {} s.", site.host, TIMEOUT.as_secs())));
        }
        included(&out.stdout).ok_or_else(|| {
            let err = out.stderr_text();
            let last = err.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("it said nothing");
            said(format!("glab: {}", last.trim().chars().take(300).collect::<String>()))
        })
    }

    /// The answer, or what a refusal means.
    pub async fn ask(&self, site: &Site, project: &str, method: &str, path: &str, body: Option<&Value>) -> ForgeResult<Answer> {
        let a = self.send(site, method, path, body).await?;
        if a.ok() { Ok(a) } else { Err(said(words::refused(site, project, a.status, &a.body, a.by_token))) }
    }

    pub async fn get(&self, site: &Site, project: &str, path: &str) -> ForgeResult<Value> {
        Ok(self.ask(site, project, "GET", path, None).await?.json())
    }

    /// A list, `pages` of 100 at most.
    pub async fn list(&self, site: &Site, project: &str, path: &str, pages: u32) -> ForgeResult<Vec<Value>> {
        let sep = if path.contains('?') { '&' } else { '?' };
        let mut out = Vec::new();
        for page in 1..=pages {
            let a = self.ask(site, project, "GET", &format!("{path}{sep}per_page=100&page={page}"), None).await?;
            match a.json() {
                Value::Array(more) => out.extend(more),
                _ => break,
            }
            if a.next.is_empty() {
                break;
            }
        }
        Ok(out)
    }
}

/// Whether a token in the environment is meant for `site`: glab's rule is gitlab.com, or the host `GITLAB_HOST` names.
fn env_token_is_for(site: &Site, gitlab_host: Option<&str>) -> bool {
    match gitlab_host.map(|h| h.split_once("://").map_or(h, |(_, r)| r).trim_end_matches('/')).filter(|h| !h.is_empty()) {
        Some(h) => h.eq_ignore_ascii_case(&site.host),
        None => site.host == wisp_gitlab_core::hosts::GITLAB_COM,
    }
}

/// `glab api --include`: `HTTP/2.0 200 OK`, the headers, an empty line, the body.
fn included(out: &[u8]) -> Option<Answer> {
    let (head, body) = [&b"\r\n\r\n"[..], b"\n\n"]
        .iter()
        .filter_map(|gap| out.windows(gap.len()).position(|w| w == *gap).map(|i| (i, i + gap.len())))
        .min()
        .map_or((out, &[][..]), |(end, start)| (&out[..end], &out[start..]));
    let head = String::from_utf8_lossy(head);
    let mut lines = head.lines();
    let status = lines.next()?.strip_prefix("HTTP/")?.split_whitespace().nth(1)?.parse().ok()?;
    let next = lines.filter_map(|l| l.split_once(':')).find(|(k, _)| k.trim().eq_ignore_ascii_case("x-next-page"));
    Some(Answer { status, next: next.map(|(_, v)| v.trim().to_owned()).unwrap_or_default(), body: body.to_vec(), by_token: false })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glabs_included_headers_come_apart_from_the_body() {
        let a =
            included(b"HTTP/2.0 200 OK\nContent-Type: application/json\nX-Next-Page: 2\n\n[{\"a\":\"x\\n\\ny\"}]\n").unwrap_or_default();
        assert_eq!((a.status, a.next.as_str(), a.json()[0]["a"].as_str()), (200, "2", Some("x\n\ny")));
        let a = included(b"HTTP/1.1 404 Not Found\r\nX-Next-Page: \r\n\r\n{\"message\":\"404\"}").unwrap_or_default();
        assert_eq!((a.status, a.next.as_str(), a.ok()), (404, "", false));
        assert!(included(b"glab: not signed in").is_none());
    }

    #[test]
    fn a_token_in_the_environment_only_goes_to_the_host_it_is_for() {
        let site = |h: &str| Site { host: h.into(), web: format!("https://{h}") };
        assert!(env_token_is_for(&site("gitlab.com"), None));
        assert!(!env_token_is_for(&site("gitlab.acme.com"), None));
        assert!(env_token_is_for(&site("gitlab.acme.com"), Some("https://gitlab.acme.com/")));
        assert!(!env_token_is_for(&site("gitlab.com"), Some("gitlab.acme.com")));
    }
}
