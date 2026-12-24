//! What the Teams pages show, and to whom (ADR-0148).
use super::*;

fn cfg() -> PageCfg {
    PageCfg { name: "wisp Grid".into(), public_url: "https://grid.test".into(), ..PageCfg::default() }
}

fn hub(role: &str) -> TeamPage {
    TeamPage {
        user: PageUser { handle: "ada".into(), ..PageUser::default() },
        slug: "acme".into(),
        name: "Acme".into(),
        url: "https://acme.grid.test".into(),
        state: "running".into(),
        role: role.into(),
        members: vec![MemberRow { handle: "ada".into(), role: role.into() }, MemberRow { handle: "bo".into(), role: "member".into() }],
        keys: vec![HubKeyRow {
            id: "0a1b".into(),
            name: "ci-main".into(),
            hint: "my80".into(),
            rights: "deploy".into(),
            ..HubKeyRow::default()
        }],
        env: vec!["GH_TOKEN".into()],
        logins: vec![("claude".into(), false)],
        sealed: true,
        deploys: vec![DeployRow {
            n: 2,
            by: "ci-main".into(),
            source: "acme/agents@a1b2c3".into(),
            state: "done".into(),
            counts: (2, 1, 0),
            ..DeployRow::default()
        }],
        csrf: "tok".into(),
        now_ms: 1_793_000_000_000,
        ..TeamPage::default()
    }
}

fn at(role: &str, section: Section) -> String {
    team_page(&cfg(), &TeamPage { section, ..hub(role) })
}

/// Every page of the hub `role` may open, as one string (a closed one shows the overview).
fn all(p: &TeamPage) -> String {
    Section::ALL.into_iter().map(|section| team_page(&cfg(), &TeamPage { section, ..p.clone() })).collect()
}

#[test]
fn an_owner_runs_the_hub_and_a_member_sees_its_people_and_deploys_only() {
    let owner = all(&hub("owner"));
    for part in [
        r#"href="/go?hub=acme""#,
        r#"action="/teams/acme/members""#,
        r#"action="/teams/acme/invites""#,
        r#"action="/teams/acme/keys""#,
        r#"action="/teams/acme/secrets""#,
        r#"action="/teams/acme/hooks""#,
        r#"action="/teams/acme/delete""#,
        "ci-main",
        "GH_TOKEN",
        "acme/agents@a1b2c3",
        "2 added · 1 changed",
        r#"aria-current="page">Teams"#,
    ] {
        assert!(owner.contains(part), "an owner's pages have {part}");
    }
    let member = all(&hub("member"));
    for part in [r#"href="/go?hub=acme""#, "acme/agents@a1b2c3", "Leave"] {
        assert!(member.contains(part), "a member's pages have {part}");
    }
    for part in [
        "/teams/acme/keys",
        "/teams/acme/secrets",
        "/teams/acme/invites",
        "/teams/acme/delete",
        "/teams/acme/hooks",
        "/teams/acme/access",
        "/teams/acme/settings",
        "GH_TOKEN",
        "/members/bo/remove",
        "Set up ·",
    ] {
        assert!(!member.contains(part), "a member's pages have no {part}");
    }
    // an admin manages, but deletes nothing and makes no owners
    let admin = all(&hub("admin"));
    assert!(admin.contains("/teams/acme/keys") && !admin.contains("/teams/acme/delete") && !admin.contains(r#"<option value="owner""#));
}

/// Each concern is its own page (`/teams/acme/<path>`), named in the side nav and the phone's chips, the open one
/// marked; a member's nav has the three they may open.
#[test]
fn a_hub_is_an_overview_and_a_page_per_concern() {
    for s in Section::ALL {
        assert_eq!(Section::parse(s.path()), (s != Section::Overview).then_some(s), "{s:?}");
    }
    assert_eq!(Section::parse("nope"), None);
    let secrets = at("owner", Section::Secrets);
    assert!(secrets.contains(r#"<a href="/teams/acme/secrets" aria-current="page">Secrets</a>"#), "{secrets}");
    assert!(secrets.contains(r#"<h1 class="h1">Secrets</h1>"#) && !secrets.contains(r#"action="/teams/acme/keys""#));
    assert!(secrets.contains("<title>Secrets · Acme"), "the tab says the page");
    let member = at("member", Section::Overview);
    let nav = |page: &str| page.matches(r#"<a href="/teams/acme"#).count();
    assert_eq!(nav(&member), 2 * 3, "Overview, People, Deploys, in the side nav and the chips: {member}");
    assert_eq!(nav(&at("owner", Section::Overview)), 2 * 8);
    // a member asking for an owner's page gets the overview
    assert!(at("member", Section::Secrets).contains(r#"<a href="/teams/acme" aria-current="page">Overview</a>"#));
}

/// The overview's numbers, and what's left to set up, in order, the first to do as the one primary button; once all is
/// done the list goes. A deploy's changes are words, and its failure is its own line.
#[test]
fn the_overview_says_where_the_hub_stands_and_what_is_left_to_set_up() {
    let mut p = hub("owner");
    p.env.clear();
    p.github = GithubRow { app: true, connected: None };
    p.deploys.insert(
        0,
        DeployRow {
            n: 3,
            by: "ada".into(),
            state: "failed".into(),
            error: Some("crew reviewer: unknown harness `gemini`".into()),
            started_at: p.now_ms - 3_600_000,
            ..DeployRow::default()
        },
    );
    let page = team_page(&cfg(), &p);
    for part in [
        "Last deploy",
        r#"<span class="h-bad">failed</span>"#,
        r#"<span class="h-warn">0 of 1</span> signed in"#,
        "Set up · 3 of 5",
        r#"<span class="h-warn">not connected</span>"#,
        r#"<a class="ghost line" href="/teams/acme/github">Connect GitHub</a>"#,
        r#"<a class="ghost line" href="/teams/acme/secrets">Sign in to Claude</a>"#,
        r#"<tr class="h-err"><td colspan="6">crew reviewer: unknown harness `gemini`</td></tr>"#,
        "no changes",
    ] {
        assert!(page.contains(part), "the overview has {part}: {page}");
    }
    p.logins = vec![("claude".into(), true)];
    p.github = GithubRow { app: true, connected: Some(("acme".into(), "ada".into(), 0)) };
    let done = team_page(&cfg(), &p);
    assert!(!done.contains("Set up ·") && done.contains(r#"<span class="h-good">1 of 1</span>"#), "{done}");
    assert!(!team_page(&cfg(), &hub("member")).contains("Set up ·"), "a member doesn't set it up");
}

/// An owner changes anyone's role from a list that sends itself; an admin a member's or viewer's only; never your own.
#[test]
fn roles_change_in_place() {
    let mut p = TeamPage { section: Section::People, ..hub("owner") };
    p.members.push(MemberRow { handle: "cy".into(), role: "admin".into() });
    let owner = team_page(&cfg(), &p);
    assert!(owner.contains(r#"<input type="hidden" name="handle" value="bo"><select data-auto class="input sel" name="role""#), "{owner}");
    assert!(owner.contains(r#"value="cy"><select data-auto"#) && !owner.contains(r#"value="ada"><select"#), "not your own");
    assert!(owner.contains("<noscript><button class=\"ghost line\">Save</button></noscript>") && owner.contains("requestSubmit"));
    p.role = "admin".into();
    p.members[0].role = "admin".into();
    let admin = team_page(&cfg(), &p);
    assert!(admin.contains(r#"value="bo"><select data-auto"#) && !admin.contains(r#"value="cy"><select"#), "an admin leaves admins be");
    assert!(!admin.contains("/members/cy/remove"));
    p.role = "member".into();
    assert!(!team_page(&cfg(), &p).contains("data-auto class"), "a member changes nobody");
}

/// Every agent's sign-in says its own name: a codex row never says Claude, and its field asks for a codex token.
#[test]
fn an_agents_sign_in_says_its_own_name() {
    let mut p = TeamPage { section: Section::Secrets, ..hub("owner") };
    p.logins = vec![("claude".into(), true), ("codex".into(), false)];
    let page = team_page(&cfg(), &p);
    assert!(page.contains("<b>Codex</b><small class=\"h-warn\">Not signed in: its Codex agents can’t run</small>"), "{page}");
    assert!(page.contains(r#"placeholder="its Codex token""#) && !page.contains("can’t run Claude"));
    assert!(page.contains("<b>Claude</b><small>Signed in"));
}

#[test]
fn a_key_or_a_link_just_made_is_said_once_and_what_people_typed_is_escaped() {
    let mut p = hub("owner");
    p.fresh = Some(("ci-main".into(), "wgt_secret".into()));
    let page = all(&p);
    assert!(page.contains("wgt_secret") && page.contains("gh secret set WISP_HUB_KEY"));
    p.fresh = Some(("invite".into(), "https://grid.test/join/wgi_x".into()));
    let page = all(&p);
    assert!(page.contains("https://grid.test/join/wgi_x") && !page.contains("wgt_secret"));
    p.name = "<script>x</script>".into();
    assert!(!all(&p).contains("<script>x</script>"));
    let list = teams_page(
        &cfg(),
        &TeamsPage {
            teams: vec![TeamRow {
                slug: "acme".into(),
                name: "Acme".into(),
                role: "owner".into(),
                url: "https://acme.grid.test".into(),
                state: "stopped".into(),
            }],
            ..TeamsPage::default()
        },
    );
    assert!(list.contains(r#"href="/teams/acme""#) && list.contains("acme.grid.test") && list.contains(r#"action="/teams""#));
}

/// A team's GitHub (ADR-0148 §8e): no App on the grid points at `GH_TOKEN`; with one, Connect; connected, its account
/// and Disconnect. Only an owner or admin sees it.
#[test]
fn github_says_whether_the_grid_has_an_app_and_the_teams_installation() {
    let page = |g: GithubRow, role: &str| team_page(&cfg(), &TeamPage { github: g, section: Section::Github, ..hub(role) });
    let none = page(GithubRow::default(), "owner");
    assert!(
        none.contains(r#"<h1 class="h1">GitHub</h1>"#) && none.contains("No GitHub App on this grid") && !none.contains("Connect GitHub"),
        "{none}"
    );
    let can = page(GithubRow { app: true, connected: None }, "admin");
    assert!(can.contains(r#"action="/teams/acme/github/connect""#) && can.contains("Connect GitHub"), "{can}");
    let on = page(GithubRow { app: true, connected: Some(("acme-<org>".into(), "ada".into(), 1_793_000_000_000)) }, "owner");
    assert!(on.contains("Connected to acme-&#60;org&#62;") && on.contains(r#"action="/teams/acme/github/disconnect""#), "{on}");
    assert!(!page(GithubRow { app: true, connected: None }, "member").contains("/github/connect"), "a member doesn't manage it");
}

/// ADR-0156: the team page says how to add the hub to a harness as a remote MCP server.
#[test]
fn the_overview_says_how_to_reach_the_hub_from_a_harness() {
    let mut p = TeamPage { slug: "acme".into(), url: "https://acme.g.test".into(), role: "member".into(), ..TeamPage::default() };
    p.user.handle = "bo".into();
    let html = super::teams_hub::overview(&p);
    assert!(html.contains("Use it from your harness"), "{html}");
    assert!(html.contains("claude mcp add --transport http acme https://acme.g.test/api/mcp"), "{html}");
    assert!(html.contains(r#"data-copy="https://acme.g.test/api/mcp""#), "{html}");
}
