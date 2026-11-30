//! The guided setup of a team's own sign-in, on its Sign-in page (`/teams/<t>/sso?step=1…4`, `team_sso_draft.rs`):
//! provider (a tile each); connect (where to click there, what to paste, the connection) and test sign-in; who gets
//! in, as what; turn on. Each step's form saves the draft and goes to the next; nothing is live until
//! Turn on, which needs a test that came back since the connection last changed.
use super::esc;
use super::home::hidden;
use super::icons::SHIELD;
use crate::team_sso::{PRESETS, Tested, preset};

/// What the setup shows (never the secret: only whether there is one).
#[derive(Debug, Clone, Default)]
#[allow(clippy::struct_excessive_bools)] // what each step shows, each on its own
pub struct Setup {
    pub step: u8,
    pub provider: String,
    pub saml: bool,
    pub connected: bool,
    pub tested: bool,
    pub tested_as: Option<Tested>,
    /// what the tested person would come in as, with these settings
    pub preview: Option<String>,
    pub issuer: String,
    pub client_id: String,
    pub has_secret: bool,
    pub metadata_url: String,
    pub has_metadata: bool,
    pub domains: String,
    pub group_roles: String,
    pub default_role: String,
    pub groups_claim: String,
    pub email_attribute: String,
    pub required: bool,
    pub session_hours: i64,
    pub scim: bool,
    /// a sign-in is live already (this edits it)
    pub live: bool,
    pub redirect_uri: String,
    pub acs: String,
    pub entity_id: String,
    pub sign_in: String,
}

/// `**b**` and `` `code` `` in a preset's words, escaped.
fn md(s: &str) -> String {
    let mut out = String::new();
    for (i, part) in esc(s).split("**").enumerate() {
        let part: String =
            part.split('`').enumerate().map(|(j, p)| if j % 2 == 1 { format!("<code>{p}</code>") } else { p.to_owned() }).collect();
        if i % 2 == 1 {
            out += &format!("<b>{part}</b>");
        } else {
            out += &part;
        }
    }
    out
}

fn copy(label: &str, value: &str) -> String {
    format!(
        r#"<div class="cp-l"><small>{}</small><div class="cp"><code>{v}</code><button class="ghost line" type="button" data-copy="{v}"><span>Copy</span></button></div></div>"#,
        esc(label),
        v = esc(value)
    )
}

fn stepper(base: &str, s: &Setup) -> String {
    let names = ["Provider", "Connect", "Who gets in", "Turn on"];
    let reach = |n: u8| n == 1 || (n == 2 && !s.provider.is_empty()) || (n >= 3 && s.tested);
    let items: Vec<String> = names
        .iter()
        .zip(1u8..)
        .map(|(name, n)| {
            let done = n < s.step && reach(n);
            let cls = if n == s.step {
                "now"
            } else if done {
                "done"
            } else {
                ""
            };
            let mark = if done { "✓".to_owned() } else { n.to_string() };
            let inner = format!("<b>{mark}</b>{name}");
            if reach(n) && n != s.step {
                format!(r#"<a class="{cls}" href="{base}/sso?step={n}">{inner}</a>"#)
            } else {
                format!(r#"<span class="{cls}">{inner}</span>"#)
            }
        })
        .collect();
    format!(r#"<nav class="stp" aria-label="Steps">{}</nav>"#, items.join("<i></i>"))
}

fn step1(base: &str, s: &Setup, hidden: &str) -> String {
    let tiles: String = PRESETS
        .iter()
        .map(|p| {
            let on = if p.key == s.provider { " on" } else { "" };
            let what = if p.saml { "ADFS, PingFederate, Shibboleth, or an app set up as SAML" } else if p.key == "oidc" { "Any issuer that speaks OpenID Connect" } else { "Steps for it, and what to paste" };
            format!(
                r#"<button class="tile{on}" name="provider" value="{}"><b>{}</b><small>{what}</small><span class="pill">{}</span></button>"#,
                p.key,
                esc(p.name),
                if p.saml { "SAML" } else { "OIDC" }
            )
        })
        .collect();
    format!(
        r#"<p class="hint">Which identity provider do your people sign in with?</p><form method="post" action="{base}/sso/provider">{hidden}<div class="tiles">{tiles}</div></form>"#
    )
}

fn step2(base: &str, s: &Setup, hidden: &str) -> String {
    let Some(p) = preset(&s.provider) else { return step1(base, s, hidden) };
    let steps: String = p.steps.iter().map(|l| format!("<li>{}</li>", md(l))).collect();
    let paste = if s.saml {
        copy("Single sign-on URL (ACS)", &s.acs)
            + &copy("Audience (entity ID)", &s.entity_id)
            + &copy("Or give it our metadata", &s.entity_id)
    } else {
        copy("Redirect URI", &s.redirect_uri) + &copy("Sign-in link (optional, for its app dashboard)", &s.sign_in)
    };
    let fields = if s.saml {
        let kept = if s.has_metadata { "<small class=\"kept\">Its metadata is kept: leave both empty to keep it.</small>" } else { "" };
        format!(
            r#"<label class="f">Its metadata URL<input class="input" name="metadataUrl" value="{}" placeholder="https://…/metadata" autocomplete="off"></label>
      <label class="f">or its metadata XML<textarea class="input" name="metadata" rows="3" placeholder="&lt;EntityDescriptor …"></textarea></label>{kept}"#,
            esc(&s.metadata_url)
        )
    } else {
        let issuer = match p.fixed_issuer {
            Some(i) => format!(r#"<input type="hidden" name="issuer" value="{}">"#, esc(i)),
            None => format!(
                r#"<label class="f">Issuer<input class="input" name="issuer" value="{}" placeholder="{}" required autocomplete="off"></label>"#,
                esc(&s.issuer),
                esc(p.issuer_hint)
            ),
        };
        let secret_hint = if s.has_secret { "kept: leave empty to keep it" } else { "from its app; sealed here, never shown again" };
        format!(
            r#"{issuer}<label class="f">Client ID<input class="input" name="clientId" value="{}" required autocomplete="off"></label>
      <label class="f">Client secret<input class="input" name="clientSecret" type="password" placeholder="{secret_hint}" autocomplete="new-password"{}></label>"#,
            esc(&s.client_id),
            if s.has_secret { "" } else { " required" }
        )
    };
    let result = match (&s.tested_as, s.tested) {
        (Some(t), true) => format!(
            r#"<div class="okline"><b>✓</b><div>Signed in as <b>{}</b>{}{}</div></div>"#,
            esc(&t.email),
            if t.email_verified { "" } else { " (address not verified)" },
            if t.groups.is_empty() {
                " · no groups came back".to_owned()
            } else {
                format!(" · groups {}", t.groups.iter().map(|g| format!("<code>{}</code>", esc(g))).collect::<Vec<_>>().join(", "))
            }
        ),
        (None, true) => {
            r#"<p class="hint">The live connection, tested when it was turned on. Change it and you test it again.</p>"#.to_owned()
        }
        _ if s.connected => {
            r#"<p class="hint">Saved. Test it: you sign in at your provider and come back here; nobody's way in changes.</p>"#.to_owned()
        }
        _ => String::new(),
    };
    let next = if s.tested {
        format!(r#"<a class="primary" href="{base}/sso?step=3">Next: who gets in</a>"#)
    } else {
        r#"<span class="hint" style="margin:0">Next after a test sign-in</span>"#.to_owned()
    };
    format!(
        r#"<div class="two">
    <div class="card"><h3>1 · In {name}</h3><ol class="howto">{steps}</ol>{paste}<p class="hint howto-g">Roles by group: {groups}</p></div>
    <form class="card" method="post" action="{base}/sso/connect">{hidden}<h3>2 · Back here</h3>{fields}
      <div class="foot"><button class="ghost line" name="then" value="stay">Save</button><button class="primary" name="then" value="test">Save and test sign-in</button></div>{result}</form>
  </div>
  <div class="foot wiz"><a class="ghost" href="{base}/sso?step=1">Back</a>{next}</div>"#,
        name = esc(p.name),
        groups = md(p.groups),
    )
}

fn step3(base: &str, s: &Setup, hidden: &str) -> String {
    let sel =
        |v: &str, cur: &str, label: &str| format!(r#"<option value="{v}"{}>{label}</option>"#, if v == cur { " selected" } else { "" });
    let roles: String = [("member", "member"), ("viewer", "viewer"), ("admin", "admin"), ("none", "isn't let in")]
        .iter()
        .map(|(v, l)| sel(v, &s.default_role, l))
        .collect();
    let hours: String = [8, 12, 24, 72, 168, 720].iter().map(|h| sel(&h.to_string(), &s.session_hours.to_string(), &hours(*h))).collect();
    let preview = match (&s.tested_as, &s.preview) {
        (Some(t), Some(p)) => format!(
            r#"<div class="okline"><b>→</b><div>With these, <b>{}</b> (your test) comes in as <b>{}</b>.</div></div>"#,
            esc(&t.email),
            esc(p)
        ),
        _ => String::new(),
    };
    let email_attr = if s.saml {
        format!(
            r#"<label class="f">Address attribute <small>(empty: email, mail, or the name ID)</small><input class="input" name="emailAttribute" value="{}"></label>"#,
            esc(&s.email_attribute)
        )
    } else {
        String::new()
    };
    format!(
        r#"<form method="post" action="{base}/sso/who" class="group sso-f">{hidden}
  <div class="r"><div class="lab"><b>Who gets in</b><small>Verified addresses at these domains; empty: anyone it signs in</small></div><div class="fld"><input class="input" name="domains" value="{domains}" placeholder="acme.com, acme.io"></div></div>
  <div class="r"><div class="lab"><b>Roles by group</b><small>One a line, <code>group = role</code>; the highest wins; owners never change</small></div><div class="fld"><textarea class="input" name="groupRoles" rows="3" placeholder="wisp-admins = admin&#10;engineering = member">{gr}</textarea>
    <label class="f row">Everyone else <select class="input" name="defaultRole">{roles}</select></label>
    <label class="f row">Groups claim <input class="input" name="groupsClaim" value="{gc}" placeholder="groups"></label>{email_attr}</div></div>
  <div class="r"><div class="lab"><b>Required</b><small>Owners can always get in</small></div><div class="fld"><label class="chk"><input type="checkbox" name="required" value="1"{req}> Members open the hub only after signing in with SSO</label>
    <label class="f row">Sign in again every <select class="input" name="sessionHours">{hours}</select></label></div></div>
  <div class="r"><div class="lab"><b>SCIM</b><small>Your provider adds and removes people</small></div><div class="fld"><label class="chk"><input type="checkbox" name="scim" value="1"{scim}> Only people your provider pushed get in; taking them out there takes them out here</label></div></div>
  <div class="r"><div class="fld">{preview}<div class="foot"><a class="ghost" href="{base}/sso?step=2">Back</a><button class="primary">Next: turn on</button></div></div></div>
</form>"#,
        domains = esc(&s.domains),
        gr = esc(&s.group_roles),
        gc = esc(&s.groups_claim),
        req = if s.required { " checked" } else { "" },
        scim = if s.scim { " checked" } else { "" },
    )
}

/// `12 hours`, `7 days`.
fn hours(h: i64) -> String {
    match h {
        24 => "day".into(),
        h if h % 24 == 0 => format!("{} days", h / 24),
        1 => "hour".into(),
        h => format!("{h} hours"),
    }
}

fn step4(base: &str, s: &Setup, hidden: &str) -> String {
    let name = preset(&s.provider).map_or("your provider", |p| p.name);
    let row = |k: &str, v: &str| format!(r#"<div class="r"><div class="lab"><b>{}</b></div><div class="fld">{v}</div></div>"#, esc(k));
    let gr = if s.group_roles.trim().is_empty() { "none".to_owned() } else { esc(&s.group_roles).replace('\n', "<br>") };
    let summary = row("Provider", &format!("{} · {}", esc(name), esc(&s.issuer)))
        + &row("Tested as", &s.tested_as.as_ref().map_or_else(String::new, |t| esc(&t.email)))
        + &row("Who gets in", &esc(if s.domains.is_empty() { "anyone it signs in" } else { &s.domains }))
        + &row("Roles by group", &gr)
        + &row("Everyone else", &esc(if s.default_role == "none" { "isn't let in" } else { &s.default_role }))
        + &row("Required", &if s.required { format!("yes, signing in again every {}", hours(s.session_hours)) } else { "no".into() })
        + &row("SCIM", if s.scim { "on: only people your provider pushed get in" } else { "off" });
    let warn = if s.required {
        r#"<p class="hint">Once on, members and admins who haven't signed in with it can't open the hub until they do (owners always can). Send them the sign-in link.</p>"#
    } else {
        ""
    };
    let what = if s.live { "Save the changes" } else { "Turn on" };
    format!(
        r#"<div class="group sso-f">{summary}</div>{warn}
  <div class="foot wiz"><form method="post" action="{base}/sso/discard" data-confirm="Drop this setup? {keep}">{hidden}<button class="ghost quiet">Discard</button></form><a class="ghost" href="{base}/sso?step=3">Back</a>
  <form method="post" action="{base}/sso/on">{hidden}<button class="primary">{what}</button></form></div>
  {link}"#,
        keep = if s.live { "The live sign-in stays as it is." } else { "Nothing was turned on." },
        link = copy("The sign-in link to send your people", &s.sign_in),
    )
}

/// The setup's step `s.step`.
pub fn setup(base: &str, s: &Setup, csrf: &str) -> String {
    let hidden = hidden(csrf);
    // steps 3 and 4 need a test: before one, step 2
    let body = match s.step {
        3 if s.tested => step3(base, s, &hidden),
        4 if s.tested => step4(base, s, &hidden),
        2..=4 => step2(base, s, &hidden),
        _ => step1(base, s, &hidden),
    };
    let head = if s.live { "Edit the sign-in" } else { "Set up the team's sign-in" };
    format!(r#"<p class="hint"><b>{head}.</b> Nothing changes for anyone until you turn it on.</p>{}{body}"#, stepper(base, s))
}

/// The status, with the way into the setup (and, live, the way out).
pub fn status(base: &str, rows: &str, live: bool, draft: bool, csrf: &str) -> String {
    let hidden = hidden(csrf);
    let go = if live {
        format!(
            r#"<div class="foot wiz"><form method="post" action="{base}/sso/off" data-confirm="Turn the team's sign-in off? People sign in the grid's ways again; SCIM stops.">{hidden}<button class="ghost line danger">Turn off</button></form><a class="primary" href="{base}/sso?step=2">{}</a></div>"#,
            if draft { "Continue editing" } else { "Edit" }
        )
    } else if draft {
        format!(r#"<div class="foot wiz"><a class="primary" href="{base}/sso?step=2">Continue the setup</a></div>"#)
    } else {
        format!(
            r#"<div class="group"><div class="r"><span class="ic">{SHIELD}</span><div class="tx"><b>The grid’s ways for now</b><small>Set up Okta, Microsoft Entra, Google Workspace, or any OIDC or SAML provider in a few minutes; you test it before anyone depends on it.</small></div><a class="primary" href="{base}/sso?step=1">Set up SSO</a></div></div>"#
        )
    };
    if live { format!(r#"<div class="group">{rows}</div>{go}"#) } else { go }
}

#[cfg(test)]
#[path = "teams_sso_setup_tests.rs"]
mod tests;
