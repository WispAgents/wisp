//! A hub's pages everyone in the team sees (ADR-0148): the overview (four numbers, what's left to set up, the last
//! deploys), its people (roles changed in place, invite links) and its deploys.
use super::icons::{CHECK, CLOUD, SHARE};
use super::teams::{Section, TeamPage, role_select, sechead};
use super::time::{ago, until};
use super::{esc, teams_admin};

/// How many deploys the overview lists; the Deploys page lists them all (the last 20).
const RECENT: usize = 5;

/// A number on the overview: a link to its page when the reader may open it.
fn stat(p: &TeamPage, to: Section, label: &str, value: &str) -> String {
    if to.open_to(&p.role) && to != Section::Overview {
        format!(r#"<a class="h-stat" href="{}"><small>{label}</small><b>{value}</b></a>"#, to.href(&p.slug))
    } else {
        format!(r#"<div class="h-stat"><small>{label}</small><b>{value}</b></div>"#)
    }
}

fn stats(p: &TeamPage) -> String {
    let last = p.deploys.first().map_or_else(
        || "Nothing yet".to_owned(),
        |d| {
            let tone = if d.state == "done" { "h-good" } else { "h-bad" };
            format!(r#"#{} · <span class="{tone}">{}</span> · {}"#, d.n, esc(&d.state), ago(Some(d.started_at), p.now_ms))
        },
    );
    let open = p.invites.len();
    let people = if p.manages() && open > 0 {
        format!("{} · {open} invite{} open", p.members.len(), if open == 1 { "" } else { "s" })
    } else {
        p.members.len().to_string()
    };
    let mut out = stat(p, Section::Deploys, "Last deploy", &last) + &stat(p, Section::People, "People", &people);
    if p.manages() {
        let agents = if p.sealed {
            let on = p.logins.iter().filter(|(_, set)| *set).count();
            let tone = if on == p.logins.len() { "h-good" } else { "h-warn" };
            format!(r#"<span class="{tone}">{on} of {}</span> signed in"#, p.logins.len())
        } else {
            r#"<span class="h-warn">no secrets on this grid</span>"#.to_owned()
        };
        out += &stat(p, Section::Secrets, "Agents", &agents);
    } else {
        out += &stat(p, Section::Overview, "You’re", &esc(&p.role));
    }
    // a member isn't told the hub's secrets' names: the App's account, or a dash
    let gh = match (&p.github.connected, p.github.app, gh_token(p)) {
        (Some((account, ..)), ..) => format!(r#"<span class="h-good">{}</span>"#, esc(account)),
        (None, ..) if !p.manages() => "—".to_owned(),
        (None, _, true) => r#"<span class="h-good">GH_TOKEN</span>"#.to_owned(),
        (None, true, false) => r#"<span class="h-warn">not connected</span>"#.to_owned(),
        (None, false, false) => r#"<span class="h-warn">no GH_TOKEN</span>"#.to_owned(),
    };
    let to = if p.github.app { Section::Github } else { Section::Secrets };
    out += &stat(p, to, "GitHub", &gh);
    format!(r#"<div class="h-stats">{out}</div>"#)
}

fn gh_token(p: &TeamPage) -> bool {
    p.env.iter().any(|k| k == "GH_TOKEN")
}

/// What an owner or admin still has to do before the hub runs its team's work, in order; gone once all are done.
fn setup(p: &TeamPage) -> String {
    if !p.manages() {
        return String::new();
    }
    let missing: Vec<String> = p.logins.iter().filter(|(_, set)| !set).map(|(a, _)| teams_admin::agent_name(a)).collect();
    let mut steps: Vec<(bool, &str, String, Section, String)> = vec![
        (
            p.members.len() > 1 || !p.invites.is_empty(),
            "Invite your team",
            format!("{} in it", p.members.len()),
            Section::People,
            "Invite".into(),
        ),
        (
            p.github.connected.is_some() || gh_token(p),
            "Give it your repos",
            match &p.github.connected {
                Some((account, ..)) => format!("Connected to {}", esc(account)),
                None if gh_token(p) => "GH_TOKEN is set".into(),
                None if p.github.app => "Connect the grid’s GitHub App".into(),
                None => "Set a GH_TOKEN secret".into(),
            },
            if p.github.app { Section::Github } else { Section::Secrets },
            if p.github.app { "Connect GitHub".into() } else { "Set GH_TOKEN".into() },
        ),
    ];
    if p.sealed && !p.logins.is_empty() {
        let sub = if missing.is_empty() { "Every agent is signed in".to_owned() } else { format!("Not signed in: {}", missing.join(", ")) };
        let act = missing.first().map_or_else(|| "Sign in".to_owned(), |a| format!("Sign in to {a}"));
        steps.push((missing.is_empty(), "Sign the hub in to its agents", sub, Section::Secrets, act));
    }
    steps.push((
        !p.keys.is_empty(),
        "Make a deploy key for CI",
        "CI deploys the team’s folder with it".into(),
        Section::Access,
        "Make a key".into(),
    ));
    let deployed = p.deploys.iter().find(|d| d.state == "done");
    steps.push((
        deployed.is_some(),
        "Deploy the team’s folder",
        deployed.map_or_else(
            || format!("<code>wisp grid init {}</code>, then <code>wisp grid deploy</code>", esc(&p.slug)),
            |d| format!("#{} deployed {}", d.n, ago(Some(d.started_at), p.now_ms)),
        ),
        Section::Deploys,
        String::new(),
    ));
    let done = steps.iter().filter(|s| s.0).count();
    if done == steps.len() {
        return String::new();
    }
    let mut first = true;
    let rows: String = steps
        .iter()
        .map(|(ok, title, sub, to, act)| {
            let mark = if *ok { format!(r#"<span class="h-ok y">{CHECK}</span>"#) } else { r#"<span class="h-ok n"></span>"#.to_owned() };
            let go = if *ok || act.is_empty() {
                String::new()
            } else {
                let cls = if first { "primary" } else { "ghost line" };
                first = false;
                format!(r#"<a class="{cls}" href="{}">{act}</a>"#, to.href(&p.slug))
            };
            format!(r#"<div class="r"><span class="ic">{mark}</span><div class="tx"><b>{title}</b><small>{sub}</small></div>{go}</div>"#)
        })
        .collect();
    format!(r#"{}<div class="group">{rows}</div>"#, sechead("setup", &format!("Set up · {done} of {}", steps.len()), ""))
}

fn changes(c: i64, u: i64, x: i64) -> String {
    let parts: Vec<String> =
        [(c, "added"), (u, "changed"), (x, "removed")].iter().filter(|(n, _)| *n > 0).map(|(n, w)| format!("{n} {w}")).collect();
    if parts.is_empty() { "no changes".to_owned() } else { parts.join(" · ") }
}

/// The deploys as a table: number, result, what changed, where from, who, when; a failure's reason on its own line.
pub(super) fn deploy_table(p: &TeamPage, max: usize) -> String {
    if p.deploys.is_empty() {
        return format!(
            r#"<div class="group"><div class="r"><span class="ic">{CLOUD}</span><div class="tx"><b>Nothing deployed yet</b><small>In a folder: <code>wisp grid init {s}</code>, then <code>wisp grid deploy</code>. CI deploys with an access key.</small></div></div></div>"#,
            s = esc(&p.slug)
        );
    }
    let rows: String = p
        .deploys
        .iter()
        .take(max)
        .map(|d| {
            let (c, u, x) = d.counts;
            let tone = if d.state == "done" { " on" } else { " bad" };
            let err = d.error.as_deref().filter(|e| !e.is_empty());
            let has = if err.is_some() { r#" class="h-has-err""# } else { "" };
            let line = err.map_or_else(String::new, |e| format!(r#"<tr class="h-err"><td colspan="6">{}</td></tr>"#, esc(e)));
            format!(
                r#"<tr{has}><td><b>#{n}</b></td><td><span class="pill{tone}">{state}</span></td><td>{what}</td><td class="mono hide-sm" title="{src}">{src}</td><td class="hide-sm">{by}</td><td class="dim">{when}</td></tr>{line}"#,
                n = d.n,
                state = esc(&d.state),
                what = changes(c, u, x),
                src = esc(&d.source),
                by = esc(&d.by),
                when = ago(Some(d.started_at), p.now_ms),
            )
        })
        .collect();
    format!(
        r#"<div class="group"><table class="h-tbl"><thead><tr><th>#</th><th>Result</th><th>Changes</th><th class="hide-sm">From</th><th class="hide-sm">By</th><th>When</th></tr></thead><tbody>{rows}</tbody></table></div>"#
    )
}

pub(super) fn overview(p: &TeamPage) -> String {
    let all = if p.deploys.len() > RECENT {
        format!(r#"<a href="{}">All {} →</a>"#, Section::Deploys.href(&p.slug), p.deploys.len())
    } else {
        String::new()
    };
    format!(
        "{stats}{setup}{mcp}{head}{table}",
        stats = stats(p),
        setup = setup(p),
        mcp = mcp(p),
        head = sechead("deploys", "Recent deploys", &all),
        table = deploy_table(p, RECENT)
    )
}

/// The hub as a remote MCP server (ADR-0156): its address, and the one line that adds it to a harness. Each person
/// signs in with the grid in their browser the first time; what they may do there is their role's.
fn mcp(p: &TeamPage) -> String {
    let url = format!("{}{}", p.url, crate::mcp_oauth::MCP_PATH);
    let row = |what: &str, v: &str| {
        let v = esc(v);
        format!(
            r#"<div class="r"><div class="tx"><b>{what}</b><small><code>{v}</code></small></div><button class="ghost line" type="button" data-copy="{v}"><span>Copy</span></button></div>"#
        )
    };
    let slug = &p.slug;
    format!(
        r#"{head}<p class="hint">Any MCP client reaches the hub as you: it opens the grid in your browser to sign in the first time. Remove it on Account, under Signed-in devices.</p><div class="group">{a}{b}{c}</div>"#,
        head = sechead("mcp", "Use it from your harness", ""),
        a = row("MCP address", &url),
        b = row("Claude Code", &format!("claude mcp add --transport http {slug} {url}")),
        c = row("Codex", &format!("codex mcp add {slug} --url {url}")),
    )
}

pub(super) fn deploys_page(p: &TeamPage) -> String {
    format!(
        r#"<p class="hint">What was deployed to the hub, by whom and from where (<code>wisp grid deploys</code>).</p>{}"#,
        deploy_table(p, usize::MAX)
    )
}

/// The roles `p`'s reader may give: an owner any, an admin member or viewer.
fn giveable(p: &TeamPage) -> &'static [&'static str] {
    if p.role == "owner" { &["owner", "admin", "member", "viewer"] } else { &["member", "viewer"] }
}

fn members(p: &TeamPage, hidden: &str) -> String {
    let base = p.base();
    let rows: String = p
        .members
        .iter()
        .map(|m| {
            let me = m.handle == p.user.handle;
            let h = esc(&m.handle);
            let can = p.manages() && !me && giveable(p).contains(&m.role.as_str());
            let role = if can {
                let sel = role_select("role", giveable(p), &m.role).replacen("<select ", "<select data-auto ", 1);
                format!(
                    r#"<form class="inline" method="post" action="{base}/members">{hidden}<input type="hidden" name="handle" value="{h}">{sel}<noscript><button class="ghost line">Save</button></noscript></form>"#
                )
            } else {
                format!(r#"<span class="dim">{}</span>"#, esc(&m.role))
            };
            let act = if can {
                format!(
                    r#"<form class="inline" method="post" action="{base}/members/{h}/remove" data-confirm="Take {h} out of {slug}?">{hidden}<button class="ghost quiet">Remove</button></form>"#,
                    slug = esc(&p.slug)
                )
            } else if me && p.role != "owner" {
                format!(
                    r#"<form class="inline" method="post" action="{base}/members/{h}/remove" data-confirm="Leave {slug}?">{hidden}<button class="ghost quiet">Leave</button></form>"#,
                    slug = esc(&p.slug)
                )
            } else {
                String::new()
            };
            format!(
                r#"<tr><td><span class="av sm">{i}</span><b>{h}</b>{you}</td><td>{role}</td><td class="end">{act}</td></tr>"#,
                i = esc(&m.handle.chars().next().unwrap_or('?').to_uppercase().to_string()),
                you = if me { r#" <span class="dim">(you)</span>"# } else { "" },
            )
        })
        .collect();
    let add = if p.manages() {
        let roles: &[&str] = if p.role == "owner" { &["member", "viewer", "admin", "owner"] } else { &["member", "viewer"] };
        format!(
            r#"<form class="r key-f" method="post" action="{base}/members">{hidden}<input class="input" name="handle" placeholder="their handle on this grid" aria-label="Their handle" autocomplete="off" autocapitalize="none" spellcheck="false" required>{sel}<button class="ghost line">Add</button></form>"#,
            sel = role_select("role", roles, "member")
        )
    } else {
        String::new()
    };
    format!(
        r#"<div class="group"><table class="h-tbl"><thead><tr><th>Person</th><th>Role</th><th></th></tr></thead><tbody>{rows}</tbody></table>{add}</div>"#
    )
}

fn invites(p: &TeamPage, hidden: &str) -> String {
    let base = p.base();
    let fresh = match &p.fresh {
        Some((what, url)) if what == "invite" => format!(
            r#"<div class="r new-key" role="status"><span class="ic">{SHARE}</span><div class="tx"><b>Send this link: it’s shown once.</b><code class="key">{u}</code></div><button class="primary" type="button" data-copy="{u}"><span>Copy</span></button></div>"#,
            u = esc(url)
        ),
        _ => String::new(),
    };
    let rows: String = p
        .invites
        .iter()
        .map(|i| {
            format!(
                r#"<div class="r"><span class="ic">{SHARE}</span><div class="tx"><b>As {role} · {n} left</b><small>by {by} · ends {exp}</small></div><form class="inline" method="post" action="{base}/invites/{id}/revoke" data-confirm="Revoke this invite?">{hidden}<button class="ghost line">Revoke</button></form></div>"#,
                role = esc(&i.role),
                n = i.uses_left,
                by = esc(&i.created_by),
                exp = until(i.expires_at, p.now_ms),
                id = esc(&i.id),
            )
        })
        .collect();
    let roles: &[&str] = if p.role == "owner" { &["member", "viewer", "admin"] } else { &["member", "viewer"] };
    format!(
        r#"{fresh}{rows}<form class="r key-f" method="post" action="{base}/invites">{hidden}{sel}<input class="input num" name="uses" type="number" min="1" max="100" value="1" aria-label="How many people it adds"><select class="input sel" name="days" aria-label="How long it lasts"><option value="1">a day</option><option value="7" selected>a week</option><option value="30">30 days</option></select><button class="ghost line">Make a link</button></form>"#,
        sel = role_select("role", roles, "member")
    )
}

pub(super) fn people(p: &TeamPage, hidden: &str) -> String {
    let mut out = format!(
        r#"<p class="hint">Owners and admins run the hub; members start tasks and triggers on it; viewers read.</p>{}"#,
        members(p, hidden)
    );
    if p.manages() {
        out += &sechead("invites", "Invite links", "");
        out += r#"<p class="hint">A link adds whoever opens it, signed in to this grid, with its role. It’s shown once.</p>"#;
        out += &format!(r#"<div class="group">{}</div>"#, invites(p, hidden));
    }
    out
}
