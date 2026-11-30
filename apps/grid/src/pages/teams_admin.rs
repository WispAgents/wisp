//! A hub's pages only an owner or admin opens (ADR-0148): access keys and trigger URLs, secrets (the agents' sign-ins
//! and the environment), GitHub, its own sign-in, and (an owner's) deleting it.
use super::esc;
use super::icons::{BOLT, CODE, GITHUB, KEY, SHIELD, TRASH};
use super::teams::{TeamPage, sechead};
use super::time::ago;

/// An agent's name as people say it: the grid's sign-in table's, else the id with a capital.
pub(super) fn agent_name(agent: &str) -> String {
    if let Some((.., name)) = crate::sandboxes::LOGINS.iter().find(|(a, ..)| *a == agent) {
        return (*name).to_owned();
    }
    let mut c = agent.chars();
    c.next().map_or_else(String::new, |f| esc(&(f.to_uppercase().collect::<String>() + c.as_str())))
}

/// Where an agent's long-lived token comes from, for the field's placeholder.
fn token_from(agent: &str) -> String {
    match agent {
        "claude" => "its token, from claude setup-token".to_owned(),
        a => format!("its {} token", agent_name(a)),
    }
}

fn keys(p: &TeamPage, hidden: &str) -> String {
    let base = p.base();
    let fresh = match &p.fresh {
        Some((what, key)) if what != "invite" && what != "url" => format!(
            r#"<div class="r new-key" role="status"><span class="ic">{KEY}</span><div class="tx"><b>{name} is made. Copy it now: it won’t be shown again.</b><code class="key">{k}</code><small>In GitHub: <code>gh secret set WISP_HUB_KEY</code>, then the workflow <code>wisp grid init</code> wrote deploys on every merge.</small></div><button class="primary" type="button" data-copy="{k}"><span>Copy</span></button></div>"#,
            name = esc(what),
            k = esc(key)
        ),
        _ => String::new(),
    };
    let rows: String = p
        .keys
        .iter()
        .map(|k| {
            let by = if k.created_by.is_empty() { String::new() } else { format!(" · by {}", esc(&k.created_by)) };
            let used = k.last_used_at.map_or_else(|| "never used".to_owned(), |_| format!("used {}", ago(k.last_used_at, p.now_ms)));
            format!(
                r#"<div class="r"><span class="ic">{KEY}</span><div class="tx"><b>{name} <span class="pill">{rights}</span></b><small>…{hint}{by} · {used}</small></div><form class="inline" method="post" action="{base}/keys/{id}/revoke" data-confirm="Revoke it? CI using it stops deploying.">{hidden}<button class="ghost line">Revoke</button></form></div>"#,
                name = esc(&k.name),
                rights = esc(&k.rights),
                hint = esc(&k.hint),
                id = esc(&k.id),
            )
        })
        .collect();
    format!(
        r#"{fresh}{rows}<form class="r key-f" method="post" action="{base}/keys">{hidden}<input class="input" name="name" placeholder="A name, like ci-main" aria-label="The new key’s name" maxlength="60" autocomplete="off" required><select class="input sel" name="rights" aria-label="What it may do"><option value="deploy">plan and deploy</option><option value="plan">plan only</option></select><button class="ghost line">Make a key</button></form>"#
    )
}

fn hooks(p: &TeamPage, hidden: &str) -> String {
    let base = p.base();
    let fresh = match &p.fresh {
        Some((what, url)) if what == "url" => format!(
            r#"<div class="r new-key" role="status"><span class="ic">{BOLT}</span><div class="tx"><b>Copy it now: it won’t be shown again.</b><code class="key">{u}</code><small>In GitHub: the repo’s Settings → Webhooks → this URL, <code>application/json</code>, and the trigger’s secret. The hub wakes for each call.</small></div><button class="primary" type="button" data-copy="{u}"><span>Copy</span></button></div>"#,
            u = esc(url)
        ),
        _ => String::new(),
    };
    let rows: String = p
        .hooks
        .iter()
        .map(|h| {
            let used = h.last_used_at.map_or_else(|| "never called".to_owned(), |_| format!("called {}", ago(h.last_used_at, p.now_ms)));
            format!(
                r#"<div class="r"><span class="ic">{BOLT}</span><div class="tx"><b>{trigger}</b><small>…{hint} · {used}</small></div><form class="inline" method="post" action="{base}/hooks/{id}/revoke" data-confirm="Revoke it? Its sender's calls stop starting {trigger}.">{hidden}<button class="ghost line">Revoke</button></form></div>"#,
                trigger = esc(&h.trigger),
                hint = esc(&h.hint),
                id = esc(&h.id),
            )
        })
        .collect();
    format!(
        r#"{fresh}{rows}<form class="r key-f" method="post" action="{base}/hooks">{hidden}<input class="input" name="trigger" placeholder="a webhook trigger's name, like deploy" aria-label="The trigger's name" maxlength="128" autocomplete="off" autocapitalize="none" spellcheck="false" required><button class="ghost line">Make a URL</button></form>"#
    )
}

pub(super) fn access(p: &TeamPage, hidden: &str) -> String {
    format!(
        r#"{kh}<p class="hint">For CI: a key plans or deploys this team’s folder to the hub (<code>WISP_HUB_KEY</code>), and opens nothing else.</p><div class="group">{keys}</div>
      {hh}<p class="hint">A URL starts one of the hub’s webhook triggers from the internet: GitHub, Sentry, Linear. It’s shown once, and the trigger still checks its own secret.</p><div class="group">{hooks}</div>"#,
        kh = sechead("keys", "Deploy keys", ""),
        keys = keys(p, hidden),
        hh = sechead("hooks", "Trigger URLs", ""),
        hooks = hooks(p, hidden),
    )
}

fn logins(p: &TeamPage, hidden: &str) -> String {
    let base = p.base();
    p.logins
        .iter()
        .map(|(agent, set)| {
            let a = esc(agent);
            let name = agent_name(agent);
            if *set {
                format!(
                    r#"<div class="r"><span class="ic">{BOLT}</span><div class="tx"><b>{name}</b><small>Signed in: the hub and its sandboxes run it</small></div><form class="inline" method="post" action="{base}/secrets/logins/{a}/remove" data-confirm="Sign the hub out of {name}?">{hidden}<button class="ghost line">Sign out</button></form></div>"#
                )
            } else {
                format!(
                    r#"<form class="r key-f h-login" method="post" action="{base}/secrets/logins/{a}" autocomplete="off">{hidden}<span class="ic">{BOLT}</span><div class="tx"><b>{name}</b><small class="h-warn">Not signed in: its {name} agents can’t run</small></div><input class="input" name="token" type="password" placeholder="{ph}" aria-label="{name}’s token" autocomplete="off" required><button class="primary">Sign in</button></form>"#,
                    ph = esc(&token_from(agent)),
                )
            }
        })
        .collect()
}

pub(super) fn secrets(p: &TeamPage, hidden: &str) -> String {
    if !p.sealed {
        return format!(
            r#"<div class="group"><div class="r"><span class="ic">{SHIELD}</span><div class="tx"><b>This grid keeps no secrets</b><small>It has no master key. Its admin sets one (GRID_MASTER_KEY, or secrets/master.json in its data folder).</small></div></div></div>"#
        );
    }
    let base = p.base();
    let env: String = p
        .env
        .iter()
        .map(|k| {
            format!(
                r#"<div class="r"><span class="ic">{CODE}</span><div class="tx"><b><code>{k}</code></b><small>set · its value is never shown</small></div><form class="inline" method="post" action="{base}/secrets/{k}/remove" data-confirm="Take {k} out?">{hidden}<button class="ghost line">Remove</button></form></div>"#,
                k = esc(k)
            )
        })
        .collect();
    let agents = if p.logins.is_empty() {
        String::new()
    } else {
        format!(r#"{}<div class="group">{}</div>"#, sechead("agents", "Agent sign-ins", ""), logins(p, hidden))
    };
    format!(
        r#"<p class="hint">The hub and its sandboxes start with these. A formula names them; it never holds them, and their values are never shown again.</p>{agents}{eh}<div class="group">{env}<form class="r key-f" method="post" action="{base}/secrets" autocomplete="off">{hidden}<input class="input" name="key" placeholder="NAME, like GH_TOKEN" aria-label="The variable's name" pattern="[A-Za-z_][A-Za-z0-9_]{{0,63}}" autocapitalize="characters" spellcheck="false" required><input class="input" name="value" type="password" placeholder="its value" aria-label="Its value" required><button class="ghost line">Set</button></form></div>"#,
        eh = sechead("env", "Environment", ""),
    )
}

pub(super) fn github(p: &TeamPage, hidden: &str) -> String {
    let base = p.base();
    let g = &p.github;
    let row = if g.app {
        match &g.connected {
            Some((account, by, at)) => format!(
                r#"<div class="r"><span class="ic">{GITHUB}</span><div class="tx"><b>Connected to {account}</b><small>by {by}, {when} · the hub's gh and git use the App's tokens for the repos you gave it; their pull requests and issues reach its triggers at once</small></div><form class="inline" method="post" action="{base}/github/disconnect" data-confirm="Disconnect GitHub? The hub's agents lose the App's access; a GH_TOKEN secret is used again.">{hidden}<button class="ghost line">Disconnect</button></form></div>"#,
                account = esc(account),
                by = esc(by),
                when = ago(Some(*at), p.now_ms),
            ),
            None => format!(
                r#"<form class="r" method="post" action="{base}/github/connect"><span class="ic">{GITHUB}</span><div class="tx"><b>Connect GitHub</b><small>Install the grid's GitHub App on your org and pick the repos: the hub gets a fresh token for them each hour, and their pull requests and issues reach its triggers at once.</small></div>{hidden}<button class="primary">Connect GitHub</button></form>"#
            ),
        }
    } else {
        format!(
            r#"<div class="r"><span class="ic">{GITHUB}</span><div class="tx"><b>No GitHub App on this grid</b><small>Give the hub a <code>GH_TOKEN</code> secret: its gh and git use that.</small></div><a class="ghost line" href="{base}/secrets">Secrets</a></div>"#
        )
    };
    format!(
        r#"<p class="hint">The hub reaches its repos with the grid's GitHub App, or a <code>GH_TOKEN</code> secret where there's none.</p><div class="group">{row}</div>"#
    )
}

pub(super) fn sso(p: &TeamPage) -> String {
    let rows = super::teams_sso::sso_rows(&p.slug, &p.sso);
    let intro = r#"<p class="hint">Your team’s own SSO: who it lets in, as what role by group, and SCIM to add and remove people from your identity provider (<code>wisp team sso</code>, <code>wisp team scim</code>).</p>"#;
    // the grid hasn't teams' own sign-in on, or an admin (only owners set it up): what there is
    if !p.sso.on || p.role != "owner" {
        return format!(r#"{intro}<div class="group">{rows}</div>"#);
    }
    match &p.sso_setup {
        Some(s) => super::teams_sso_setup::setup(&p.base(), s, &p.csrf),
        None => format!("{intro}{}", super::teams_sso_setup::status(&p.base(), &rows, p.sso.issuer.is_some(), p.sso_draft, &p.csrf)),
    }
}

pub(super) fn settings(p: &TeamPage, hidden: &str) -> String {
    format!(
        r#"{head}<div class="group danger-box"><form class="r del" method="post" action="{base}/delete"><span class="ic">{TRASH}</span><div class="tx"><b>Delete {slug} and its hub</b><small>The hub, its files, tasks, secrets, keys and invite links are deleted for good.</small></div>
        {hidden}<input class="input" name="confirm" placeholder="Type {slug}" aria-label="Type {slug} to confirm" autocomplete="off" autocapitalize="none" spellcheck="false" required pattern="{slug}"><button class="ghost line danger">Delete</button></form></div>"#,
        head = sechead("delete", "Danger zone", ""),
        base = p.base(),
        slug = esc(&p.slug)
    )
}
