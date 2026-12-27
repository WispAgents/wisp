//! ADR-0278 through wisp.pad's manifest: lines are written and read back, run as tasks once, follow their pull request,
//! and an agent only ever suggests.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use wisp_kernel::{Caller, Kernel, Manifest, Plugin, Result, Setup, WireError};
use wisp_pad::PadPlugin;
use wisp_runtime_api::commands as r;
use wisp_runtime_api::events::SessionDeleted;
use wisp_runtime_api::model::{Session, Summary};
use wisp_store::{Location, Store, SystemClock};
use wisp_testkit::{FakeClock, TestApp};

/// wisp.runtime as far as the Pad asks it.
#[derive(Clone, Default)]
struct Runtime {
    made: Arc<Mutex<Vec<r::StartArgs>>>,
    sent: Arc<Mutex<Vec<r::FollowUpArgs>>>,
    asked: Arc<Mutex<Vec<r::QuickArgs>>>,
    /// what the next quick run answers
    says: Arc<Mutex<String>>,
    down: Arc<Mutex<bool>>,
}

impl Plugin for Runtime {
    fn manifest(&self) -> Manifest {
        Manifest::from_value(json!({ "wispPlugin": 1, "id": "wisp.runtime", "version": "1.0.0-alpha.1", "api": "^1" })).unwrap()
    }
    fn setup(&self, s: &mut Setup) -> Result<()> {
        s.command::<r::Get, _, _>(|_, _, a: r::IdArgs| async move {
            let mut s = Session { id: a.id, title: "Login".into(), cwd: "/trees/x".into(), ..Default::default() };
            s.ext.insert("wisp.worktrees".into(), json!({ "root": "/code/app" }));
            Ok(s)
        });
        s.command::<r::List, _, _>(|_, _, _: r::ListArgs| async move {
            let one = |id: &str, title: &str, at: i64, pr: Value| {
                let mut t = Summary { id: id.into(), title: title.into(), cwd: "/code/app".into(), updated_at: at, ..Default::default() };
                t.fields.insert("pr".into(), pr);
                t
            };
            let far = Summary { id: "far".into(), cwd: "/code/other".into(), ..Default::default() };
            Ok(vec![one("t1", "Login", 9, Value::Null), one("t2", "Gifs", 8, json!({ "number": 7, "state": "MERGED" })), far])
        });
        let me = self.clone();
        s.command::<r::Create, _, _>(move |_, _, a: r::StartArgs| {
            let me = me.clone();
            async move {
                if *me.down.lock().unwrap() {
                    return Err(WireError::conflict("No agent is signed in."));
                }
                let id = a.id.clone().unwrap();
                me.made.lock().unwrap().push(a);
                Ok(r::Created { id, turn_id: None })
            }
        });
        let me = self.clone();
        s.command::<r::FollowUp, _, _>(move |_, _, a: r::FollowUpArgs| {
            me.sent.lock().unwrap().push(a);
            async move { Ok(r::FollowedUp { turn_id: None, queued: None, interrupts: false, joins: false }) }
        });
        let me = self.clone();
        s.command::<r::Quick, _, _>(move |_, _, a: r::QuickArgs| {
            let text = me.says.lock().unwrap().clone();
            let json = a.json.then(|| serde_json::from_str(&text).ok()).flatten();
            me.asked.lock().unwrap().push(a);
            async move { Ok(r::QuickResult { text, json, agent: "claude".into(), model: String::new(), cost_usd: None, activity: Vec::new() }) }
        });
        Ok(())
    }
}

/// Says what other plugins would.
struct Says;

impl Plugin for Says {
    fn manifest(&self) -> Manifest {
        Manifest::from_value(json!({ "wispPlugin": 1, "id": "test.says", "version": "1.0.0", "api": "^1", "activation": ["onStartup"] }))
            .unwrap()
    }
    fn setup(&self, _: &mut Setup) -> Result<()> {
        Ok(())
    }
}

async fn start() -> (Kernel, Runtime) {
    let (k, rt, _) = timed().await;
    (k, rt)
}

async fn timed() -> (Kernel, Runtime, FakeClock) {
    let (rt, clock) = (Runtime::default(), FakeClock::at(1_000));
    let store = Store::open(Location::Memory, Arc::new(SystemClock)).unwrap();
    let k = TestApp::new().clock(&clock).service(store).with(PadPlugin).with(rt.clone()).with(Says).start().await;
    k.set_setting("pad.listen", Some(json!(true))).unwrap();
    (k, rt, clock)
}

async fn call(k: &Kernel, cmd: &str, args: Value) -> std::result::Result<Value, WireError> {
    k.call(Caller::user(), cmd, args).await
}

fn line(id: &str, ord: f64, text: &str) -> Value {
    json!({ "id": id, "project": "/code/app", "ord": ord, "text": text })
}

async fn put(k: &Kernel, lines: Vec<Value>) {
    call(k, "pad.put", json!({ "lines": lines })).await.unwrap();
}

async fn lines(k: &Kernel) -> Vec<Value> {
    call(k, "pad.list", json!({ "project": "/code/app" })).await.unwrap().as_array().unwrap().clone()
}

#[tokio::test]
async fn lines_are_kept_in_their_order_and_a_client_never_says_which_task_one_runs_as() {
    let (k, _) = start().await;
    put(&k, vec![line("b", 2.0, "Second"), line("a", 1.0, "First")]).await;
    let mut mine = line("a", 3.0, "First, now last");
    (mine["task"], mine["from"]) = (json!("stolen"), json!({ "task": "x", "title": "x" }));
    put(&k, vec![mine]).await;
    let all = lines(&k).await;
    assert_eq!((all[0]["id"].as_str(), all[1]["text"].as_str()), (Some("b"), Some("First, now last")));
    assert!(all[1].get("task").is_none() && all[1].get("from").is_none());
    call(&k, "pad.put", json!({ "remove": ["b"] })).await.unwrap();
    assert_eq!(lines(&k).await.len(), 1);
    for bad in [line("a b", 1.0, "x"), line("c", 1.0, &"x".repeat(20_001))] {
        assert!(call(&k, "pad.put", json!({ "lines": [line("ok", 1.0, "ok"), bad] })).await.is_err());
    }
    assert_eq!(lines(&k).await.len(), 1, "all or nothing");
}

#[tokio::test]
async fn a_line_runs_once_and_its_parts_run_for_it() {
    let (k, rt) = start().await;
    let part = |id: &str, ord: f64, text: &str| {
        let mut l = line(id, ord, text);
        l["depth"] = json!(1);
        l
    };
    put(&k, vec![line("a", 1.0, "Ship mail"), part("b", 2.0, "Template"), part("c", 3.0, "Sending"), line("d", 4.0, "Gif")]).await;
    let ran = call(&k, "pad.run", json!({ "ids": ["a", "b"], "pick": { "agent": "claude", "mode": "plan" } })).await.unwrap();
    assert_eq!(ran.as_array().unwrap().iter().map(|r| r["line"].as_str().unwrap()).collect::<Vec<_>>(), ["b", "c"]);
    {
        let made = rt.made.lock().unwrap();
        assert!(made[0].prompt.starts_with("Template") && made[0].prompt.contains("one part of: Ship mail"));
        assert_eq!((made[0].cwd.as_deref(), made[0].mode.map(wisp_runtime_api::Mode::rank)), (Some("/code/app"), Some(0)));
        assert_eq!(made[0].id.as_ref().unwrap().0.len(), 32);
    }
    assert!(call(&k, "pad.run", json!({ "ids": ["a"] })).await.is_err(), "they run already");
    // it can't start: it's to do again
    *rt.down.lock().unwrap() = true;
    assert!(call(&k, "pad.run", json!({ "ids": ["d"] })).await.unwrap_err().message.contains("signed in"));
    assert!(lines(&k).await[3].get("task").is_none());
    *rt.down.lock().unwrap() = false;
    let (one, two) = tokio::join!(call(&k, "pad.run", json!({ "ids": ["d"] })), call(&k, "pad.run", json!({ "ids": ["d"] })));
    let started = [one, two].into_iter().filter_map(std::result::Result::ok).map(|v| v.as_array().unwrap().len()).sum::<usize>();
    assert_eq!((started, rt.made.lock().unwrap().len()), (1, 3), "pressed twice, one task");
    // removed and put back, it still runs as that task
    let task = lines(&k).await[3]["task"].clone();
    call(&k, "pad.put", json!({ "remove": ["d"] })).await.unwrap();
    put(&k, vec![line("d", 4.0, "Gif")]).await;
    assert_eq!(lines(&k).await[3]["task"], task);
    assert!(call(&k, "pad.run", json!({ "ids": ["d"] })).await.is_err(), "not twice");
}

#[tokio::test]
async fn together_is_one_task_and_a_line_can_go_to_one_you_have() {
    let (k, rt) = start().await;
    put(&k, vec![line("a", 1.0, "One"), line("b", 2.0, "- Two"), line("c", 3.0, "Three")]).await;
    let ran = call(&k, "pad.run", json!({ "ids": ["a", "b"], "together": true })).await.unwrap();
    assert_eq!(ran[0]["task"], ran[1]["task"]);
    assert!(rt.made.lock().unwrap()[0].prompt.contains("- One\n- Two"));
    call(&k, "pad.send", json!({ "id": "c", "to": "t1" })).await.unwrap();
    assert_eq!(rt.sent.lock().unwrap()[0].queue, Some(true));
    assert_eq!(lines(&k).await[2]["task"], "t1");
}

#[tokio::test]
async fn a_merge_finishes_the_line_and_a_deleted_task_gives_it_back() {
    let (k, _) = start().await;
    put(&k, vec![line("a", 1.0, "One"), line("b", 2.0, "Two")]).await;
    let ran = call(&k, "pad.run", json!({ "ids": ["a", "b"] })).await.unwrap();
    let (one, two) = (ran[0]["task"].as_str().unwrap().to_owned(), ran[1]["task"].as_str().unwrap().to_owned());
    let ctx = k.ctx("test.says").unwrap();
    let pr = |state: &str| wisp_ship_api::PrRef { repo: "o/r".into(), number: 7, url: "u".into(), state: state.into() };
    let merged = |task: &str, prs| wisp_ship_api::PrMerged { session: task.into(), prs, sync: wisp_ship_api::Synced::default() };
    ctx.emit(&ctx.root_call(), &merged(&two, vec![pr("MERGED"), pr("OPEN")]));
    ctx.emit(&ctx.root_call(), &merged(&one, vec![pr("MERGED")]));
    until(&k, |l| l[0]["done"]["pr"] == 7).await;
    assert!(lines(&k).await[1].get("done").is_none(), "one of its two is still open");
    for id in [&one, &two] {
        ctx.emit(&ctx.root_call(), &SessionDeleted { id: id.as_str().into() });
    }
    until(&k, |l| l[0].get("task").is_none() && l[1].get("task").is_none()).await;
    assert_eq!(lines(&k).await[0]["done"]["by"], "task");
}

/// Events are heard after the call that made them. The bound only turns a lost one into a failure, not a hang.
async fn until(k: &Kernel, is: impl Fn(&[Value]) -> bool) {
    for _ in 0..500 {
        if is(&lines(k).await) {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    panic!("{:?}", lines(k).await);
}

#[tokio::test]
async fn an_agent_is_asked_in_the_project_and_changes_nothing() {
    let (k, rt) = start().await;
    put(&k, vec![line("a", 1.0, "One"), line("b", 2.0, "one"), line("c", 3.0, "Gif too big"), line("d", 4.0, "Log in fails")]).await;
    let ask = |what: &str| json!({ "project": "/code/app", "text": "Mail", "what": what });
    *rt.says.lock().unwrap() = json!({ "parts": ["Write it", "Send it"] }).to_string();
    assert_eq!(call(&k, "pad.ask", ask("split")).await.unwrap()["parts"], json!(["Write it", "Send it"]));
    assert!(call(&k, "pad.ask", ask("clear")).await.is_err(), "not the shape it was asked for");
    assert_eq!(rt.asked.lock().unwrap()[0].cwd, "/code/app");
    *rt.says.lock().unwrap() =
        json!({ "lines": [{ "n": 1, "goes": "new" }, { "n": 2, "goes": "merged", "of": "T2" }, { "n": 3, "goes": "task", "of": "T1" }] })
            .to_string();
    let got = call(&k, "pad.sort", json!({ "ids": ["b", "c", "d"] })).await.unwrap();
    assert_eq!((got[0]["goes"].as_str(), got[0]["line"].as_str()), (Some("same"), Some("a")), "the same words, whatever the agent says");
    assert_eq!((got[1]["pr"].as_i64(), got[2]["task"].as_str()), (Some(7), Some("t1")));
    assert!(!rt.asked.lock().unwrap().last().unwrap().prompt.contains("far"));
    assert!(lines(&k).await.iter().all(|l| l.get("task").is_none()));
}

#[tokio::test]
async fn an_agent_suggests_for_its_own_task_and_you_keep_it() {
    let (k, _) = start().await;
    put(&k, vec![line("a", 1.0, "Fix the **login**")]).await;
    let agent = Caller::agent("t1", false);
    let args = json!({ "task": "someone-else", "texts": ["Fix the login", "Add a test for tokens"] });
    let got = k.call(agent.clone(), "pad.suggest", args).await.unwrap();
    assert_eq!((got.as_array().unwrap().len(), &got[0]["from"]["task"], &got[0]["project"]), (1, &json!("t1"), &json!("/code/app")));
    for (cmd, args) in [("pad.put", json!({ "remove": ["a"] })), ("pad.run", json!({ "ids": ["a"] }))] {
        assert!(k.call(agent.clone(), cmd, args).await.is_err(), "{cmd}");
    }
    let id = got[0]["id"].as_str().unwrap();
    assert!(call(&k, "pad.run", json!({ "ids": [id] })).await.is_err(), "it isn't yours yet");
    let mut kept = got[0].clone();
    kept.as_object_mut().unwrap().remove("from");
    put(&k, vec![kept]).await;
    call(&k, "pad.run", json!({ "ids": [id] })).await.unwrap();
}

#[tokio::test]
async fn a_line_without_a_place_goes_last() {
    let (k, _) = start().await;
    put(&k, vec![line("a", 5.0, "first")]).await;
    put(&k, vec![json!({ "project": "/code/app", "text": "second" }), json!({ "project": "/code/app", "text": "third" })]).await;
    let mut all = lines(&k).await;
    all.sort_by(|a, b| a["ord"].as_f64().unwrap().total_cmp(&b["ord"].as_f64().unwrap()));
    assert_eq!(all.iter().map(|l| l["text"].as_str().unwrap()).collect::<Vec<_>>(), ["first", "second", "third"]);
    assert!(all.iter().all(|l| !l["id"].as_str().unwrap().is_empty()));
}

fn said(at: i64, who: &str, text: &str) -> Value {
    json!({ "at": at * 1000, "to": at * 1000 + 900, "who": who, "text": text })
}

fn reads(rt: &Runtime, title: &str) {
    *rt.says.lock().unwrap() =
        json!({ "title": title, "about": "Ships Thursday.", "todo": [{ "text": "Retry the webhook", "n": 2 }] }).to_string();
}

#[tokio::test]
async fn a_meeting_is_listened_to_read_and_its_words_go_along() {
    let (k, rt) = start().await;
    put(&k, vec![line("a", 1.0, "First")]).await;
    let new = json!({ "id": "m", "project": "/code/app", "hears": "meeting" });
    call(&k, "pad.listen", new.clone()).await.unwrap();
    assert!(call(&k, "pad.listen", new).await.is_err(), "one note, once");
    assert_eq!((lines(&k).await[0]["id"].as_str(), lines(&k).await[0]["heard"]["stage"].as_str()), (Some("m"), Some("listening")));
    let hear = |said: Vec<Value>, ms: i64| json!({ "id": "m", "said": said, "ms": ms });
    call(&k, "pad.hear", hear(vec![said(5, "them", "it fails when the webhook is late"), said(1, "you", "hello")], 5_000)).await.unwrap();
    call(&k, "pad.hear", hear(vec![said(5, "you", "it fails when the webhook is late"), said(9, "you", "  ")], 9_000)).await.unwrap();
    reads(&rt, "Checkout");
    assert_eq!(call(&k, "pad.heard", json!({ "id": "m" })).await.unwrap()["ok"], true);
    until(&k, |l| l[0]["heard"]["stage"] == "ready").await;
    let note = lines(&k).await[0].clone();
    assert_eq!((note["text"].as_str(), note["heard"]["ms"].as_i64()), (Some("Checkout"), Some(9_000)));
    assert_eq!(note["heard"]["todo"][0], json!({ "text": "Retry the webhook", "who": "them", "at": 5000 }));
    let all = call(&k, "pad.said", json!({ "id": "m" })).await.unwrap();
    assert_eq!(all.as_array().unwrap().len(), 2, "heard through the speakers too, said once: {all}");
    // a client takes one, renames it, and can change nothing else
    let mut mine = note.clone();
    (mine["text"], mine["heard"]["about"], mine["heard"]["todo"][0]["taken"]) = (json!("Ours"), json!("lies"), json!(true));
    let mut kept = line("k", 0.0, "Retry the webhook");
    kept["depth"] = json!(1);
    put(&k, vec![mine, kept]).await;
    let note = lines(&k).await[0].clone();
    assert_eq!((note["heard"]["about"].as_str(), note["heard"]["todo"][0]["taken"].as_bool()), (Some("Ships Thursday."), Some(true)));
    // run: its part, which knows where it was said. Whole: a task with all of it
    let ran = call(&k, "pad.run", json!({ "ids": ["m"] })).await.unwrap();
    assert_eq!((ran[0]["line"].as_str(), ran.as_array().unwrap().len()), (Some("k"), 1));
    call(&k, "pad.send", json!({ "id": "m", "to": "t1" })).await.unwrap();
    call(&k, "pad.ask", json!({ "project": "/code/app", "text": "", "what": "message", "note": "m" })).await.unwrap();
    call(&k, "pad.run", json!({ "ids": ["m"], "whole": true, "pick": { "mode": "plan" } })).await.unwrap();
    assert!(rt.made.lock().unwrap()[0].prompt.contains("a meeting: Ours\nShips Thursday."));
    for text in [&rt.sent.lock().unwrap()[0].text, &rt.asked.lock().unwrap()[1].prompt, &rt.made.lock().unwrap()[1].prompt] {
        assert!(text.contains("Ours") && text.contains("[0:05] Them: it fails when the webhook is late"), "{text}");
    }
    // read again: the name you gave it and what you took stay
    call(&k, "pad.heard", json!({ "id": "m" })).await.unwrap();
    until(&k, |l| l[0]["heard"]["stage"] == "ready").await;
    assert_eq!(
        (lines(&k).await[0]["text"].as_str(), lines(&k).await[0]["heard"]["todo"][0]["taken"].as_bool()),
        (Some("Ours"), Some(true))
    );
    // deleted, its words are gone; put back, they're back
    let whole = lines(&k).await[0].clone();
    call(&k, "pad.put", json!({ "remove": ["m"] })).await.unwrap();
    assert!(call(&k, "pad.said", json!({ "id": "m" })).await.is_err());
    assert!(call(&k, "pad.hear", hear(vec![], 10_000)).await.is_err());
    put(&k, vec![whole.clone()]).await;
    assert_eq!(lines(&k).await[0]["heard"], whole["heard"]);
    assert_eq!(call(&k, "pad.said", json!({ "id": "m" })).await.unwrap(), all);
}

#[tokio::test]
async fn a_note_with_nothing_said_goes_and_one_that_cant_be_read_keeps_its_words() {
    let (k, rt) = start().await;
    for id in ["a", "b"] {
        call(&k, "pad.listen", json!({ "id": id, "project": "/code/app", "hears": "voice" })).await.unwrap();
    }
    assert_eq!(call(&k, "pad.heard", json!({ "id": "a" })).await.unwrap()["ok"], false);
    assert_eq!(lines(&k).await.len(), 1);
    call(&k, "pad.hear", json!({ "id": "b", "said": [said(1, "you", "fix the login")], "ms": 2000 })).await.unwrap();
    "no json".clone_into(&mut rt.says.lock().unwrap());
    call(&k, "pad.heard", json!({ "id": "b" })).await.unwrap();
    until(&k, |l| l[0]["heard"]["stage"] == "unread").await;
    assert!(lines(&k).await[0]["heard"]["why"].as_str().unwrap().contains("shape"));
    assert!(call(&k, "pad.run", json!({ "ids": ["b"] })).await.is_err(), "there's nothing to run in it");
    reads(&rt, "Login");
    call(&k, "pad.heard", json!({ "id": "b" })).await.unwrap();
    until(&k, |l| l[0]["text"] == "Login").await;
    // a line a client made up isn't a note
    let mut fake = line("f", 9.0, "x");
    fake["heard"] = json!({ "hears": "voice", "stage": "ready" });
    put(&k, vec![fake]).await;
    assert!(lines(&k).await[1].get("heard").is_none());
    k.set_setting("pad.listen", Some(json!(false))).unwrap();
    assert!(call(&k, "pad.listen", json!({ "id": "c", "hears": "voice" })).await.unwrap_err().message.contains("Settings"));
}

#[tokio::test]
async fn a_note_whose_app_went_away_is_ended_and_goes_on_when_it_comes_back() {
    let (k, rt, clock) = timed().await;
    reads(&rt, "Login");
    call(&k, "pad.listen", json!({ "id": "a", "project": "/code/app", "hears": "voice" })).await.unwrap();
    call(&k, "pad.hear", json!({ "id": "a", "said": [said(1, "you", "fix the login")], "ms": 2000 })).await.unwrap();
    for _ in 0..4 {
        for _ in 0..500 {
            if clock.sleepers() > 0 {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(2)).await;
        }
        assert_eq!(lines(&k).await[0]["heard"]["stage"], "listening");
        clock.advance(30_000);
    }
    until(&k, |l| l[0]["heard"]["stage"] == "ready").await;
    call(&k, "pad.hear", json!({ "id": "a", "said": [said(200, "you", "and the logout")], "ms": 200_000 })).await.unwrap();
    assert_eq!(lines(&k).await[0]["heard"]["stage"], "listening");
    call(&k, "pad.heard", json!({ "id": "a" })).await.unwrap();
    until(&k, |l| l[0]["heard"]["stage"] == "ready").await;
    assert_eq!(call(&k, "pad.said", json!({ "id": "a" })).await.unwrap().as_array().unwrap().len(), 2);
}
