use super::*;

fn row(state: PairState, created_at: i64) -> PairRow {
    PairRow { id: "p".into(), state, created_at, ..PairRow::default() }
}

#[test]
fn only_an_extensions_origin_may_ask_to_pair() {
    assert!(extension_origin("chrome-extension://abcdefghijklmnopabcdefghijklmnop"));
    assert!(extension_origin("moz-extension://1b2c-3d4e"));
    for not in [
        "",
        "null",
        "chrome-extension://",
        "https://evil.example",
        "http://127.0.0.1:4477",
        "chrome-extension://abc/page.html",
        "chrome-extension://abc.evil.example",
        "xchrome-extension://abc",
    ] {
        assert!(!extension_origin(not), "{not}");
    }
}

#[test]
fn a_fourth_waiting_browser_or_a_switched_off_wisp_is_refused() {
    let now = 1_000_000;
    let three = vec![row(PairState::Pending, now - 1), row(PairState::Pending, now - 2), row(PairState::Pending, now - 3)];
    assert!(may_ask(false, &[], now).is_err());
    assert!(may_ask(true, &three[..2], now).is_ok());
    assert!(may_ask(true, &three, now).is_err());
    // an expired one no longer counts, nor does a paired one
    let mut old = three.clone();
    old[0].created_at = now - PENDING_MS;
    old[1].state = PairState::Paired;
    assert!(may_ask(true, &old, now).is_ok());
}

#[test]
fn a_request_goes_stale_when_denied_or_unanswered_for_ten_minutes() {
    let now = PENDING_MS * 2;
    assert!(!stale(&row(PairState::Pending, now - 1000), now));
    assert!(stale(&row(PairState::Pending, now - PENDING_MS), now));
    assert!(stale(&row(PairState::Denied, now), now));
    assert!(!stale(&row(PairState::Paired, 0), now), "a paired browser stays however old");
    assert_eq!(code_of(42), "0042");
    assert_eq!(code_of(123_456), "3456");
}

#[test]
fn a_pick_becomes_lines_cut_to_size_whatever_the_page_sends() {
    let p = Pick {
        kind: "element".into(),
        tag: "div.card.pro".into(),
        text: "Team   $24\n per month".into(),
        selector: "main > div.cards > div:nth-child(2)".into(),
        html: format!("<div class=\"card pro\">{}</div>", "x".repeat(5000)),
        styles: "padding: 20px; border-radius: 14px".into(),
        rect: Some([404.4, 279.0, 362.0, 220.2]),
        shot: "pick-1.png".into(),
    };
    let l = pick_lines(&p);
    assert!(
        l.starts_with(
            "- The element div.card.pro \"Team $24 per month\" (selector: main > div.cards > div:nth-child(2)) at 362×220 from (404, 279)"
        ),
        "{l}"
    );
    let html = l.lines().find(|x| x.starts_with("  HTML: ")).unwrap();
    assert_eq!(html.chars().count(), "  HTML: ".len() + 800);
    assert!(html.ends_with('…'));
    assert!(l.contains("  Styles: padding: 20px; border-radius: 14px"));
    assert!(l.ends_with("  Screenshot: pick-1.png (attached)"));
    assert!(l.len() < 2_500, "one pick stays small: {}", l.len());
}

#[test]
fn a_selection_is_the_text_it_says() {
    let p = Pick { kind: "text".into(), text: "Pricing starts at $9".into(), ..Pick::default() };
    assert_eq!(pick_lines(&p), "- The text \"Pricing starts at $9\"");
}

#[test]
fn the_prompt_is_the_words_then_the_page_then_each_pick() {
    let a = StartArgs {
        url: "https://acme.dev/pricing?token=secret#top".into(),
        title: "Acme · Pricing".into(),
        prompt: "  Make this card stand out more  ".into(),
        picks: vec![
            Pick { kind: "element".into(), tag: "a.btn".into(), ..Pick::default() },
            Pick { kind: "area".into(), tag: "250×200".into(), ..Pick::default() },
        ],
        ..StartArgs::default()
    };
    let p = prompt(&a);
    assert_eq!(
        p,
        "Make this card stand out more\n\nPicked in Chrome on Acme · Pricing (https://acme.dev/pricing):\n- The element a.btn\n- An area 250×200"
    );
    assert!(!p.contains("secret"), "the query never goes to the agent");
    assert_eq!(title(&a), "Make this card stand out more");
}

#[test]
fn with_no_words_the_picks_say_what_and_with_nothing_start_is_off() {
    let mut a = StartArgs {
        url: "http://localhost:5173/".into(),
        picks: vec![Pick { tag: "nav".into(), ..Pick::default() }],
        ..StartArgs::default()
    };
    assert!(can_start(&a));
    assert!(prompt(&a).starts_with("Look at what I picked on http://localhost:5173/ and fix what's wrong with it."));
    assert_eq!(title(&a), "Fix nav on localhost:5173");
    a.picks.clear();
    assert!(!can_start(&a));
    a.prompt = "Why is this slow?".into();
    assert!(prompt(&a).ends_with("\n\nFrom the page http://localhost:5173/."));
}

#[test]
fn at_most_twelve_picks_go_to_the_agent() {
    let a = StartArgs {
        url: "https://a.b/".into(),
        prompt: "x".into(),
        picks: vec![Pick { tag: "p".into(), ..Pick::default() }; 40],
        ..StartArgs::default()
    };
    assert_eq!(prompt(&a).matches("- The element p").count(), MAX_PICKS);
}

#[test]
fn a_site_is_its_scheme_host_and_port() {
    assert_eq!(site_of("http://localhost:5173/pricing?x=1").as_deref(), Some("http://localhost:5173"));
    assert_eq!(site_of("HTTPS://Acme.dev").as_deref(), Some("https://acme.dev"));
    assert_eq!(site_of("https://user:pw@acme.dev/x").as_deref(), Some("https://acme.dev"));
    assert_eq!(site_of("chrome://settings"), None);
    assert_eq!(site_of("file:///tmp/a.html"), None);
    assert_eq!(site_of("nonsense"), None);
}

#[test]
fn a_github_page_names_its_repo() {
    assert_eq!(github_repo("https://github.com/WispAgents/wisp/pull/1384/files").as_deref(), Some("wispagents/wisp"));
    assert_eq!(github_repo("https://github.com/a/b.git").as_deref(), Some("a/b"));
    assert_eq!(github_repo("https://github.com/a"), None);
    assert_eq!(github_repo("https://github.com/settings/profile"), None);
    assert_eq!(github_repo("https://gitlab.com/a/b"), None);
}

#[test]
fn a_git_config_names_its_github_remotes() {
    let cfg = "[core]\n\tbare = false\n[remote \"origin\"]\n\turl = git@github.com:WispAgents/wisp.git\n\tfetch = +refs/heads/*:refs/remotes/origin/*\n[remote \"fork\"]\n\turl=https://github.com/M0xoo/wisp\n[remote \"gl\"]\n\turl = git@gitlab.com:x/y.git\n[remote \"dup\"]\n\turl = ssh://git@github.com/wispagents/wisp.git\n";
    assert_eq!(remote_repos(cfg), ["wispagents/wisp", "m0xoo/wisp"]);
    assert_eq!(remote_repos(""), Vec::<String>::new());
}

#[test]
fn a_page_belongs_to_its_repos_project_then_its_sites_then_the_only_one() {
    let projects = vec![
        ProjectRepos { path: "/w/web".into(), repos: vec!["acme/web".into()] },
        ProjectRepos { path: "/w/api".into(), repos: vec!["acme/api".into()] },
    ];
    let mut sites = BTreeMap::new();
    sites.insert("http://localhost:5173".to_owned(), "/w/web".to_owned());
    sites.insert("https://gone.dev".to_owned(), "/w/removed".to_owned());
    let m = |u: &str| match_project(u, &projects, &sites);
    assert_eq!(m("https://github.com/acme/api/issues/3"), Some(Matched { path: "/w/api".into(), why: MatchWhy::Repo }));
    assert_eq!(m("http://localhost:5173/pricing"), Some(Matched { path: "/w/web".into(), why: MatchWhy::Site }));
    assert_eq!(m("https://gone.dev/"), None, "a remembered folder that's no longer a project isn't offered");
    assert_eq!(m("https://elsewhere.dev/"), None);
    let one = vec![ProjectRepos { path: "/w/only".into(), repos: vec![] }];
    assert_eq!(match_project("https://x.y/", &one, &BTreeMap::new()), Some(Matched { path: "/w/only".into(), why: MatchWhy::Only }));
}
