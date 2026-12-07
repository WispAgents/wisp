//! ADR-0181's edge cases for wisp.share's live guest links, on a kernel with stand-ins for wisp.runtime (one task) and
//! wisp.grid-client (a grid that makes and revokes links), through the guest's real routes.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::many_single_char_names, clippy::too_many_lines)]

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use wisp_kernel::http::{Request, Response};
use wisp_kernel::services::Secrets;
use wisp_kernel::{BoxFuture, Caller, Command, Kernel, Manifest, Plugin, Result, Setup, WireError};
use wisp_runtime_api::events::{SessionChanged, SessionDeleted};
use wisp_runtime_api::model::{Session, SessionState, TurnStatus};
use wisp_testkit::{FakeClock, TestApp};

macro_rules! fake_cmd {
    ($ty:ident, $id:literal) => {
        struct $ty;
        impl Command for $ty {
            const ID: &'static str = $id;
            type Args = Value;
            type Out = Value;
        }
    };
}
fake_cmd!(Get, "runtime.get");
fake_cmd!(SetExt, "runtime.setExt");
fake_cmd!(Turns, "runtime.turns");
fake_cmd!(Activity, "runtime.activity");
fake_cmd!(List, "runtime.list");
fake_cmd!(FollowUp, "runtime.followUp");
fake_cmd!(Archive, "runtime.archive");
fake_cmd!(Delete, "runtime.delete");
fake_cmd!(GuestsCreate, "grid-client.guestsCreate");
fake_cmd!(GuestsRevoke, "grid-client.guestsRevoke");
fake_cmd!(Status, "grid-client.status");

const TASK: &str = "01a1bc12ab34cdef0123456789abcdef";

#[derive(Default)]
#[allow(clippy::struct_excessive_bools)] // the fake runtime's switches, each on its own
struct World {
    ext: BTreeMap<String, Value>,
    running: bool,
    archived: bool,
    deleted: bool,
    follow_ups: Vec<Value>,
    made: u32,
    revoked: Vec<String>,
    signed_in: bool,
}

type W = Arc<Mutex<World>>;

struct Runtime(W);
impl Plugin for Runtime {
    fn manifest(&self) -> Manifest {
        Manifest::from_value(
            json!({ "wispPlugin": 1, "id": "wisp.runtime", "version": "1.0.0-alpha.1", "api": "^1", "activation": ["onStartup"] }),
        )
        .unwrap()
    }
    fn setup(&self, s: &mut Setup) -> Result<()> {
        let w = self.0.clone();
        s.command::<Get, _, _>(move |_c, _call, _a| {
            let w = w.lock().unwrap();
            let gone = w.deleted;
            let t = Session {
                id: TASK.into(),
                title: "Add rate limiting to /login".into(),
                cwd: "/Users/ada/acme".into(),
                agent: "claude".into(),
                state: if w.running { SessionState::Running } else { SessionState::Review },
                archived: w.archived,
                ext: w.ext.clone().into_iter().collect(),
                ..Default::default()
            };
            let v = serde_json::to_value(t).unwrap();
            async move { if gone { Err(WireError::not_found("no such task")) } else { Ok(v) } }
        });
        let w = self.0.clone();
        s.command::<SetExt, _, _>(move |_c, _call, a| {
            let mut w = w.lock().unwrap();
            let key = a["plugin"].as_str().unwrap().to_owned();
            let now = w.ext.get(&key).cloned().unwrap_or(Value::Null);
            let r = match a.get("expect") {
                Some(e) if e["value"] != now => Err(WireError::conflict("changed meanwhile")),
                _ => {
                    w.ext.insert(key, a["value"].clone());
                    Ok(json!({}))
                }
            };
            async move { r }
        });
        let w = self.0.clone();
        s.command::<Turns, _, _>(move |_c, _call, _a| {
            let running = w.lock().unwrap().running;
            let t = wisp_runtime_api::model::Turn {
                id: "t1".into(),
                session_id: TASK.into(),
                prompt: "Add rate limiting to /login".into(),
                agent: "claude".into(),
                status: if running { TurnStatus::Running } else { TurnStatus::Done },
                text: Some("Done: key sk-ant-api03-abcdefghijklmnopqrstuvwxyz0123456789 in /Users/ada/acme/src".into()),
                ..Default::default()
            };
            let v = serde_json::to_value(vec![t]).unwrap();
            async move { Ok(v) }
        });
        s.command::<Activity, _, _>(|_c, _call, _a| async {
            // the real page's shape, so a wrong-shape read fails here
            let page: wisp_runtime_api::commands::ActivityPage = serde_json::from_value(json!({ "seq": 1, "items": [
                { "seq": 1, "t": 1, "kind": "tool", "tool": "edit", "label": "Edit /Users/ada/acme/src/limiter.ts", "output": "the whole file" }] }))
            .unwrap();
            Ok(serde_json::to_value(page).unwrap())
        });
        s.command::<List, _, _>(|_c, _call, _a| async { Ok(json!([])) });
        let w = self.0.clone();
        s.command::<FollowUp, _, _>(move |_c, _call, a| {
            w.lock().unwrap().follow_ups.push(a);
            async { Ok(json!({ "turnId": "t2" })) }
        });
        let w = self.0.clone();
        s.command::<Archive, _, _>(move |ctx, call, _a| {
            w.lock().unwrap().archived = true;
            ctx.emit(&call, &SessionChanged { id: TASK.into() });
            async { Ok(json!({})) }
        });
        let w = self.0.clone();
        s.command::<Delete, _, _>(move |ctx, call, _a| {
            w.lock().unwrap().deleted = true;
            ctx.emit(&call, &SessionDeleted { id: TASK.into() });
            async { Ok(json!({})) }
        });
        Ok(())
    }
}

struct Grid(W);
impl Plugin for Grid {
    fn manifest(&self) -> Manifest {
        Manifest::from_value(
            json!({ "wispPlugin": 1, "id": "wisp.grid-client", "version": "1.0.0-alpha.1", "api": "^1", "activation": ["onStartup"] }),
        )
        .unwrap()
    }
    fn setup(&self, s: &mut Setup) -> Result<()> {
        let w = self.0.clone();
        s.command::<GuestsCreate, _, _>(move |_c, _call, a| {
            let mut w = w.lock().unwrap();
            w.made += 1;
            let n = w.made;
            let token = format!("wgg_{n:0>43}");
            let r = if w.signed_in {
                Ok(json!({ "id": format!("abc{n}"), "task": a["task"], "hint": "0001", "createdAt": 1_000, "expiresAt": 1_000 + 86_400_000_i64,
                    "url": format!("https://studio--ada.grid.test/_guest/{token}") }))
            } else {
                Err(WireError::invalid("Sign in to wisp Grid first (Settings → Cloud): a guest reaches this task through it."))
            };
            async move { r }
        });
        let w = self.0.clone();
        s.command::<GuestsRevoke, _, _>(move |_c, _call, a| {
            w.lock().unwrap().revoked.push(a["id"].as_str().unwrap_or_default().to_owned());
            async { Ok(json!({ "ok": true })) }
        });
        let w = self.0.clone();
        s.command::<Status, _, _>(move |_c, _call, _a| {
            let on = w.lock().unwrap().signed_in;
            async move {
                Ok(json!({ "signedIn": on, "grid": "https://grid.test", "handle": "ada", "machine": "studio",
                    "computer": { "on": on, "state": "online", "label": "studio--ada", "url": "", "error": "" }, "accounts": [], "preview": "" }))
            }
        });
        Ok(())
    }
}

#[derive(Default)]
struct MemSecrets(Mutex<BTreeMap<String, String>>);
impl Secrets for MemSecrets {
    fn get(&self, key: &str) -> BoxFuture<'static, Result<Option<String>>> {
        let v = self.0.lock().unwrap().get(key).cloned();
        Box::pin(async move { Ok(v) })
    }
    fn set(&self, key: &str, value: &str) -> BoxFuture<'static, Result<()>> {
        self.0.lock().unwrap().insert(key.to_owned(), value.to_owned());
        Box::pin(async { Ok(()) })
    }
    fn delete(&self, key: &str) -> BoxFuture<'static, Result<()>> {
        self.0.lock().unwrap().remove(key);
        Box::pin(async { Ok(()) })
    }
    fn keys(&self, prefix: &str) -> BoxFuture<'static, Result<Vec<String>>> {
        let v: Vec<String> = self.0.lock().unwrap().keys().filter(|k| k.starts_with(prefix)).cloned().collect();
        Box::pin(async move { Ok(v) })
    }
}

async fn kernel(w: &W, secrets: &Arc<MemSecrets>) -> Kernel {
    kernel_at(w, secrets, &FakeClock::at(5_000)).await
}

async fn kernel_at(w: &W, secrets: &Arc<MemSecrets>, clock: &FakeClock) -> Kernel {
    let s: wisp_kernel::services::SecretsService = secrets.clone();
    TestApp::new().clock(clock).with(Runtime(w.clone())).with(Grid(w.clone())).with(wisp_share::SharePlugin).service(s).start().await
}

async fn get(k: &Kernel, path: &str) -> Response {
    let req = Request { method: "GET".into(), path: path.into(), ..Request::default() };
    k.serve(Caller::set("public"), req).await.unwrap()
}

async fn post(k: &Kernel, path: &str, body: Value) -> (u16, Value) {
    let req = Request { method: "POST".into(), path: path.into(), body: body.to_string().into_bytes(), ..Request::default() };
    match k.serve(Caller::set("public"), req).await.unwrap() {
        Response::Json { status, body } => (status, body),
        other => panic!("{other:?}"),
    }
}

fn status(r: &Response) -> u16 {
    match r {
        Response::Json { status, .. } | Response::Bytes { status, .. } | Response::Text { status, .. } => *status,
        Response::Stream { .. } => 200,
        other => panic!("{other:?}"),
    }
}

/// The first `view` frame of a guest's stream.
async fn first_view(k: &Kernel, path: &str) -> Value {
    let Response::Stream { mut body, .. } = get(k, path).await else { panic!("not a stream") };
    let chunk = tokio::time::timeout(std::time::Duration::from_secs(5), body.recv()).await.unwrap().unwrap();
    let text = String::from_utf8(chunk).unwrap();
    let data = text.lines().find_map(|l| l.strip_prefix("data: ")).unwrap();
    assert!(text.starts_with("event: view"), "{text}");
    serde_json::from_str(data).unwrap()
}

fn slot(w: &W) -> Value {
    w.lock().unwrap().ext.get("wisp.share.guest").cloned().unwrap_or(Value::Null)
}

async fn shared(k: &Kernel) -> (String, String) {
    let made = k.call(Caller::user(), "share.guest", json!({ "session": TASK })).await.unwrap();
    let url = made["url"].as_str().unwrap().to_owned();
    let path = url.split_once(".test").unwrap().1.to_owned();
    (url, path)
}

#[tokio::test]
async fn sharing_needs_the_switch_and_the_grid() {
    let w = W::default();
    let k = kernel(&w, &Arc::default()).await;
    let e = k.call(Caller::user(), "share.guest", json!({ "session": TASK })).await.unwrap_err();
    assert!(e.message.contains("Settings → General"), "{}", e.message);
    let of = k.call(Caller::user(), "share.guestOf", json!({ "session": TASK })).await.unwrap();
    assert!(of["needs"].as_str().unwrap().contains("Settings → General"));
    k.set_setting("share.guestLinks", Some(json!(true))).unwrap();
    let of = k.call(Caller::user(), "share.guestOf", json!({ "session": TASK })).await.unwrap();
    assert!(of["needs"].as_str().unwrap().contains("Sign in to wisp Grid"), "{of}");
    let e = k.call(Caller::user(), "share.guest", json!({ "session": TASK })).await.unwrap_err();
    assert!(e.message.contains("Sign in to wisp Grid"), "{}", e.message);
    assert_eq!(slot(&w), Value::Null, "nothing kept");
}

#[tokio::test]
async fn a_guest_watches_redacted_and_their_message_waits_while_a_turn_runs() {
    let w = W::default();
    w.lock().unwrap().signed_in = true;
    w.lock().unwrap().running = true;
    let secrets = Arc::new(MemSecrets::default());
    let k = kernel(&w, &secrets).await;
    k.set_setting("share.guestLinks", Some(json!(true))).unwrap();
    let (url, path) = shared(&k).await;
    // the URL is in secrets.json, never on the task
    assert!(!slot(&w).to_string().contains(url.rsplit('/').next().unwrap()), "{}", slot(&w));
    assert!(secrets.0.lock().unwrap().values().any(|v| v.contains(&url)));
    let of = k.call(Caller::user(), "share.guestOf", json!({ "session": TASK })).await.unwrap();
    assert_eq!(of["link"]["url"], url.as_str());

    // the page, then the view: redacted, one line per step, no tool output
    let page = get(&k, &path).await;
    assert_eq!(status(&page), 200);
    let Response::Bytes { headers, body, .. } = page else { panic!() };
    assert!(headers.iter().any(|(k, v)| k == "content-security-policy" && v.contains("frame-ancestors 'none'")));
    assert!(String::from_utf8(body).unwrap().contains("Add rate limiting to /login"));
    assert!(slot(&w)["link"]["openedAt"].is_number(), "the first open is kept");
    let v = first_view(&k, &format!("{path}/events")).await;
    let all = v.to_string();
    assert_eq!(v["running"], true);
    assert_eq!(v["owner"], "ada");
    assert!(!all.contains("sk-ant") && !all.contains("/Users/ada") && !all.contains("the whole file"), "{all}");
    assert_eq!(v["turns"][0]["steps"], json!(["Edit <project>/src/limiter.ts"]));

    // a message while the turn runs: a waiting Request, nothing runs
    let (st, body) = post(&k, &format!("{path}/send"), json!({ "text": "also log the client IP" })).await;
    assert_eq!(st, 200, "{body}");
    assert_eq!(body["request"]["state"], "waiting");
    assert!(w.lock().unwrap().follow_ups.is_empty(), "a guest's message runs nothing");
    assert_eq!(post(&k, &format!("{path}/send"), json!({ "text": "  " })).await.0, 400);
    let id = body["request"]["id"].as_str().unwrap().to_owned();
    let v = first_view(&k, &format!("{path}/events")).await;
    assert_eq!(v["requests"][0]["state"], "waiting");

    // the owner sends it: the owner's follow-up, queued behind the running turn, once
    k.call(Caller::user(), "share.requestSend", json!({ "session": TASK, "id": id })).await.unwrap();
    let f = w.lock().unwrap().follow_ups.clone();
    assert_eq!(f.len(), 1);
    assert_eq!((f[0]["text"].as_str(), f[0]["queue"].as_bool()), (Some("Guest: also log the client IP"), Some(true)));
    assert!(k.call(Caller::user(), "share.requestSend", json!({ "session": TASK, "id": id })).await.is_err(), "decided once");
    assert_eq!(w.lock().unwrap().follow_ups.len(), 1);

    // dismiss: nothing runs
    let (_, b) = post(&k, &format!("{path}/send"), json!({ "text": "and per account?" })).await;
    let id2 = b["request"]["id"].as_str().unwrap();
    k.call(Caller::user(), "share.requestDismiss", json!({ "session": TASK, "id": id2 })).await.unwrap();
    assert_eq!(w.lock().unwrap().follow_ups.len(), 1);
    assert_eq!(slot(&w)["requests"][1]["state"], "dismissed");

    // ten a minute per link
    let mut last = 0;
    for _ in 0..10 {
        last = post(&k, &format!("{path}/send"), json!({ "text": "spam" })).await.0;
    }
    assert_eq!(last, 429);
}

#[tokio::test]
async fn stop_sharing_and_a_new_link_end_the_old_one_at_once() {
    let w = W::default();
    w.lock().unwrap().signed_in = true;
    let clock = FakeClock::at(5_000);
    let k = kernel_at(&w, &Arc::default(), &clock).await;
    k.set_setting("share.guestLinks", Some(json!(true))).unwrap();
    let (_, first) = shared(&k).await;
    let Response::Stream { mut body, .. } = get(&k, &format!("{first}/events")).await else { panic!() };
    body.recv().await.unwrap();
    // a new link: the old one 404s, and its open stream hears it ended
    let (_, second) = shared(&k).await;
    assert_eq!(status(&get(&k, &first).await), 404);
    // the stream waits out its 150 ms burst on the kernel's clock
    let next = loop {
        clock.advance(200);
        if let Ok(got) = tokio::time::timeout(std::time::Duration::from_millis(50), body.recv()).await {
            break got.unwrap();
        }
    };
    assert!(String::from_utf8(next).unwrap().starts_with("event: ended"));
    assert_eq!(slot(&w)["link"]["id"], "abc2");
    assert_eq!(status(&get(&k, &second).await), 200);
    // Stop sharing: revoked at the grid, 404 here, a second Stop refused
    k.call(Caller::user(), "share.guestStop", json!({ "session": TASK })).await.unwrap();
    assert_eq!(status(&get(&k, &second).await), 404);
    assert_eq!(post(&k, &format!("{second}/send"), json!({ "text": "hi" })).await.0, 404);
    assert!(w.lock().unwrap().revoked.contains(&"abc2".to_owned()));
    assert_eq!(slot(&w)["link"]["ended"], "stopped");
    assert!(k.call(Caller::user(), "share.guestStop", json!({ "session": TASK })).await.is_err());
    // a token never made, or with the switch off, is the same 404
    assert_eq!(status(&get(&k, &format!("/_guest/wgg_{}", "A".repeat(43))).await), 404);
}

#[tokio::test]
async fn archiving_ends_the_link_and_waiting_requests_stay() {
    let w = W::default();
    w.lock().unwrap().signed_in = true;
    let k = kernel(&w, &Arc::default()).await;
    k.set_setting("share.guestLinks", Some(json!(true))).unwrap();
    let (_, path) = shared(&k).await;
    post(&k, &format!("{path}/send"), json!({ "text": "keep me" })).await;
    k.call(Caller::user(), "runtime.archive", json!({ "id": TASK })).await.unwrap();
    // refused at once (the task is archived), and the link ended once the change is heard
    assert_eq!(status(&get(&k, &path).await), 404);
    for _ in 0..100 {
        if slot(&w)["link"]["ended"] == "archived" {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    assert_eq!(slot(&w)["link"]["ended"], "archived");
    assert_eq!(slot(&w)["requests"][0]["state"], "waiting", "ending the link dismisses nothing");
    assert!(w.lock().unwrap().revoked.contains(&"abc1".to_owned()));
    let e = k.call(Caller::user(), "share.guest", json!({ "session": TASK })).await.unwrap_err();
    assert!(e.message.contains("archived"), "{}", e.message);
}

#[tokio::test]
async fn the_switch_off_closes_every_door() {
    let w = W::default();
    w.lock().unwrap().signed_in = true;
    let k = kernel(&w, &Arc::default()).await;
    k.set_setting("share.guestLinks", Some(json!(true))).unwrap();
    let (_, path) = shared(&k).await;
    k.set_setting("share.guestLinks", Some(json!(false))).unwrap();
    assert_eq!(status(&get(&k, &path).await), 404);
    assert_eq!(status(&get(&k, &format!("{path}/events")).await), 404);
    assert_eq!(post(&k, &format!("{path}/send"), json!({ "text": "hi" })).await.0, 404);
}

#[tokio::test]
async fn a_link_past_its_day_opens_nothing() {
    let w = W::default();
    w.lock().unwrap().signed_in = true;
    let clock = FakeClock::at(5_000);
    let k = kernel_at(&w, &Arc::default(), &clock).await;
    k.set_setting("share.guestLinks", Some(json!(true))).unwrap();
    let (_, path) = shared(&k).await;
    assert_eq!(status(&get(&k, &path).await), 200);
    // the grid said it ends at 1 000 + 24 h
    clock.jump(86_400_000 - 4_000);
    assert_eq!(status(&get(&k, &path).await), 404);
    assert_eq!(post(&k, &format!("{path}/send"), json!({ "text": "late" })).await.0, 404);
    let of = k.call(Caller::user(), "share.guestOf", json!({ "session": TASK })).await.unwrap();
    assert!(of["link"].is_null(), "{of}");
}

#[tokio::test]
async fn deleting_the_task_ends_the_link_and_forgets_its_url() {
    let w = W::default();
    w.lock().unwrap().signed_in = true;
    let secrets = Arc::new(MemSecrets::default());
    let k = kernel(&w, &secrets).await;
    k.set_setting("share.guestLinks", Some(json!(true))).unwrap();
    let (_, path) = shared(&k).await;
    k.call(Caller::user(), "runtime.delete", json!({ "id": TASK })).await.unwrap();
    assert_eq!(status(&get(&k, &path).await), 404);
    for _ in 0..100 {
        if secrets.0.lock().unwrap().is_empty() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    assert_eq!(secrets.0.lock().unwrap().len(), 0, "the URL is forgotten");
    assert!(w.lock().unwrap().revoked.contains(&"abc1".to_owned()), "revoked at the grid");
}
