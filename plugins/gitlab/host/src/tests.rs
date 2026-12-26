//! wisp.gitlab on a fake GitLab behind the kernel's net (a saved token) and behind glab, with the answers GitLab's API
//! documentation gives (`../core/fixtures`). No network, no account.
#![allow(clippy::unwrap_used, clippy::panic)]

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use wisp_kernel::services::{Net, NetRequest, NetResponse, NetService, Secrets, SecretsService};
use wisp_kernel::{App, BoxFuture, Clock, Declarative, Kernel, Manifest, PluginGroup, Result, WireError};
use wisp_proc::{Child, ExecOpts, ExecResult, Exit, Proc, ProcError, ProcService, SpawnOpts};
use wisp_ship_api::{FORGE, Forge, ForgeError, MergeAsk, NewPr, PrAt, Remote};

use crate::GitlabPlugin;

const URL: &str = "https://gitlab.com/marcel.amirault/test-project/-/merge_requests/133";
const P: &str = "/projects/marcel.amirault%2Ftest-project";
const TOKEN: &str = "glpat-secret";

fn read(text: &str) -> Value {
    serde_json::from_str(text).unwrap()
}

#[derive(Default)]
struct Lab {
    /// `METHOD path` (its paging left out) → the answers in turn, the last one again and again
    routes: HashMap<String, Vec<(u16, String)>>,
    /// `METHOD host path`, and the body sent
    asked: Vec<(String, Value)>,
    auth: Vec<String>,
    secrets: HashMap<String, String>,
    /// glab: its arguments and the variables taken out of its environment; None when it isn't installed
    glab: Option<Vec<(Vec<String>, Vec<String>)>>,
    slept: u64,
}

#[derive(Clone, Default)]
struct Fake(Arc<Mutex<Lab>>);

impl Fake {
    fn on(&self, route: &str, answers: &[(u16, Value)]) {
        let text = |v: &Value| v.as_str().map_or_else(|| v.to_string(), str::to_owned);
        self.0.lock().unwrap().routes.insert(route.into(), answers.iter().map(|(s, v)| (*s, text(v))).collect());
    }
    fn answer(&self, method: &str, host: &str, path: &str, body: &[u8]) -> (u16, String) {
        let mut st = self.0.lock().unwrap();
        st.asked.push((format!("{method} {host} {path}"), serde_json::from_slice(body).unwrap_or_default()));
        let path = path.split(['?', '&']).filter(|p| !p.starts_with("per_page=") && !p.starts_with("page=")).collect::<Vec<_>>().join("&");
        match st.routes.get_mut(&format!("{method} {path}")) {
            Some(a) if a.len() > 1 => a.remove(0),
            Some(a) => a[0].clone(),
            None => (404, r#"{"message":"404 Not found"}"#.into()),
        }
    }
    fn asked(&self, method: &str) -> Vec<(String, Value)> {
        self.0.lock().unwrap().asked.iter().filter(|(l, _)| l.starts_with(method)).cloned().collect()
    }
}

impl Net for Fake {
    fn fetch(&self, req: NetRequest) -> BoxFuture<'static, Result<NetResponse>> {
        self.0.lock().unwrap().auth.extend(req.headers.iter().filter(|(k, _)| k == "Authorization").map(|(_, v)| v.clone()));
        let (host, path) = req.url.split_once("/api/v4").unwrap();
        let (status, body) = self.answer(&req.method, host, path, &req.body);
        Box::pin(async move { Ok(NetResponse { status, headers: Vec::new(), body: body.into_bytes() }) })
    }
}

impl Secrets for Fake {
    fn get(&self, key: &str) -> BoxFuture<'static, Result<Option<String>>> {
        let v = self.0.lock().unwrap().secrets.get(key).cloned();
        Box::pin(async move { Ok(v) })
    }
    fn set(&self, _: &str, _: &str) -> BoxFuture<'static, Result<()>> {
        Box::pin(async { Err(WireError::invalid("not here")) })
    }
    fn delete(&self, _: &str) -> BoxFuture<'static, Result<()>> {
        Box::pin(async { Err(WireError::invalid("not here")) })
    }
    fn keys(&self, _: &str) -> BoxFuture<'static, Result<Vec<String>>> {
        Box::pin(async { Ok(Vec::new()) })
    }
}

impl ProcService for Fake {
    fn spawn(&self, _: &str, _: &[String], _: SpawnOpts) -> wisp_proc::Result<Child> {
        Err(ProcError::Unsupported("spawn"))
    }
    fn exec(&self, bin: &str, args: &[String], opts: ExecOpts) -> BoxFuture<'static, wisp_proc::Result<ExecResult>> {
        let missing = Err(ProcError::NotFound(bin.to_owned()));
        match &mut self.0.lock().unwrap().glab {
            None => return Box::pin(async move { missing }),
            Some(calls) => calls.push((args.to_vec(), opts.env.remove.clone())),
        }
        let flag = |f: &str| args.iter().position(|a| a == f).map(|i| args[i + 1].clone()).unwrap();
        let (status, body) = self.answer(&flag("--method"), &flag("--hostname"), &format!("/{}", args[1]), &opts.input.unwrap_or_default());
        let out = ExecResult {
            exit: Exit { code: Some(i32::from(status >= 300)), signal: None },
            stdout: format!("HTTP/2.0 {status} Whatever\nContent-Type: application/json\n\n{body}").into_bytes(),
            stderr: b"glab: HTTP".to_vec(),
            timed_out: false,
            truncated: false,
        };
        Box::pin(async move { Ok(out) })
    }
    fn spawn_detached(&self, _: &str, _: &[String], _: SpawnOpts) -> wisp_proc::Result<u32> {
        Err(ProcError::Unsupported("spawn_detached"))
    }
    fn live(&self) -> usize {
        0
    }
    fn which(&self, _: &str, _: Option<Vec<(String, String)>>) -> BoxFuture<'static, Option<std::path::PathBuf>> {
        Box::pin(async { None })
    }
    fn kill_all(&self, _: std::time::Duration) -> BoxFuture<'static, ()> {
        Box::pin(async {})
    }
}

impl Clock for Fake {
    fn now_ms(&self) -> i64 {
        0
    }
    fn sleep(&self, ms: u64) -> BoxFuture<'static, ()> {
        self.0.lock().unwrap().slept += ms;
        Box::pin(async {})
    }
}

struct T {
    k: Kernel,
    lab: Fake,
    gitlab: Arc<dyn Forge>,
}

/// A wisp with GitLab switched on, a token for gitlab.com, and the documentation's merge request on it.
async fn t() -> T {
    let lab = Fake::default();
    lab.0.lock().unwrap().secrets.insert("GITLAB_TOKEN".into(), TOKEN.into());
    lab.on(&format!("GET {P}/merge_requests/133"), &[(200, read(include_str!("../../core/fixtures/merge_request.json")))]);
    lab.on(&format!("GET {P}/merge_requests/133/approvals"), &[(200, read(include_str!("../../core/fixtures/approvals.json")))]);
    lab.on("GET /projects/15513260/pipelines/538317940/jobs", &[(200, read(include_str!("../../core/fixtures/pipeline_jobs.json")))]);
    let ship = Declarative(Manifest::from_value(json!({ "wispPlugin": 1, "id": "wisp.ship", "version": "1.0.0", "api": "^1" })).unwrap());
    let k = App::new()
        .service::<NetService>(Arc::new(lab.clone()))
        .service::<SecretsService>(Arc::new(lab.clone()))
        .service::<Proc>(Arc::new(lab.clone()))
        .service::<Arc<dyn Clock>>(Arc::new(lab.clone()))
        .plugins(PluginGroup::new().add(ship).add(GitlabPlugin))
        .start()
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    k.set_setting("gitlab.enabled", Some(json!(true))).unwrap();
    let gitlab = k.contributions(&FORGE).pop().unwrap();
    T { k, lab, gitlab }
}

fn at() -> PrAt {
    PrAt { dir: "/w".into(), pr: URL.into(), remote: None }
}

fn remote() -> Remote {
    Remote::parse("git@gitlab.com:marcel.amirault/test-project.git").unwrap()
}

fn new() -> NewPr {
    NewPr {
        dir: "/w".into(),
        remote: remote(),
        branch: "wisp/x".into(),
        base: "main".into(),
        title: "feat: x".into(),
        body: "Why".into(),
        draft: true,
    }
}

fn why<V: std::fmt::Debug>(r: std::result::Result<V, ForgeError>) -> String {
    match r.unwrap_err() {
        ForgeError::Said(m) | ForgeError::Blocked(m) => m,
    }
}

#[tokio::test]
async fn off_by_default_it_claims_nothing() {
    let t = t().await;
    assert!(t.gitlab.claims(&remote()) && t.gitlab.link(URL).is_some());
    t.k.set_setting("gitlab.enabled", None).unwrap();
    assert!(!t.gitlab.claims(&remote()) && t.gitlab.link(URL).is_none());
    assert!(why(t.gitlab.view(&at()).await).contains("off"));
    assert_eq!(t.lab.asked(""), Vec::new());
}

#[tokio::test]
async fn a_merge_request_reads_by_link_number_or_branch_with_the_hosts_token() {
    let t = t().await;
    let pr = t.gitlab.view(&at()).await.unwrap();
    assert_eq!((pr.number, pr.url.as_str(), pr.checks.fail), (133, URL, 2));
    let by = |pr: &str| PrAt { dir: "/w".into(), pr: pr.into(), remote: Some(remote()) };
    assert_eq!(t.gitlab.view(&by("133")).await.unwrap(), pr);
    t.lab.on(&format!("GET {P}/merge_requests&state=opened&source_branch=wisp%2Fx"), &[(200, json!([{ "iid": 133 }]))]);
    assert_eq!(t.gitlab.view(&by("wisp/x")).await.unwrap(), pr);
    assert!(t.lab.0.lock().unwrap().auth.iter().all(|a| a == &format!("Bearer {TOKEN}")));
    assert!(t.lab.asked("").iter().all(|(l, _)| l.contains(" https://gitlab.com /")), "{:?}", t.lab.asked(""));
}

#[tokio::test]
async fn a_draft_opens_with_its_mark_and_one_already_open_is_used() {
    let t = t().await;
    let posts = format!("POST {P}/merge_requests");
    t.lab.on(&posts, &[(201, json!({ "iid": 133 }))]);
    assert_eq!(t.gitlab.create(&new()).await.unwrap().url, URL);
    let (_, body) = t.lab.asked("POST").remove(0);
    assert_eq!(body, json!({ "source_branch": "wisp/x", "target_branch": "main", "title": "Draft: feat: x", "description": "Why" }));

    t.lab.on(&posts, &[(409, json!({ "message": ["Another open merge request already exists for this source branch: !133"] }))]);
    t.lab.on(&format!("GET {P}/merge_requests&state=opened&source_branch=wisp%2Fx&target_branch=main"), &[(200, json!([{ "iid": 133 }]))]);
    assert_eq!(t.gitlab.create(&new()).await.unwrap().number, 133);

    t.lab.on(&posts, &[(403, json!({ "message": "403 Forbidden" }))]);
    assert_eq!(why(t.gitlab.create(&new()).await), "gitlab.com refused: this account may not do that in marcel.amirault/test-project.");
}

#[tokio::test]
async fn a_merge_readies_the_draft_and_squashes_the_head_that_was_reviewed() {
    let t = t().await;
    let mut pr = t.gitlab.view(&at()).await.unwrap();
    pr.draft = true;
    t.lab.on(&format!("PUT {P}/merge_requests/133"), &[(200, json!({}))]);
    t.lab.on(&format!("PUT {P}/merge_requests/133/merge"), &[(200, json!({ "state": "merged" }))]);
    t.gitlab.merge(&at(), &MergeAsk { pr, admin: false }).await.unwrap();
    let puts: Vec<Value> = t.lab.asked("PUT").into_iter().map(|(_, b)| b).collect();
    let merge = json!({ "sha": "e82eb4a098e32c796079ca3915e07487fc4db24c", "squash": true, "should_remove_source_branch": false });
    assert_eq!(puts, [json!({ "title": "Manual job rules" }), merge]);
}

#[tokio::test]
async fn a_merge_gitlab_holds_says_why_and_waits_while_it_is_checking() {
    let t = t().await;
    let pr = t.gitlab.view(&at()).await.unwrap();
    let ask = MergeAsk { pr, admin: false };
    let merge = format!("PUT {P}/merge_requests/133/merge");
    let view = |status: &str| {
        let mut mr = read(include_str!("../../core/fixtures/merge_request.json"));
        mr["detailed_merge_status"] = json!(status);
        (200, mr)
    };
    let get = format!("GET {P}/merge_requests/133");
    let no = (405, json!({ "message": "405 Method Not Allowed" }));

    t.lab.on(&merge, std::slice::from_ref(&no));
    t.lab.on(&get, &[view("ci_must_pass")]);
    assert_eq!(why(t.gitlab.merge(&at(), &ask).await), "!133 can't merge yet: its pipeline has to pass first.");
    t.lab.on(&merge, &[(409, json!({ "message": "SHA does not match HEAD of source branch" }))]);
    assert!(why(t.gitlab.merge(&at(), &ask).await).contains("new commits since you looked"));
    t.lab.on(&merge, &[(401, json!({ "message": "401 Unauthorized" }))]);
    t.lab.on(&get, &[view("mergeable")]);
    assert_eq!(why(t.gitlab.merge(&at(), &ask).await), "This account may not merge into main in marcel.amirault/test-project.");

    t.lab.on(&merge, &[no.clone(), no.clone(), (200, json!({}))]);
    t.lab.on(&get, &[view("checking")]);
    t.gitlab.merge(&at(), &ask).await.unwrap();
    assert_eq!(t.lab.0.lock().unwrap().slept, 2 * crate::CHECK_MS);
    t.lab.on(&merge, &[no]);
    assert!(why(t.gitlab.merge(&at(), &ask).await).contains("still working out"), "it never waits for ever");
    assert!(why(t.gitlab.merge(&at(), &MergeAsk { admin: true, ..ask }).await).contains("no way past"));
}

#[tokio::test]
async fn the_steward_gets_the_log_whether_the_base_fails_too_and_whose_it_is() {
    let t = t().await;
    t.lab.on(&format!("GET {P}/jobs/6/trace"), &[(200, json!("\u{1b}[31;1mERROR: Job failed\u{1b}[0;m\n"))]);
    let job = "https://gitlab.com/marcel.amirault/test-project/-/jobs/6";
    assert_eq!(t.gitlab.log("/w", job).await.unwrap(), "ERROR: Job failed\n");
    assert_eq!(t.gitlab.log("/w", "https://ci.acme.com/1").await.unwrap(), "");

    t.lab.on(&format!("GET {P}/pipelines&ref=main"), &[(200, json!([{ "id": 9, "status": "running" }, { "id": 8, "status": "failed" }]))]);
    t.lab.on(&format!("GET {P}/pipelines/8/jobs&scope[]=failed"), &[(200, json!([{ "name": "rspec:other" }]))]);
    assert!(t.gitlab.fails_on_base(&at(), "main", "rspec:other").await.unwrap());
    assert!(!t.gitlab.fails_on_base(&at(), "main", "teaspoon").await.unwrap());

    t.lab.on(
        "GET /user",
        &[(200, json!({ "id": 4_155_490, "username": "marcel.amirault" })), (200, json!({ "id": 1, "username": "root" }))],
    );
    assert!(t.gitlab.is_mine(&at()).await.unwrap());
    assert!(!t.gitlab.is_mine(&at()).await.unwrap());

    t.lab.on(&format!("GET {P}/merge_requests/133/discussions"), &[(200, read(include_str!("../../core/fixtures/discussions.json")))]);
    assert_eq!(t.gitlab.threads(&at()).await.unwrap(), Vec::new(), "the documentation's threads are on another commit");
}

#[tokio::test]
async fn the_panel_does_without_what_an_older_gitlab_lacks() {
    let t = t().await;
    t.lab.on(&format!("GET {P}/merge_requests/133/discussions"), &[(200, read(include_str!("../../core/fixtures/discussions.json")))]);
    let d = t.gitlab.detail(&at()).await.unwrap();
    assert_eq!((d.pr.number, d.more.files.len(), d.more.notes.len()), (133, 0, 3));
    t.lab.on(&format!("GET {P}/merge_requests/133/diffs"), &[(200, read(include_str!("../../core/fixtures/diffs.json")))]);
    assert_eq!(t.gitlab.detail(&at()).await.unwrap().more.files.len(), 2);
    assert!(t.gitlab.diff(&at()).await.unwrap().starts_with("diff --git a/README b/README"));
}

#[tokio::test]
async fn with_no_token_glab_signs_in_and_another_hosts_token_never_leaves() {
    let t = t().await;
    let own = PrAt { pr: "https://gitlab.acme.com/marcel.amirault/test-project/-/merge_requests/133".into(), ..at() };
    let e = why(t.gitlab.view(&own).await);
    assert!(e.contains("glab auth login --hostname gitlab.acme.com") && e.contains("GITLAB_TOKEN_GITLAB_ACME_COM"), "{e}");
    assert!(t.lab.0.lock().unwrap().auth.is_empty(), "gitlab.com's token isn't gitlab.acme.com's");

    t.lab.0.lock().unwrap().glab = Some(Vec::new());
    assert_eq!(t.gitlab.view(&own).await.unwrap().url, own.pr);
    let calls = t.lab.0.lock().unwrap().glab.clone().unwrap();
    assert_eq!(
        calls[0].0[..5],
        ["api", &format!("{}/merge_requests/133", &P[1..]), "--hostname", "gitlab.acme.com", "--include"].map(String::from)
    );
    assert!(calls.iter().all(|(_, gone)| gone.iter().any(|k| k == "GITLAB_TOKEN")), "{calls:?}");
    assert!(calls.iter().all(|(args, _)| !args.concat().contains(TOKEN)));

    t.lab.on(&format!("GET {P}/merge_requests/133"), &[(401, json!({ "message": "401 Unauthorized" }))]);
    assert!(why(t.gitlab.view(&own).await).contains("isn't signed in to gitlab.acme.com"));
    let e = why(t.gitlab.view(&at()).await);
    assert!(e.contains("GITLAB_TOKEN") && !e.contains(TOKEN), "{e}");
}

#[tokio::test]
async fn a_self_hosted_gitlab_under_a_subpath_takes_its_own_token() {
    let t = t().await;
    t.k.set_setting("gitlab.hosts", Some(json!("https://acme.com:8443/gitlab"))).unwrap();
    t.lab.0.lock().unwrap().secrets.insert("GITLAB_TOKEN_ACME_COM_8443".into(), "other".into());
    let r = Remote::parse("https://acme.com:8443/gitlab/marcel.amirault/test-project.git").unwrap();
    assert!(t.gitlab.claims(&r));
    let pr = t.gitlab.view(&PrAt { dir: "/w".into(), pr: "133".into(), remote: Some(r) }).await.unwrap();
    assert_eq!(pr.url, "https://acme.com:8443/gitlab/marcel.amirault/test-project/-/merge_requests/133");
    assert!(t.lab.0.lock().unwrap().auth.iter().all(|a| a == "Bearer other"));
}
