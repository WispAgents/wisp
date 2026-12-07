//! wisp.browser's pure rules (ADR-0189): who may ask to pair, the words a pick becomes in the prompt, and which
//! project a page belongs to. No IO: the host reads the projects, remotes and clock and hands them in.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use wisp_browser_api::{MatchWhy, Matched, PairRow, PairState, Pick, StartArgs};

/// At most this many browsers wait for Allow at once (a fourth is refused).
pub const MAX_PENDING: usize = 3;
/// A request waits this long for Allow, then goes.
pub const PENDING_MS: i64 = 10 * 60 * 1000;
/// Picks one task carries; more are dropped (the page can send anything).
pub const MAX_PICKS: usize = 12;
/// The prompt the user typed, cut here.
pub const MAX_PROMPT: usize = 20_000;

/// An extension's own origin (`chrome-extension://<id>`, `moz-extension://<uuid>`): what a web page can never send.
pub fn extension_origin(origin: &str) -> bool {
    ["chrome-extension://", "moz-extension://"].iter().any(|s| {
        origin
            .strip_prefix(s)
            .is_some_and(|id| !id.is_empty() && id.len() <= 64 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'))
    })
}

/// The four digits both sides show while a browser asks.
pub fn code_of(n: u32) -> String {
    format!("{:04}", n % 10_000)
}

/// A request still waiting for Allow at `now`.
pub fn waiting(p: &PairRow, now: i64) -> bool {
    p.state == PairState::Pending && now - p.created_at < PENDING_MS
}

/// A request that's gone: denied, or never answered in time (allowed and paired ones stay).
pub fn stale(p: &PairRow, now: i64) -> bool {
    p.state == PairState::Denied || (p.state == PairState::Pending && now - p.created_at >= PENDING_MS)
}

/// Whether one more browser may ask now: the switch on and fewer than [`MAX_PENDING`] waiting.
pub fn may_ask(on: bool, rows: &[PairRow], now: i64) -> Result<(), &'static str> {
    if !on {
        return Err("wisp for Chrome is off: turn it on in wisp, Settings → Chrome.");
    }
    if rows.iter().filter(|p| waiting(p, now)).count() >= MAX_PENDING {
        return Err("Too many browsers are waiting for an answer in wisp: answer them first.");
    }
    Ok(())
}

/// `v` on one line, at most `n` characters, ending in … when cut (Design mode's `pick.ts` `part`).
pub fn part(v: &str, n: usize) -> String {
    let s = v.split_whitespace().collect::<Vec<_>>().join(" ");
    if s.chars().count() > n {
        let mut out: String = s.chars().take(n.saturating_sub(1)).collect();
        out.push('…');
        out
    } else {
        s
    }
}

/// The page's address without its query or fragment (they often carry tokens), cut to 300 characters.
pub fn clean_url(url: &str) -> String {
    let base = url.split(['?', '#']).next().unwrap_or_default();
    part(base, 300)
}

/// One pick as the agent reads it: what and where, then its HTML, styles and screenshot, each on its own line.
pub fn pick_lines(p: &Pick) -> String {
    let kind = match p.kind.as_str() {
        "area" => "An area",
        "page" => "The whole page",
        "text" => "The text",
        _ => "The element",
    };
    let tag = part(&p.tag, 200);
    let said = part(&p.text, 80);
    let sel = part(&p.selector, 300);
    let mut head = format!("- {kind}");
    if !tag.is_empty() {
        let _ = write!(head, " {tag}");
    }
    if !said.is_empty() {
        let _ = write!(head, " \"{said}\"");
    }
    if !sel.is_empty() {
        let _ = write!(head, " (selector: {sel})");
    }
    if let Some([x, y, w, h]) = p.rect {
        let _ = write!(head, " at {}×{} from ({}, {})", w.round(), h.round(), x.round(), y.round());
    }
    let mut lines = vec![head];
    let html = part(&p.html, 800);
    if !html.is_empty() {
        lines.push(format!("  HTML: {html}"));
    }
    let styles = part(&p.styles, 400);
    if !styles.is_empty() {
        lines.push(format!("  Styles: {styles}"));
    }
    let shot = part(&p.shot, 120);
    if !shot.is_empty() {
        lines.push(format!("  Screenshot: {shot} (attached)"));
    }
    lines.join("\n")
}

/// The task's prompt: what the user wrote, then the page and each pick. With no words, the picks say what.
pub fn prompt(a: &StartArgs) -> String {
    let said: String = a.prompt.trim().chars().take(MAX_PROMPT).collect();
    let url = clean_url(&a.url);
    let title = part(&a.title, 120);
    let page = if title.is_empty() { url.clone() } else { format!("{title} ({url})") };
    let picks: Vec<String> = a.picks.iter().take(MAX_PICKS).map(pick_lines).collect();
    let mut out = if said.is_empty() { format!("Look at what I picked on {page} and fix what's wrong with it.") } else { said };
    if picks.is_empty() {
        let _ = write!(out, "\n\nFrom the page {page}.");
    } else {
        let _ = write!(out, "\n\nPicked in Chrome on {page}:\n{}", picks.join("\n"));
    }
    out
}

/// Start is offered: there are words or something picked.
pub fn can_start(a: &StartArgs) -> bool {
    !a.prompt.trim().is_empty() || !a.picks.is_empty()
}

/// A task's title from its prompt: the first line of what was written, else the first pick.
pub fn title(a: &StartArgs) -> String {
    let first = a.prompt.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or_default();
    if !first.is_empty() {
        return part(first, 80);
    }
    let what = a.picks.first().map(|p| part(&p.tag, 40)).unwrap_or_default();
    let host = site_of(&a.url).map(|s| s.split("://").nth(1).unwrap_or_default().to_owned()).unwrap_or_default();
    part(&format!("Fix {} on {host}", if what.is_empty() { "this" } else { &what }), 80)
}

/// `scheme://host[:port]`, lowercase: the site a page is on. None for anything not http(s).
pub fn site_of(url: &str) -> Option<String> {
    let (scheme, rest) = url.split_once("://")?;
    let scheme = scheme.to_ascii_lowercase();
    if scheme != "http" && scheme != "https" {
        return None;
    }
    let host = rest.split(['/', '?', '#']).next()?.rsplit('@').next()?.to_ascii_lowercase();
    (!host.is_empty()).then(|| format!("{scheme}://{host}"))
}

/// `owner/repo` (lowercase) of a GitHub page.
pub fn github_repo(url: &str) -> Option<String> {
    let site = site_of(url)?;
    if site != "https://github.com" && site != "https://www.github.com" {
        return None;
    }
    let path = url.split_once("://")?.1.split_once('/')?.1;
    let mut seg = path.split(['/', '?', '#']).filter(|s| !s.is_empty());
    let (owner, repo) = (seg.next()?, seg.next()?);
    // github.com's own pages, not a repo's
    if ["settings", "orgs", "notifications", "pulls", "issues", "marketplace", "explore", "topics", "search", "login"].contains(&owner) {
        return None;
    }
    Some(format!("{}/{}", owner.to_ascii_lowercase(), repo.trim_end_matches(".git").to_ascii_lowercase()))
}

/// The GitHub repos a `.git/config` names as remotes (`owner/repo`, lowercase): ssh, https and ssh:// forms.
pub fn remote_repos(git_config: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in git_config.lines() {
        let Some(v) = line.trim().strip_prefix("url").map(str::trim_start).and_then(|r| r.strip_prefix('=')) else {
            continue;
        };
        let v = v.trim();
        let path = v
            .strip_prefix("git@github.com:")
            .or_else(|| v.strip_prefix("https://github.com/"))
            .or_else(|| v.strip_prefix("ssh://git@github.com/"))
            .or_else(|| v.strip_prefix("http://github.com/"));
        let Some(path) = path else { continue };
        let mut seg = path.split('/').filter(|s| !s.is_empty());
        if let (Some(o), Some(r)) = (seg.next(), seg.next()) {
            let r = r.trim_end_matches(".git");
            let repo = format!("{}/{}", o.to_ascii_lowercase(), r.to_ascii_lowercase());
            if !r.is_empty() && !out.contains(&repo) {
                out.push(repo);
            }
        }
    }
    out
}

/// A project as the match reads it: its folder and the GitHub repos its remotes name.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProjectRepos {
    pub path: String,
    pub repos: Vec<String>,
}

/// The project a page belongs to (ADR-0189 §4): its GitHub repo's project, else the one you used on this site last,
/// else the only project. `sites`: site → folder, from earlier starts.
pub fn match_project(url: &str, projects: &[ProjectRepos], sites: &BTreeMap<String, String>) -> Option<Matched> {
    if let Some(repo) = github_repo(url)
        && let Some(p) = projects.iter().find(|p| p.repos.contains(&repo))
    {
        return Some(Matched { path: p.path.clone(), why: MatchWhy::Repo });
    }
    if let Some(site) = site_of(url)
        && let Some(path) = sites.get(&site)
        && projects.iter().any(|p| &p.path == path)
    {
        return Some(Matched { path: path.clone(), why: MatchWhy::Site });
    }
    match projects {
        [only] => Some(Matched { path: only.path.clone(), why: MatchWhy::Only }),
        _ => None,
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;
