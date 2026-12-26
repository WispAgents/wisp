//! ADR-0265: ship asks the forge a repo or a pull request is on, and GitHub's CLI for everything no forge claims. A
//! fake host stands in for GitLab; the last tests read the point through a kernel, as a user's plugin fills it.

use std::sync::{Arc, Mutex};

use serde_json::json;
use wisp_ship_api::{
    CheckItem, Checks, Forge, ForgeError, ForgeFuture, MergeAsk, NewPr, OpenThread, PrAt, PrDetail, PrLink, PrMore, PrSummary, Remote,
};

use super::{H, h};

const MR: &str = "https://gitlab.acme.com/team/app/-/merge_requests/5";
const JOB: &str = "https://gitlab.acme.com/team/app/-/jobs/22";

#[derive(Default)]
#[allow(clippy::struct_excessive_bools)] // what the host says, each on its own
struct Host {
    asked: Vec<String>,
    red: bool,
    merged: bool,
    base_red: bool,
    held: bool,
}

#[derive(Clone, Default)]
struct FakeHost(Arc<Mutex<Host>>);

impl FakeHost {
    fn on(h: &H) -> Self {
        let f = Self::default();
        h.forges.lock().unwrap().push(Arc::new(f.clone()));
        f
    }
    fn say(&self, what: impl Into<String>) {
        self.0.lock().unwrap().asked.push(what.into());
    }
    fn asked(&self) -> Vec<String> {
        self.0.lock().unwrap().asked.clone()
    }
    fn pr(&self) -> PrSummary {
        let st = self.0.lock().unwrap();
        PrSummary {
            number: 5,
            url: MR.into(),
            title: "feat: x".into(),
            state: if st.merged { "MERGED" } else { "OPEN" }.into(),
            merge_state: "CLEAN".into(),
            head: "abc".into(),
            branch: "wisp/repo".into(),
            base: "main".into(),
            checks: Checks { pass: u32::from(!st.red), fail: u32::from(st.red), pending: 0 },
            ..PrSummary::default()
        }
    }
}

fn ok<'a, T: Send + 'a>(v: T) -> ForgeFuture<'a, T> {
    Box::pin(async move { Ok(v) })
}

impl Forge for FakeHost {
    fn name(&self) -> &'static str {
        "GitLab"
    }
    fn claims(&self, remote: &Remote) -> bool {
        remote.host == "gitlab.acme.com"
    }
    fn link(&self, url: &str) -> Option<PrLink> {
        url.starts_with(MR).then(|| PrLink { url: MR.into(), repo: "app".into() })
    }
    fn view<'a>(&'a self, at: &'a PrAt) -> ForgeFuture<'a, PrSummary> {
        self.say(format!("view {}", at.pr));
        ok(self.pr())
    }
    fn detail<'a>(&'a self, at: &'a PrAt) -> ForgeFuture<'a, PrDetail> {
        self.say(format!("detail {}", at.pr));
        ok(PrDetail { pr: self.pr(), more: PrMore { author: "ana".into(), ..PrMore::default() } })
    }
    fn checks<'a>(&'a self, _: &'a PrAt) -> ForgeFuture<'a, Vec<CheckItem>> {
        let state = if self.0.lock().unwrap().red { "fail" } else { "pass" };
        ok(vec![CheckItem { name: "test".into(), workflow: "ci".into(), state: state.into(), url: JOB.into(), ms: None, started_at: None }])
    }
    fn log<'a>(&'a self, _: &'a str, url: &'a str) -> ForgeFuture<'a, String> {
        self.say(format!("log {url}"));
        ok("make\ttest\nerror: expected 3, got 4".into())
    }
    fn fails_on_base<'a>(&'a self, _: &'a PrAt, _: &'a str, _: &'a str) -> ForgeFuture<'a, bool> {
        ok(self.0.lock().unwrap().base_red)
    }
    fn threads<'a>(&'a self, _: &'a PrAt) -> ForgeFuture<'a, Vec<OpenThread>> {
        ok(Vec::new())
    }
    fn is_mine<'a>(&'a self, _: &'a PrAt) -> ForgeFuture<'a, bool> {
        ok(true)
    }
    fn diff<'a>(&'a self, at: &'a PrAt) -> ForgeFuture<'a, String> {
        self.say(format!("diff {}", at.pr));
        ok("diff --git a/a b/a".into())
    }
    fn create<'a>(&'a self, new: &'a NewPr) -> ForgeFuture<'a, PrSummary> {
        self.say(format!("create {}/{} {} -> {}", new.remote.host, new.remote.path, new.branch, new.base));
        ok(self.pr())
    }
    fn merge<'a>(&'a self, at: &'a PrAt, ask: &'a MergeAsk) -> ForgeFuture<'a, ()> {
        self.say(format!("merge {} at {}", at.pr, ask.pr.head));
        let mut st = self.0.lock().unwrap();
        let held = st.held && !ask.admin;
        st.merged = !held;
        Box::pin(async move { if held { Err(ForgeError::Blocked("an approval is missing".into())) } else { Ok(()) } })
    }
}

/// A task shipped from a repo whose origin is `remote`.
async fn shipped(h: &H, remote: &str) {
    let wts = h.track("t", &[("repo", None)]);
    h.git.lock().origin_url = Some(remote.into());
    h.dirty(&wts[0], 1);
    h.ship.ship_all(&h.call, "t", "feat: x", "", false).await.unwrap_or_else(|e| panic!("{e}"));
    h.dirty(&wts[0], 0);
}

#[tokio::test]
async fn a_repo_on_another_host_ships_and_merges_there_and_gh_is_never_asked() {
    let h = h();
    let host = FakeHost::on(&h);
    shipped(&h, "git@gitlab.acme.com:team/app.git").await;
    let task = h.task("t");
    let pr = task.pr().unwrap();
    assert_eq!((pr.number, pr.url.as_str(), pr.host()), (5, MR, "GitLab"));
    assert!(host.asked().contains(&"create gitlab.acme.com/team/app wisp/repo -> main".to_owned()), "{:?}", host.asked());

    let panel = h.ship.details("t").await.unwrap();
    assert_eq!((panel[0].error.clone(), panel[0].more.as_ref().map(|m| m.author.as_str())), (None, Some("ana")));
    assert_eq!(h.ship.pr_diff("t", MR).await.unwrap(), "diff --git a/a b/a");
    assert_eq!(
        h.ship.check_log("t", JOB).await.unwrap(),
        "make    test\nerror: expected 3, got 4",
        "no column of the log is taken for gh's"
    );

    h.ship.merge_all(&h.call, "t", false).await.unwrap_or_else(|e| panic!("{e}"));
    assert!(host.asked().contains(&format!("merge {MR} at abc")), "exactly the head that was reviewed: {:?}", host.asked());
    assert!(h.task("t").pr().unwrap().is_merged());
    assert_eq!(h.gh.lock().calls, Vec::<(Vec<String>, String)>::new());
}

#[tokio::test]
async fn a_merge_the_host_holds_is_asked_about_as_githubs_is() {
    let h = h();
    let host = FakeHost::on(&h);
    host.0.lock().unwrap().held = true;
    shipped(&h, "https://gitlab.acme.com/team/app.git").await;
    let e = h.ship.merge_all(&h.call, "t", false).await.unwrap_err();
    assert!(matches!(e, crate::error::ShipError::Blocked(_)), "{e}");
    h.ship.merge_all(&h.call, "t", true).await.unwrap_or_else(|e| panic!("{e}"));
}

#[tokio::test]
async fn a_red_job_goes_back_to_the_agent_with_its_log_unless_the_base_fails_too() {
    for base_red in [false, true] {
        let h = h();
        let host = FakeHost::on(&h);
        shipped(&h, "https://gitlab.acme.com/team/app.git").await;
        {
            let mut st = host.0.lock().unwrap();
            (st.red, st.base_red) = (true, base_red);
        }
        h.ship.set_steward("t", "fix").unwrap_or_else(|e| panic!("{e}"));
        h.ship.refresh(&h.call, "t").await.unwrap_or_else(|e| panic!("{e}"));
        let ups = h.follow_ups("t");
        assert_eq!(ups.len(), usize::from(!base_red));
        if let Some(up) = ups.first() {
            assert!(up.contains("expected 3, got 4") && up.contains("GitLab") && !up.contains("GitHub"), "{up}");
        }
    }
}

#[tokio::test]
async fn github_keeps_its_path_while_another_host_is_on() {
    let h = h();
    let host = FakeHost::on(&h);
    shipped(&h, "git@github.com:acme/repo.git").await;
    assert_eq!(
        h.task("t").pr().map(|p| (p.url.clone(), p.forge.clone())),
        Some(("https://github.com/acme/repo/pull/1".into(), String::new()))
    );
    h.ship.merge_all(&h.call, "t", false).await.unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(host.asked(), Vec::<String>::new());
}

#[tokio::test]
async fn a_repo_on_a_host_that_is_off_says_where_to_switch_it_on() {
    for (remote, hint) in
        [("git@gitlab.acme.com:team/app.git", true), ("git@github.com:acme/repo.git", false), ("git@work:acme/repo.git", false)]
    {
        let h = h();
        let wts = h.track("t", &[("repo", None)]);
        h.git.lock().origin_url = Some(remote.into());
        h.gh.lock().create_fails = Some("please run: gh auth login".into());
        h.dirty(&wts[0], 1);
        let e = h.ship.ship_all(&h.call, "t", "feat: x", "", false).await.unwrap_err().to_string();
        assert!(e.starts_with("please run: gh auth login"), "{e}");
        assert_eq!(e.contains("This repo is on gitlab.acme.com"), hint, "{e}");
    }
}

#[tokio::test]
async fn an_ssh_alias_is_the_host_it_stands_for() {
    let h = h();
    let host = FakeHost::on(&h);
    h.gh.lock().ssh_alias = Some(("work".into(), "gitlab.acme.com".into()));
    shipped(&h, "git@work:team/app.git").await;
    assert!(host.asked().contains(&"create gitlab.acme.com/team/app wisp/repo -> main".to_owned()), "{:?}", host.asked());
}

#[tokio::test]
async fn a_link_or_a_number_attaches_the_hosts_pull_request() {
    let h = h();
    FakeHost::on(&h);
    h.track("t", &[("repo", None)]);
    h.git.lock().origin_url = Some("https://gitlab.acme.com/team/app.git".into());
    h.git.lock().branch.insert(h.wt("repo").path, "main".into());
    let prompt = format!("look at {MR}/diffs#note_1 and https://gitlab.other.com/a/b/-/merge_requests/1");
    assert_eq!(crate::pasted::attach_links(&h.ship, &h.call, "t", &prompt).await, 1);
    let task = h.task("t");
    let has = |t: &wisp_ship_api::ShipTask| t.prs.iter().map(|x| &x.pr).chain(t.pr()).map(|p| p.url.clone()).collect::<Vec<_>>();
    assert_eq!(has(&task), [MR]);

    let h2 = super::h();
    FakeHost::on(&h2);
    h2.track("t", &[("repo", None)]);
    h2.git.lock().origin_url = Some("https://gitlab.acme.com/team/app.git".into());
    h2.ship.attach(&h2.call, "t", "!5", false).await.unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(has(&h2.task("t")), [MR]);
}

/// A user's plugin fills the point from its manifest: its hosts, its links and one command.
#[tokio::test]
async fn a_users_plugin_adds_a_host_with_its_manifest_and_one_command() {
    use wisp_kernel::{App, Declarative, Manifest, Plugin, PluginGroup, Result, Setup, WireError};
    struct Answer;
    impl wisp_kernel::Command for Answer {
        type Args = serde_json::Value;
        type Out = serde_json::Value;
        const ID: &'static str = "user.tea.forge";
    }
    struct Tea;
    impl Plugin for Tea {
        fn manifest(&self) -> Manifest {
            Manifest::from_value(json!({
                "wispPlugin": 1, "id": "user.tea", "version": "1.0.0", "api": "^1",
                "contributes": {
                    "commands": [{ "id": "user.tea.forge", "title": "Answer ship" }],
                    "ship.forge": [{ "name": "Tea", "hosts": ["git.acme.com"], "link": "/pulls/", "command": "user.tea.forge" }]
                }
            }))
            .unwrap()
        }
        fn setup(&self, s: &mut Setup) -> Result<()> {
            s.command::<Answer, _, _>(|_, _, ask| async move {
                match ask["op"].as_str() {
                    Some("view") => Ok(serde_json::to_value(PrSummary {
                        url: ask["at"]["pr"].as_str().unwrap().into(),
                        number: 12,
                        ..PrSummary::default()
                    })
                    .unwrap()),
                    Some("merge") => Err(WireError::invalid("two approvals are missing")),
                    _ => Ok(json!([])),
                }
            });
            Ok(())
        }
    }
    let ship = Declarative(
        Manifest::from_value(
            json!({ "wispPlugin": 1, "id": "wisp.ship", "version": "1.0.0", "api": "^1", "permissions": ["user:*.forge"] }),
        )
        .unwrap(),
    );
    let k = App::new().plugins(PluginGroup::new().add(Tea).add(ship)).start().await.unwrap_or_else(|e| panic!("{e}"));
    let forges = crate::forges::Forges { gh: h().ship.shipper.gh.clone(), more: crate::forges::more(&k.ctx("wisp.ship").unwrap()) };
    let url = "https://git.acme.com/team/app/pulls/12";
    let asked = forges.of("/w", "12", &format!("{url}/files"));
    let pr = asked.view(7).await.unwrap_or_else(|e| panic!("{e}"));
    assert_eq!((pr.number, pr.url.as_str(), pr.forge.as_str(), pr.checked_at), (12, url, "Tea", 7));
    assert_eq!(asked.repo_of(url), "app");
    let e = asked.merge(&pr, false).await.unwrap_err();
    assert!(e.to_string().contains("Tea: two approvals are missing"), "{e}");
    assert_eq!(forges.at_remote("/w", "", Some("git@git.acme.com:team/app.git")).await.who(), "Tea");
    assert!(forges.at_remote("/w", "", Some("git@github.com:team/app.git")).await.gh);
}
