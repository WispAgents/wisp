//! The phone apps' early access, end to end (ADR-0169, ADR-0174): a post to `/api/waitlist` for Android puts the address
//! in the Play testers group (Cloud Identity) and emails it the opt-in link (Resend), and answers `added` with the link;
//! for the iPhone, with `earlyAccess.ios`, it emails the `TestFlight` public link and answers it as `ios`; without it the
//! iPhone stays a list. A stand-in plays Google and Resend.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;

const LINK: &str = "https://play.google.com/apps/testing/dev.trywisp.mobile";
const TESTFLIGHT: &str = "https://testflight.apple.com/join/AbC123xy";

type Seen = Arc<Mutex<Vec<(String, String)>>>;

/// Google's token endpoint and Groups API, and Resend, on one port: each request's line and body are kept.
async fn stand_in(group_down: Arc<Mutex<bool>>) -> (String, Seen) {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    let seen: Seen = Arc::default();
    let kept = seen.clone();
    tokio::spawn(async move {
        loop {
            let (mut s, _) = l.accept().await.unwrap();
            let (kept, down) = (kept.clone(), group_down.clone());
            tokio::spawn(async move {
                let mut buf = Vec::new();
                let mut chunk = [0u8; 8192];
                let (head, mut body) = loop {
                    let n = s.read(&mut chunk).await.unwrap();
                    if n == 0 {
                        return;
                    }
                    buf.extend_from_slice(&chunk[..n]);
                    if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                        break (String::from_utf8_lossy(&buf[..i]).to_string(), buf[i + 4..].to_vec());
                    }
                };
                let len: usize = head
                    .lines()
                    .find_map(|l| l.to_ascii_lowercase().strip_prefix("content-length:").map(|v| v.trim().parse().unwrap()))
                    .unwrap_or(0);
                while body.len() < len {
                    let n = s.read(&mut chunk).await.unwrap();
                    body.extend_from_slice(&chunk[..n]);
                }
                let line = head.lines().next().unwrap_or_default().to_owned();
                kept.lock().unwrap().push((line.clone(), String::from_utf8_lossy(&body).to_string()));
                let path = line.split(' ').nth(1).unwrap_or_default();
                let (status, out) = if path == "/token" {
                    (200, json!({ "access_token": "ya29.t", "expires_in": 3600 }))
                } else if path.starts_with("/v1/groups:lookup") {
                    (200, json!({ "name": "groups/03abc" }))
                } else if path == "/v1/groups/03abc/memberships" && *down.lock().unwrap() {
                    (503, json!({ "error": { "message": "The service is currently unavailable." } }))
                } else if path == "/v1/groups/03abc/memberships" {
                    (200, json!({ "done": true }))
                } else if path == "/emails" || path == "/v3/trywisp.dev/messages" {
                    (200, json!({ "id": "m1" }))
                } else {
                    (404, json!({}))
                };
                let out = out.to_string();
                let reply = format!(
                    "HTTP/1.1 {status} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{out}",
                    out.len()
                );
                let _ = s.write_all(reply.as_bytes()).await;
            });
        }
    });
    (url, seen)
}

struct Rig {
    grid: Arc<wisp_grid::edge::Grid>,
    c: reqwest::Client,
    root: String,
    stop: CancellationToken,
    dir: std::path::PathBuf,
}

async fn rig(name: &str, google: &str) -> Rig {
    rig_with(name, google, "resend").await
}

async fn rig_with(name: &str, google: &str, provider: &str) -> Rig {
    rig_full(name, google, provider, false).await
}

async fn rig_full(name: &str, google: &str, provider: &str, ios: bool) -> Rig {
    use rsa::pkcs8::EncodePrivateKey as _;
    let dir = std::env::temp_dir().join(format!("wisp-grid-early-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let key = rsa::RsaPrivateKey::new(&mut rsa::rand_core::OsRng, 1024).unwrap();
    let pem = key.to_pkcs8_pem(rsa::pkcs8::LineEnding::LF).unwrap().to_string();
    let sa = json!({ "project_id": "wisp-play", "client_email": "early@wisp-play.iam.gserviceaccount.com", "private_key": pem, "token_uri": format!("{google}/token") });
    std::fs::write(dir.join("sa.json"), sa.to_string()).unwrap();
    std::fs::write(dir.join("resend"), "re_key").unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let mut file = json!({
        "domain": "wisp.localhost", "listen": { "host": "127.0.0.1", "port": port }, "auth": { "dev": true },
        "earlyAccess": {
            "android": { "optInUrl": LINK, "group": "android@trywisp.dev", "serviceAccountFile": dir.join("sa.json"), "api": google },
            "mail": { "provider": provider, "from": "wisp <hello@trywisp.dev>", "apiKeyFile": dir.join("resend"), "api": google }
        }
    });
    if ios {
        file["earlyAccess"]["ios"] = json!({ "testflightUrl": TESTFLIGHT });
    }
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
    let c = reqwest::Client::builder().no_proxy().resolve("wisp.localhost", ([127, 0, 0, 1], port).into()).build().unwrap();
    Rig { grid, c, root: format!("http://wisp.localhost:{port}"), stop, dir }
}

impl Rig {
    async fn wait(&self, body: &Value) -> Value {
        let r = self.c.post(format!("{}/api/waitlist", self.root)).header("origin", "https://trywisp.dev").json(body).send().await.unwrap();
        assert_eq!(r.status(), 200);
        r.json().await.unwrap()
    }
    fn done(self) {
        self.stop.cancel();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn asking_for_android_adds_the_address_to_the_testers_and_emails_the_link_once() {
    let down = Arc::new(Mutex::new(false));
    let (google, seen) = stand_in(down.clone()).await;
    let g = rig("added", &google).await;
    let a = g.wait(&json!({ "email": " Ada@X.dev ", "kind": "phone-app", "platform": "android", "source": "in-app" })).await;
    assert_eq!(a, json!({ "ok": true, "kind": "phone-app", "platform": "android", "access": "added", "link": LINK }));
    // again: the same answer, no second email
    let again = g.wait(&json!({ "email": "ada@x.dev", "kind": "phone-app", "platform": "both" })).await;
    assert_eq!((again["access"].as_str(), again["link"].as_str()), (Some("added"), Some(LINK)));
    let seen = seen.lock().unwrap().clone();
    let member: Vec<&(String, String)> = seen.iter().filter(|(l, _)| l.starts_with("POST /v1/groups/03abc/memberships")).collect();
    assert_eq!(serde_json::from_str::<Value>(&member[0].1).unwrap()["preferredMemberKey"]["id"], "ada@x.dev");
    let mails: Vec<Value> =
        seen.iter().filter(|(l, _)| l.starts_with("POST /emails")).map(|(_, b)| serde_json::from_str(b).unwrap()).collect();
    assert_eq!(mails.len(), 1);
    assert_eq!(mails[0]["to"], json!(["ada@x.dev"]));
    assert!(mails[0]["text"].as_str().unwrap().contains(LINK));
    // iPhone stays a list: no access, no link, nothing sent
    let before = seen.len();
    let ios = g.wait(&json!({ "email": "bob@x.dev", "kind": "phone-app", "platform": "ios" })).await;
    assert_eq!(ios, json!({ "ok": true, "kind": "phone-app", "platform": "ios" }));
    let rows = g.grid.early.as_ref().unwrap().rows().unwrap();
    assert_eq!(rows, [("ada@x.dev".to_owned(), "sent".to_owned(), 0, None)]);
    assert_eq!(before, seen.len());
    g.done();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_group_that_is_down_answers_requested_with_no_link_and_the_sweep_adds_it_later() {
    let down = Arc::new(Mutex::new(true));
    let (google, seen) = stand_in(down.clone()).await;
    let g = rig("requested", &google).await;
    let a = g.wait(&json!({ "email": "cyd@x.dev", "kind": "phone-app", "platform": "android" })).await;
    assert_eq!(a, json!({ "ok": true, "kind": "phone-app", "platform": "android", "access": "requested" }));
    assert!(!seen.lock().unwrap().iter().any(|(l, _)| l.starts_with("POST /emails")));
    *down.lock().unwrap() = false;
    let ea = g.grid.early.clone().unwrap();
    assert_eq!(ea.sweep().await, 1);
    assert_eq!(ea.rows().unwrap()[0].1, "sent");
    assert_eq!(seen.lock().unwrap().iter().filter(|(l, _)| l.starts_with("POST /emails")).count(), 1);
    g.done();
}

#[tokio::test(flavor = "multi_thread")]
async fn mailgun_sends_the_link_as_a_form_on_the_from_address_domain() {
    let (google, seen) = stand_in(Arc::new(Mutex::new(false))).await;
    let g = rig_with("mailgun", &google, "mailgun").await;
    let a = g.wait(&json!({ "email": "dee@x.dev", "kind": "phone-app", "platform": "android" })).await;
    assert_eq!(a["access"], "added");
    let seen = seen.lock().unwrap().clone();
    let mails: Vec<&String> = seen.iter().filter(|(l, _)| l.starts_with("POST /v3/trywisp.dev/messages")).map(|(_, b)| b).collect();
    assert_eq!(mails.len(), 1);
    let form: Vec<(String, String)> = url::form_urlencoded::parse(mails[0].as_bytes()).into_owned().collect();
    let field = |k: &str| form.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone()).unwrap_or_default();
    assert_eq!(field("to"), "dee@x.dev");
    assert_eq!(field("from"), "wisp <hello@trywisp.dev>");
    assert!(field("text").contains(LINK));
    g.done();
}

#[tokio::test(flavor = "multi_thread")]
async fn asking_for_the_iphone_emails_the_testflight_link_once_and_both_phones_get_their_own_steps() {
    let (google, seen) = stand_in(Arc::new(Mutex::new(false))).await;
    let g = rig_full("ios", &google, "resend", true).await;
    let mails = |seen: &Seen| -> Vec<Value> {
        seen.lock().unwrap().iter().filter(|(l, _)| l.starts_with("POST /emails")).map(|(_, b)| serde_json::from_str(b).unwrap()).collect()
    };
    let a = g.wait(&json!({ "email": "Eve@X.dev", "kind": "phone-app", "platform": "ios", "source": "in-app" })).await;
    assert_eq!(a, json!({ "ok": true, "kind": "phone-app", "platform": "ios", "ios": { "access": "added", "link": TESTFLIGHT } }));
    let m = mails(&seen);
    assert_eq!(m.len(), 1);
    assert_eq!(m[0]["to"], json!(["eve@x.dev"]));
    assert_eq!(m[0]["subject"], "Your early access to wisp for iPhone");
    assert!(m[0]["text"].as_str().unwrap().contains(TESTFLIGHT));
    // nobody is added anywhere for the iPhone: no Google call
    assert!(!seen.lock().unwrap().iter().any(|(l, _)| l.contains("/v1/groups")));
    // again: the same answer, no second email
    let again = g.wait(&json!({ "email": "eve@x.dev", "kind": "phone-app", "platform": "ios" })).await;
    assert_eq!(again["ios"]["link"], TESTFLIGHT);
    assert_eq!(mails(&seen).len(), 1);
    // the same address for Android too: Android's own steps, once
    let both = g.wait(&json!({ "email": "eve@x.dev", "kind": "phone-app", "platform": "both" })).await;
    assert_eq!(
        (both["access"].as_str(), both["link"].as_str(), both["ios"]["access"].as_str()),
        (Some("added"), Some(LINK), Some("added"))
    );
    let m = mails(&seen);
    assert_eq!(m.len(), 2);
    assert_eq!(m[1]["subject"], "Your early access to wisp for Android");
    // Android's list is its own
    assert_eq!(g.grid.early.as_ref().unwrap().rows().unwrap().len(), 1);
    assert_eq!(g.grid.early_ios.as_ref().unwrap().rows().unwrap(), [("eve@x.dev".to_owned(), "sent".to_owned(), 0, None)]);
    g.done();
}
