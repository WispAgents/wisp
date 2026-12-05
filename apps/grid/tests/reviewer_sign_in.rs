//! The reviewer's sign-in (ADR-0170): grid.json's `auth.reviewer` signs one username and password in to one account,
//! for app store reviewers who can't use their own. Off: no link, 404. On: a link on /signin, a wrong password is
//! refused, the right one signs in to the same account each time, and guesses are counted per address.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::Arc;

use serde_json::{Value, json};
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;

const PASS: &str = "correct horse battery staple";

struct Rig {
    c: reqwest::Client,
    root: String,
    stop: CancellationToken,
    dir: std::path::PathBuf,
    grid: Arc<wisp_grid::edge::Grid>,
}

async fn rig(name: &str, reviewer: Option<Value>) -> Rig {
    let dir = std::env::temp_dir().join(format!("wisp-grid-reviewer-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let mut auth = json!({ "dev": false, "signup": "open" });
    if let Some(r) = reviewer {
        auth["reviewer"] = r;
    }
    let file = json!({ "domain": "wisp.localhost", "listen": { "host": "127.0.0.1", "port": port }, "auth": auth });
    let cfg = wisp_grid::config::for_test(&dir, file).unwrap();
    let clock = wisp_grid::clock::system();
    let db = Arc::new(wisp_grid::db::Db::open(&dir, clock.now_ms()).unwrap());
    let url_cfg = cfg.clone();
    let boxes = wisp_grid::hostd::ProcessHost::new(
        wisp_grid::hostd::ProcessOptions {
            bin: "/nonexistent/wisp".into(),
            data: dir.clone(),
            idle_ms: 60_000,
            check_ms: 1000,
            start_ms: 2_000,
            max_running: 1,
            max_running_per_user: 4,
            wake_retry_ms: 30_000,
            queue_ms: 120_000,
            env: Vec::new(),
            url_of: Arc::new(move |h| url_cfg.instance_url(h)),
            boxd: None,
            previews: false,
        },
        clock.clone(),
    );
    let grid = wisp_grid::edge::Grid::new(cfg, db, clock, boxes);
    let stop = CancellationToken::new();
    tokio::spawn(wisp_grid::edge::serve(grid.clone(), listener, stop.clone()));
    let c = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .resolve("wisp.localhost", ([127, 0, 0, 1], port).into())
        .build()
        .unwrap();
    Rig { c, root: format!("http://wisp.localhost:{port}"), stop, dir, grid }
}

impl Rig {
    async fn get(&self, path: &str) -> (u16, String) {
        let r = self.c.get(format!("{}{path}", self.root)).send().await.unwrap();
        (r.status().as_u16(), r.text().await.unwrap())
    }
    async fn sign_in(&self, user: &str, pass: &str, ip: &str) -> reqwest::Response {
        self.c
            .post(format!("{}/signin/password", self.root))
            .header("x-forwarded-for", ip)
            .header("content-type", "application/x-www-form-urlencoded")
            .body(
                url::form_urlencoded::Serializer::new(String::new())
                    .extend_pairs([("username", user), ("password", pass), ("return", "/activate?code=ABCD-EFGH&app=android")])
                    .finish(),
            )
            .send()
            .await
            .unwrap()
    }
    fn done(self) {
        self.stop.cancel();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn without_auth_reviewer_there_is_no_link_and_no_form() {
    let g = rig("off", None).await;
    let (_, page) = g.get("/signin").await;
    assert!(!page.contains("/signin/password"));
    assert_eq!(g.get("/signin/password").await.0, 404);
    assert_eq!(g.sign_in("review", PASS, "203.0.113.1").await.status(), 404);
    g.done();
}

#[tokio::test(flavor = "multi_thread")]
async fn the_reviewer_signs_in_with_the_password_to_one_account_and_a_wrong_one_is_refused() {
    let hash = wisp_grid::shares::hash_password(PASS);
    let g =
        rig("on", Some(json!({ "username": "review", "passwordHash": hash, "email": "Reviewer@Trywisp.dev", "name": "App review" }))).await;
    let (_, page) = g.get("/signin?return=%2Factivate").await;
    assert!(page.contains("/signin/password?return=%2Factivate"), "the link keeps where to go back to");
    let (status, form) = g.get("/signin/password?return=%2Factivate%3Fcode%3DX").await;
    assert_eq!(status, 200);
    assert!(form.contains(r#"name="password""#) && form.contains(r#"value="/activate?code=X""#));

    let wrong = g.sign_in("review", "not the password at all", "203.0.113.2").await;
    assert_eq!(wrong.status(), 401);
    assert!(wrong.headers().get("set-cookie").is_none());
    assert_eq!(g.sign_in("someone", PASS, "203.0.113.2").await.status(), 401, "the username must match too");

    let user_of = |r: &reqwest::Response| {
        let c = r.headers()["set-cookie"].to_str().unwrap().split(';').next().unwrap().split_once('=').unwrap().1.to_owned();
        g.grid.accounts.session(&c).unwrap().expect("a session")
    };
    let ok = g.sign_in("review", PASS, "203.0.113.3").await;
    assert_eq!(ok.status().as_u16() / 100, 3);
    assert_eq!(ok.headers()["location"], "/activate?code=ABCD-EFGH&app=android");
    let first = user_of(&ok);
    let again = g.sign_in("review", PASS, "203.0.113.4").await;
    assert_eq!(user_of(&again).id, first.id, "the same account each time");
    assert_eq!(first.email.as_deref(), Some("reviewer@trywisp.dev"));
    g.done();
}

#[tokio::test(flavor = "multi_thread")]
async fn guesses_are_counted_per_address() {
    let hash = wisp_grid::shares::hash_password(PASS);
    let g = rig("limit", Some(json!({ "username": "review", "passwordHash": hash }))).await;
    for _ in 0..5 {
        assert_eq!(g.sign_in("review", "wrong guess here", "198.51.100.7").await.status(), 401);
    }
    assert_eq!(g.sign_in("review", PASS, "198.51.100.7").await.status(), 429, "the sixth try in a minute waits");
    assert_eq!(g.sign_in("review", PASS, "198.51.100.8").await.status().as_u16() / 100, 3, "another address isn't held");
    g.done();
}
