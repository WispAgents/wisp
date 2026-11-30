//! Teams (`/teams`) and a team's hub (`/teams/<team>[/<section>]`), signed in (ADR-0148): the hubs you're in and a new
//! team; then one hub, as an overview (its state, last deploy, people, sign-ins, GitHub, and what's left to set up) and
//! a page for each concern (people, deploys, access, secrets, GitHub, sign-in, settings). Members see the overview,
//! people and deploys; the rest is an owner's or admin's. The sections' rows are in `teams_hub` and `teams_admin`.
use super::home::{flash, hidden};
use super::icons::{ARROW, PLUS, STACK};
use super::layout::{AppPage, Tab, app_page, state_label};
use super::scripts::{COPY_JS, LIVE};
use super::{PageCfg, PageUser, Tone, esc};
use super::{teams_admin, teams_hub};

/// One of a hub's pages: `/teams/<team>` is the overview, the rest are `/teams/<team>/<path>`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Section {
    #[default]
    Overview,
    People,
    Deploys,
    Access,
    Secrets,
    Github,
    Sso,
    Settings,
}

impl Section {
    pub const ALL: [Section; 8] =
        [Self::Overview, Self::People, Self::Deploys, Self::Access, Self::Secrets, Self::Github, Self::Sso, Self::Settings];

    /// The section a path names (`people`, `deploys`…); None for any other.
    pub fn parse(path: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.path() == path && *s != Self::Overview)
    }

    pub fn path(self) -> &'static str {
        match self {
            Self::Overview => "",
            Self::People => "people",
            Self::Deploys => "deploys",
            Self::Access => "access",
            Self::Secrets => "secrets",
            Self::Github => "github",
            Self::Sso => "sso",
            Self::Settings => "settings",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Overview => "Overview",
            Self::People => "People",
            Self::Deploys => "Deploys",
            Self::Access => "Access keys",
            Self::Secrets => "Secrets",
            Self::Github => "GitHub",
            Self::Sso => "Sign-in (SSO)",
            Self::Settings => "Settings",
        }
    }

    /// Whether someone with `role` sees it: everyone the overview, people and deploys; an owner or admin the rest,
    /// but settings (deleting the team) only an owner.
    pub fn open_to(self, role: &str) -> bool {
        match self {
            Self::Overview | Self::People | Self::Deploys => true,
            Self::Settings => role == "owner",
            _ => matches!(role, "owner" | "admin"),
        }
    }

    /// Its address under the team's.
    pub fn href(self, slug: &str) -> String {
        match self {
            Self::Overview => format!("/teams/{}", esc(slug)),
            s => format!("/teams/{}/{}", esc(slug), s.path()),
        }
    }
}

/// A team as `/teams` lists it.
#[derive(Debug, Clone, Default)]
pub struct TeamRow {
    pub slug: String,
    pub name: String,
    pub role: String,
    /// its hub's address ('' for a team from before hubs)
    pub url: String,
    pub state: String,
}

#[derive(Debug, Clone, Default)]
pub struct TeamsPage {
    pub user: PageUser,
    pub teams: Vec<TeamRow>,
    pub csrf: String,
    pub flash: String,
    pub tone: Tone,
}

#[derive(Debug, Clone, Default)]
pub struct MemberRow {
    pub handle: String,
    pub role: String,
}

#[derive(Debug, Clone, Default)]
pub struct InviteRow {
    pub id: String,
    pub role: String,
    pub uses_left: i64,
    pub expires_at: i64,
    pub created_by: String,
}

#[derive(Debug, Clone, Default)]
pub struct HubKeyRow {
    pub id: String,
    pub name: String,
    pub hint: String,
    pub rights: String,
    pub created_by: String,
    pub last_used_at: Option<i64>,
}

/// One of the hub's webhook trigger URLs: never the token, its last four characters.
#[derive(Debug, Clone, Default)]
pub struct HookRow {
    pub id: String,
    pub trigger: String,
    pub hint: String,
    pub last_used_at: Option<i64>,
}

#[derive(Debug, Clone, Default)]
pub struct DeployRow {
    pub n: i64,
    pub by: String,
    pub source: String,
    pub state: String,
    /// created, updated, deleted
    pub counts: (i64, i64, i64),
    pub error: Option<String>,
    pub started_at: i64,
}

/// A team's GitHub App, as its page says it.
#[derive(Debug, Clone, Default)]
pub struct GithubRow {
    /// the grid has a GitHub App teams can install
    pub app: bool,
    /// connected: the account it's on, who connected it and when
    pub connected: Option<(String, String, i64)>,
}

#[derive(Debug, Clone, Default)]
pub struct TeamPage {
    pub user: PageUser,
    pub slug: String,
    pub name: String,
    pub url: String,
    pub state: String,
    /// your role in it
    pub role: String,
    pub members: Vec<MemberRow>,
    pub invites: Vec<InviteRow>,
    pub keys: Vec<HubKeyRow>,
    /// the hub's env vars' names, and its harness sign-ins (agent, set)
    pub env: Vec<String>,
    pub logins: Vec<(String, bool)>,
    /// the grid keeps secrets (it has a master key)
    pub sealed: bool,
    pub deploys: Vec<DeployRow>,
    /// the hub's webhook trigger URLs (owners and admins)
    pub hooks: Vec<HookRow>,
    /// its GitHub App: whether the grid has one, and the team's installation (ADR-0148 §8e)
    pub github: GithubRow,
    /// its own sign-in (ADR-0152)
    pub sso: super::teams_sso::SsoRow,
    /// the guided setup's step, for an owner on `?step=` (`teams_sso_setup.rs`)
    pub sso_setup: Option<super::teams_sso_setup::Setup>,
    /// a setup is on its way (a draft)
    pub sso_draft: bool,
    /// a key or an invite link just made: (what, the value), said this once
    pub fresh: Option<(String, String)>,
    pub csrf: String,
    pub flash: String,
    pub tone: Tone,
    pub now_ms: i64,
    /// which of the hub's pages this is
    pub section: Section,
}

impl TeamPage {
    pub(super) fn manages(&self) -> bool {
        matches!(self.role.as_str(), "owner" | "admin")
    }

    pub(super) fn base(&self) -> String {
        format!("/teams/{}", esc(&self.slug))
    }
}

pub(super) fn state_pill(state: &str) -> String {
    state_label(state).map_or_else(String::new, |l| {
        let on = if state == "running" { " on" } else { "" };
        format!(r#"<span class="pill{on}"><span class="dot"></span>{l}</span>"#)
    })
}

pub(super) fn role_select(name: &str, roles: &[&str], pick: &str) -> String {
    let opts: String =
        roles.iter().map(|r| format!(r#"<option value="{r}"{}>{r}</option>"#, if *r == pick { " selected" } else { "" })).collect();
    format!(r#"<select class="input sel" name="{name}" aria-label="Role">{opts}</select>"#)
}

/// A section's heading row: its title, and a link or button at its end.
pub(super) fn sechead(id: &str, title: &str, end: &str) -> String {
    format!(r#"<div class="sechead"><h2 class="sec" id="{id}">{title}</h2>{end}</div>"#)
}

pub fn teams_page(cfg: &PageCfg, p: &TeamsPage) -> String {
    let hidden = hidden(&p.csrf);
    let rows: String = p
        .teams
        .iter()
        .map(|t| {
            let sub = if t.url.is_empty() { "No hub yet".to_owned() } else { super::home::bare(&t.url).to_owned() };
            format!(
                r#"<a class="r link" href="/teams/{slug}"><span class="ic">{STACK}</span><div class="tx"><b>{name} {pill}</b><small>{sub} · you’re {role}</small></div><span class="ic">{ARROW}</span></a>"#,
                slug = esc(&t.slug),
                name = esc(&t.name),
                pill = state_pill(&t.state),
                sub = esc(&sub),
                role = esc(&t.role),
            )
        })
        .collect();
    let none = if p.teams.is_empty() {
        format!(
            r#"<div class="r"><span class="ic">{STACK}</span><div class="tx"><b>No teams yet</b><small>A team gets a hub: its own wisp on this grid, where the agents and triggers you share run. Make one below, or open an invite link a teammate sent you.</small></div></div>"#
        )
    } else {
        String::new()
    };
    let body = format!(
        r#"{flash}<div class="acct"><div class="a-main solo">
      <h1 class="h1">Teams</h1>
      <p class="hint">A team’s hub is a wisp the team owns, at its own address: its people open it, and its agents, projects and triggers deploy to it from a folder (<code>wisp grid init</code>), from your terminal or CI.</p>
      <div class="group">{rows}{none}</div>
      <h2 class="sec" id="new">New team</h2>
      <div class="group"><form class="r key-f" method="post" action="/teams">{hidden}<span class="ic">{PLUS}</span><input class="input" name="slug" placeholder="its name, like acme" aria-label="The team's name (its address)" pattern="[a-z0-9][a-z0-9-]{{1,39}}" maxlength="40" autocomplete="off" autocapitalize="none" spellcheck="false" required><input class="input" name="name" placeholder="shown as (optional)" aria-label="What it shows as" maxlength="60" autocomplete="off"><button class="primary">Make the team</button></form></div>
      <p class="hint">Or from a terminal: <code>wisp team new acme</code>.</p>
      </div></div>"#,
        flash = flash(&p.flash, p.tone),
    );
    app_page(&AppPage { user: Some(&p.user), csrf: &p.csrf, tab: Tab::Teams, ..AppPage::new(cfg, "Teams", &body) })
}

/// A role picked from a list sends its form at once (the PENDING script dims it while the page reloads); without
/// script the form's own Save button sends it.
const AUTO_SUBMIT: &str = r"<script>document.addEventListener('change',(e)=>{const s=e.target.closest('select[data-auto]');if(!s||!s.form)return;s.classList.add('wait');s.form.requestSubmit()})</script>";

/// One of a hub's pages: the side nav (chips on a phone), its heading, and the section.
pub fn team_page(cfg: &PageCfg, p: &TeamPage) -> String {
    let hidden = hidden(&p.csrf);
    let sec = if p.section.open_to(&p.role) { p.section } else { Section::Overview };
    let links: String = Section::ALL
        .into_iter()
        .filter(|s| s.open_to(&p.role))
        .map(|s| {
            let cur = if s == sec { r#" aria-current="page""# } else { "" };
            format!(r#"<a href="{}"{cur}>{}</a>"#, s.href(&p.slug), s.title())
        })
        .collect();
    let name = esc(&p.name);
    let head = if sec == Section::Overview {
        format!(
            r#"<p class="crumb"><a href="/teams">Teams</a></p>
      <div class="h-head" id="hub"><span class="av">{init}</span><div class="tx"><h1 class="h1">{name}</h1><small>{pill}<span>{bare} · you’re {role}</span></small></div><button class="ghost line" type="button" data-copy="{url}"><span>Copy address</span></button><a class="primary" href="/go?hub={slug}">Open the hub</a></div>"#,
            init = esc(&p.name.chars().next().unwrap_or('?').to_uppercase().to_string()),
            pill = state_pill(&p.state),
            bare = esc(super::home::bare(&p.url)),
            role = esc(&p.role),
            url = esc(&p.url),
            slug = esc(&p.slug),
        )
    } else {
        format!(
            r#"<p class="crumb"><a href="/teams">Teams</a> / <a href="{home}">{name}</a></p><h1 class="h1">{title}</h1>"#,
            home = Section::Overview.href(&p.slug),
            title = sec.title(),
        )
    };
    let main = match sec {
        Section::Overview => teams_hub::overview(p),
        Section::People => teams_hub::people(p, &hidden),
        Section::Deploys => teams_hub::deploys_page(p),
        Section::Access => teams_admin::access(p, &hidden),
        Section::Secrets => teams_admin::secrets(p, &hidden),
        Section::Github => teams_admin::github(p, &hidden),
        Section::Sso => teams_admin::sso(p),
        Section::Settings => teams_admin::settings(p, &hidden),
    };
    let body = format!(
        r#"{flash}<div class="acct hub">
      <aside class="a-side">
        <div class="a-who"><span class="av">{init}</span><div><b title="{name}">{name}</b><small>you’re {role}</small></div></div>
        <nav class="a-nav" aria-label="{name}">{links}</nav>
      </aside>
      <div class="a-main">
      <nav class="h-chips" aria-label="{name}">{links}</nav>
      {head}
      {main}
      </div></div>
      {COPY_JS}{LIVE}{AUTO_SUBMIT}"#,
        flash = flash(&p.flash, p.tone),
        init = esc(&p.name.chars().next().unwrap_or('?').to_uppercase().to_string()),
        role = esc(&p.role),
    );
    let title = if sec == Section::Overview { p.name.clone() } else { format!("{} · {}", sec.title(), p.name) };
    app_page(&AppPage { user: Some(&p.user), csrf: &p.csrf, tab: Tab::Teams, ..AppPage::new(cfg, &title, &body) })
}

#[cfg(test)]
#[path = "teams_tests.rs"]
mod tests;
