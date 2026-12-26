//! Edit from here (ADR-0256): the same task goes back to just before a message of yours. What left is kept and counted,
//! comes back until the next message, and the agent goes on from what stayed: on a cut copy of its conversation, or told.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

mod common;

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use common::{Fake, Recording, Rig, rig_on, run_of, until};
use serde_json::{Value, json};
use wisp_kernel::BoxFuture;
use wisp_runtime::{Emitted, Recorder};
use wisp_runtime_api::SessionId;
use wisp_runtime_api::commands::{FollowUpArgs, RewindArgs, RewindHow, RewindPreviewArgs, StartArgs, UnpackArgs};
use wisp_runtime_api::harness::HarnessRun;
use wisp_runtime_api::model::{Attachment, Session, SessionState, Turn, TurnStatus};
use wisp_runtime_api::points::{GoingBack, RunPart};

/// Stands in for git: a checkpoint per turn, what going back to one loses, and where it was told to go.
#[derive(Default)]
struct Folder {
    n: AtomicU32,
    went: Mutex<Vec<String>>,
    loses: Mutex<Option<Result<GoingBack, String>>>,
    fails: Mutex<bool>,
}

impl RunPart for Folder {
    fn id(&self) -> &'static str {
        "wisp.git"
    }
    fn before_turn(&self, _s: &Session) -> BoxFuture<'static, Option<(String, Value)>> {
        let n = self.n.fetch_add(1, Ordering::SeqCst);
        Box::pin(async move { Some(("wisp.git".to_owned(), json!({ "checkpoint": { "to": format!("snap-{n}"), "head": "h" } }))) })
    }
    fn going_back(&self, _s: &Session, _kept: &Value) -> BoxFuture<'static, Option<Result<GoingBack, String>>> {
        let l = self.loses.lock().unwrap().clone().unwrap_or_else(|| Ok(GoingBack { files: vec!["a.txt".into()], commits: 1 }));
        Box::pin(async move { Some(l) })
    }
    fn go_back(&self, _s: &Session, kept: &Value) -> BoxFuture<'static, Result<(), String>> {
        let to = kept["checkpoint"]["to"].as_str().unwrap().to_owned();
        self.went.lock().unwrap().push(to);
        let fails = *self.fails.lock().unwrap();
        Box::pin(async move { if fails { Err("disk full".into()) } else { Ok(()) } })
    }
}

type Runs = Arc<Mutex<Vec<HarnessRun>>>;

struct T {
    r: Rig,
    runs: Runs,
    folder: Arc<Folder>,
    id: SessionId,
}

fn host(folder: &Arc<Folder>) -> Recorder {
    let settings = [("runtime.rewind".to_owned(), json!(true))].into_iter().collect();
    Recorder { parts: vec![folder.clone()], settings, ..Recorder::default() }
}

async fn done(r: &Rig, id: &str, n: usize) -> Vec<Turn> {
    until("its turns", || async {
        let t = r.rt.turns(id, None, None).await.unwrap();
        t.len() == n && t.iter().all(|t| t.status == TurnStatus::Done)
    })
    .await;
    r.rt.turns(id, None, None).await.unwrap()
}

async fn say(t: &T, text: &str) {
    let a = FollowUpArgs { id: t.id.clone(), text: text.into(), ..FollowUpArgs::default() };
    t.r.rt.follow_up(a).await.unwrap();
}

/// A task with `asks` done, in a worktree of its own.
async fn task(h: Arc<dyn wisp_runtime_api::Harness>, asks: &[&str]) -> T {
    let folder = Arc::new(Folder::default());
    let (h, runs) = Recording::of(h);
    let r = rig_on(host(&folder), vec![h]).await;
    let cwd = common::tmp();
    let id = r.rt.create(StartArgs { prompt: asks[0].into(), cwd: Some(cwd.clone()), ..StartArgs::default() }).await.unwrap().id;
    let t = T { r, runs, folder, id };
    done(&t.r, t.id.as_str(), 1).await;
    t.r.rt.set_ext(t.id.as_str(), "wisp.worktrees", json!({ "path": cwd }), None).await.unwrap();
    for (i, a) in asks.iter().enumerate().skip(1) {
        say(&t, a).await;
        done(&t.r, t.id.as_str(), i + 1).await;
    }
    t
}

async fn back(t: &T, turn: &Turn, files: bool) -> wisp_runtime_api::commands::Rewound {
    t.r.rt.rewind(RewindArgs { id: t.id.clone(), turn_id: turn.id.clone(), files, stop: false }).await.unwrap()
}

fn prompts(turns: &[Turn]) -> Vec<&str> {
    turns.iter().map(|t| t.prompt.as_str()).collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn it_goes_back_on_a_cut_copy_of_the_conversation_and_what_left_is_kept_and_counted() {
    let t = task(Fake::forks("fake", "Fake CLI"), &["first mark:msg-1", "second", "third"]).await;
    let id = t.id.as_str();
    let was = t.r.rt.turns(id, None, None).await.unwrap();
    let before = t.r.rt.repo.turns_since(0).await.unwrap().len();
    let p = t.r.rt.rewind_preview(&RewindPreviewArgs { id: t.id.clone(), turn_id: was[1].id.clone() }).await.unwrap();
    assert_eq!((p.messages, p.how, p.running, p.agent.as_str()), (2, RewindHow::Native, false, "Fake CLI"));
    let out = back(&t, &was[1], false).await;
    assert_eq!((out.text.as_str(), out.messages, out.how, out.files), ("second", 2, RewindHow::Native, false));
    assert!(t.folder.went.lock().unwrap().is_empty(), "the files stay unless asked");
    assert_eq!(prompts(&t.r.rt.turns(id, None, None).await.unwrap()), ["first mark:msg-1"]);
    assert_eq!(prompts(&t.r.rt.repo.removed_turns(id, None).await.unwrap()), ["second", "third"]);
    assert_eq!(t.r.rt.repo.turns_since(0).await.unwrap().len(), before, "usage still counts what they cost");
    let s = t.r.rt.get(id).await.unwrap();
    assert_eq!((s.resume_id.as_deref(), s.state), (None, SessionState::Review), "a /btw or a terminal can't open what left");

    say(&t, "second, better").await;
    let now = done(&t.r, id, 2).await;
    let run = run_of(&t.runs, "second, better").await;
    assert_eq!(run.resume_id, was[0].resume_id);
    assert_eq!(run.resume_at.as_deref(), was[0].ext["wisp.runtime"]["resumeAt"].as_str());
    assert!(run.fork && run.fork_keep);
    assert_eq!(now[1].idx, 1);
    assert_eq!(now[1].ext["wisp.runtime"]["rewound"]["messages"], json!(2), "its turn says so");
    say(&t, "and on").await;
    done(&t.r, id, 3).await;
    let next = run_of(&t.runs, "and on").await;
    assert!(!next.fork && next.resume_at.is_none(), "then its own conversation, as ever");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_harness_that_cant_cut_starts_again_told_only_what_stayed() {
    let t = task(Fake::named("plain", "Plain CLI", &[]), &["first", "SECRET second", "third"]).await;
    let was = t.r.rt.turns(t.id.as_str(), None, None).await.unwrap();
    assert_eq!(back(&t, &was[1], false).await.how, RewindHow::Told);
    say(&t, "other way").await;
    done(&t.r, t.id.as_str(), 2).await;
    let run = run_of(&t.runs, "other way").await;
    assert!(run.resume_id.is_none() && !run.fork);
    assert!(run.prompt.contains("first") && !run.prompt.contains("SECRET"), "{}", run.prompt);
    assert!(run.prompt.contains("took this conversation back") && !run.prompt.contains("another coding agent"), "{}", run.prompt);
    say(&t, "goes on").await;
    done(&t.r, t.id.as_str(), 3).await;
    let run = run_of(&t.runs, "goes on").await;
    assert!(run.resume_id.is_some() && !run.prompt.contains("first"), "told once: {}", run.prompt);
}

#[tokio::test(flavor = "multi_thread")]
async fn from_the_first_message_nothing_stays_and_its_attachments_come_back() {
    let t = task(Fake::forks("fake", "Fake CLI"), &["first"]).await;
    let mut turn = t.r.rt.turns(t.id.as_str(), None, None).await.unwrap().remove(0);
    turn.attachments = vec![Attachment { id: "up-1".into(), name: "a.png".into(), mime: "image/png".into(), ..Attachment::default() }];
    let row = turn.clone();
    t.r.rt
        .repo
        .store
        .write(move |w| {
            wisp_runtime::repo::save_turn(w, &row, None).unwrap();
            Ok(())
        })
        .await
        .unwrap();
    let out = back(&t, &turn, false).await;
    assert_eq!((out.how, out.attachments), (RewindHow::Fresh, turn.attachments.clone()));
    say(&t, "from nothing").await;
    done(&t.r, t.id.as_str(), 1).await;
    let run = run_of(&t.runs, "from nothing").await;
    assert!(run.resume_id.is_none() && !run.prompt.contains("first"), "{}", run.prompt);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_compaction_since_makes_it_told_not_cut() {
    let t = task(Fake::forks("fake", "Fake CLI"), &["first", "second"]).await;
    let mut was = t.r.rt.turns(t.id.as_str(), None, None).await.unwrap();
    was[1].stats.get_or_insert_default().compactions = Some(1);
    let row = was[1].clone();
    t.r.rt
        .repo
        .store
        .write(move |w| {
            wisp_runtime::repo::save_turn(w, &row, None).unwrap();
            Ok(())
        })
        .await
        .unwrap();
    assert_eq!(back(&t, &was[1], false).await.how, RewindHow::Told);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_second_device_asking_for_a_message_that_left_is_refused_and_changes_nothing() {
    let t = task(Fake::forks("fake", "Fake CLI"), &["first", "second", "third"]).await;
    let was = t.r.rt.turns(t.id.as_str(), None, None).await.unwrap();
    back(&t, &was[1], false).await;
    let a = RewindArgs { id: t.id.clone(), turn_id: was[2].id.clone(), ..RewindArgs::default() };
    let err = t.r.rt.rewind(a).await.unwrap_err().to_string();
    assert!(err.contains("isn’t in the conversation any more"), "{err}");
    assert_eq!(t.r.rt.turns(t.id.as_str(), None, None).await.unwrap().len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn undo_brings_the_messages_and_the_conversation_back_until_the_next_one_is_sent() {
    let t = task(Fake::forks("fake", "Fake CLI"), &["first mark:msg-1", "second"]).await;
    let id = t.id.as_str();
    let (was, s) = (t.r.rt.turns(id, None, None).await.unwrap(), t.r.rt.get(id).await.unwrap());
    back(&t, &was[1], true).await;
    let kept = t.folder.went.lock().unwrap().clone();
    assert_eq!(kept, ["snap-1"], "to before the second message");
    *t.folder.loses.lock().unwrap() = Some(Ok(GoingBack::default()));
    let out = t.r.rt.rewind_undo(id).await.unwrap();
    assert_eq!((out.messages, out.kept), (1, false));
    assert_eq!(t.folder.went.lock().unwrap().last().unwrap(), "snap-2", "and the files to where they were");
    assert_eq!(t.r.rt.turns(id, None, None).await.unwrap(), was);
    assert_eq!(t.r.rt.get(id).await.unwrap().resume_id, s.resume_id);
    assert!(t.r.rt.rewind_undo(id).await.is_err(), "once");
    say(&t, "third").await;
    done(&t.r, id, 3).await;
    assert!(!run_of(&t.runs, "third").await.fork, "the conversation it had");

    let was = t.r.rt.turns(id, None, None).await.unwrap();
    back(&t, &was[2], false).await;
    say(&t, "sent").await;
    done(&t.r, id, 3).await;
    assert!(t.r.rt.rewind_undo(id).await.is_err(), "a message was sent since");
}

#[tokio::test(flavor = "multi_thread")]
async fn undo_leaves_files_that_changed_since() {
    let t = task(Fake::forks("fake", "Fake CLI"), &["first", "second"]).await;
    let was = t.r.rt.turns(t.id.as_str(), None, None).await.unwrap();
    back(&t, &was[1], true).await;
    let out = t.r.rt.rewind_undo(t.id.as_str()).await.unwrap();
    assert!(out.kept);
    assert_eq!(t.folder.went.lock().unwrap().len(), 1, "nothing written over your edit");
}

#[tokio::test(flavor = "multi_thread")]
async fn files_go_back_only_in_a_worktree_of_its_own_that_nothing_else_uses() {
    let t = task(Fake::forks("fake", "Fake CLI"), &["first", "second"]).await;
    let turn = t.r.rt.turns(t.id.as_str(), None, None).await.unwrap().remove(1);
    let look = || async { t.r.rt.rewind_preview(&RewindPreviewArgs { id: t.id.clone(), turn_id: turn.id.clone() }).await.unwrap() };
    assert_eq!(look().await.files, Some(GoingBack { files: vec!["a.txt".into()], commits: 1 }));
    *t.folder.loses.lock().unwrap() = Some(Err("Commits made since are pushed already.".into()));
    assert_eq!(look().await.no_files.as_deref(), Some("Commits made since are pushed already."));
    *t.folder.loses.lock().unwrap() = None;
    let cwd = t.r.rt.get(t.id.as_str()).await.unwrap().cwd;
    let other = t.r.rt.create(StartArgs { prompt: "neighbour".into(), cwd: Some(cwd), ..StartArgs::default() }).await.unwrap().id;
    done(&t.r, other.as_str(), 1).await;
    assert!(look().await.no_files.unwrap().contains("works in the same folder"));
    let a = RewindArgs { id: t.id.clone(), turn_id: turn.id.clone(), files: true, stop: false };
    assert!(t.r.rt.rewind(a).await.is_err(), "refused, not done without the files");
    assert_eq!(t.r.rt.turns(t.id.as_str(), None, None).await.unwrap().len(), 2);
    t.r.rt.archive(other.as_str(), true).await.unwrap();
    assert!(look().await.files.is_some());
    t.r.rt.set_ext(t.id.as_str(), "wisp.worktrees", Value::Null, None).await.unwrap();
    assert!(look().await.no_files.unwrap().contains("your project’s folder"));
}

#[tokio::test(flavor = "multi_thread")]
async fn files_that_cant_go_back_leave_the_conversation_as_it_was() {
    let t = task(Fake::forks("fake", "Fake CLI"), &["first", "second"]).await;
    let was = t.r.rt.turns(t.id.as_str(), None, None).await.unwrap();
    *t.folder.fails.lock().unwrap() = true;
    let a = RewindArgs { id: t.id.clone(), turn_id: was[1].id.clone(), files: true, stop: false };
    let err = t.r.rt.rewind(a).await.unwrap_err().to_string();
    assert!(err.contains("nothing changed"), "{err}");
    assert_eq!(t.r.rt.turns(t.id.as_str(), None, None).await.unwrap(), was);
    assert_eq!(t.r.rt.get(t.id.as_str()).await.unwrap().state, SessionState::Review);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_restart_midway_finishes_it() {
    let t = task(Fake::forks("fake", "Fake CLI"), &["first mark:msg-1", "second"]).await;
    let id = t.id.as_str();
    let was = t.r.rt.turns(id, None, None).await.unwrap();
    // as the stop left it: what it was doing is written, the files may be back, the messages still there
    let mut s = t.r.rt.get(id).await.unwrap();
    s.state = SessionState::Running;
    let slot = s.ext.get_mut("wisp.runtime").unwrap();
    slot["rewinding"] = json!({ "turnId": was[1].id, "idx": 1, "at": 77, "since": was[1].started_at, "how": "native", "state": "review",
        "resumeId": was[0].resume_id, "resumeAt": was[0].ext["wisp.runtime"]["resumeAt"],
        "kept": { "part": "wisp.git", "to": was[1].ext["wisp.git"] }, "undo": { "checkpoint": { "to": "snap-now", "head": "h" } } });
    t.r.rt
        .repo
        .store
        .write(move |w| {
            let sum = wisp_runtime_api::model::Summary { id: s.id.clone(), state: s.state, ..Default::default() };
            wisp_runtime::repo::save_session(w, &s, &sum, None).unwrap();
            Ok(())
        })
        .await
        .unwrap();
    let folder = Arc::new(Folder::default());
    let rt = common::again(&t.r, host(&folder), vec![Fake::forks("fake", "Fake CLI")]).await;
    assert_eq!(folder.went.lock().unwrap().as_slice(), ["snap-1"]);
    assert_eq!(prompts(&rt.turns(id, None, None).await.unwrap()), ["first mark:msg-1"]);
    let s = rt.get(id).await.unwrap();
    assert_eq!(s.state, SessionState::Review);
    assert!(s.ext["wisp.runtime"].get("rewinding").is_none());
    assert_eq!(rt.rewind_undo(id).await.unwrap().messages, 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_turn_at_work_is_stopped_only_when_asked_and_what_waits_is_held() {
    let t = task(Fake::forks("fake", "Fake CLI"), &["first"]).await;
    let id = t.id.as_str();
    say(&t, "slow second").await;
    until("it works", || async { t.r.rt.turns(id, None, None).await.unwrap().last().unwrap().status == TurnStatus::Running }).await;
    let a = FollowUpArgs { id: t.id.clone(), text: "waits".into(), queue: Some(true), ..FollowUpArgs::default() };
    t.r.rt.follow_up(a).await.unwrap();
    let turn = t.r.rt.turns(id, None, None).await.unwrap().pop().unwrap();
    let p = t.r.rt.rewind_preview(&RewindPreviewArgs { id: t.id.clone(), turn_id: turn.id.clone() }).await.unwrap();
    assert_eq!((p.running, p.queued), (true, 1));
    let a = RewindArgs { id: t.id.clone(), turn_id: turn.id.clone(), files: false, stop: false };
    assert!(t.r.rt.rewind(a.clone()).await.unwrap_err().to_string().contains("working"));
    let out = t.r.rt.rewind(RewindArgs { stop: true, ..a }).await.unwrap();
    assert_eq!(out.text, "slow second");
    let s = t.r.rt.get(id).await.unwrap();
    assert_eq!((s.state, s.queue_held, s.queue.len()), (SessionState::Review, true, 1));
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    assert_eq!(prompts(&t.r.rt.turns(id, None, None).await.unwrap()), ["first"], "the stopped turn doesn't write itself back");
}

#[tokio::test(flavor = "multi_thread")]
async fn helpers_a_message_that_left_made_are_forgotten_and_others_stay() {
    let t = task(Fake::forks("fake", "Fake CLI"), &["first", "second"]).await;
    let id = t.id.as_str();
    let mut was = t.r.rt.turns(id, None, None).await.unwrap();
    for (i, k) in [(0, "old"), (1, "new")] {
        was[i].ext.get_mut("wisp.runtime").unwrap()["delegations"] = json!([{ "name": k, "sessionId": format!("kid-{k}") }]);
    }
    let rows = was.clone();
    t.r.rt
        .repo
        .store
        .write(move |w| {
            for r in &rows {
                wisp_runtime::repo::save_turn(w, r, None).unwrap();
            }
            Ok(())
        })
        .await
        .unwrap();
    let mut own = t.r.rt.get(id).await.unwrap().ext["wisp.runtime"].clone();
    own["children"] = json!({ "old": "kid-old", "new": "kid-new" });
    t.r.rt.set_ext(id, "wisp.runtime", own, None).await.unwrap();
    // a side discussion you started since is yours, not a helper of the message
    let mut side = StartArgs { prompt: "side talk".into(), parent_id: Some(t.id.clone()), ..StartArgs::default() };
    side.ext.insert("wisp.runtime".into(), json!({ "sideOf": { "id": id, "title": "The main task" } }));
    let side = t.r.rt.create(side).await.unwrap().id;
    done(&t.r, side.as_str(), 1).await;
    back(&t, &was[1], false).await;
    assert_eq!(t.r.rt.get(id).await.unwrap().ext["wisp.runtime"]["children"], json!({ "old": "kid-old" }));
    assert_eq!(t.r.rt.turns(side.as_str(), None, None).await.unwrap().len(), 1, "it stays as it was");
    assert_eq!(t.r.rt.get(side.as_str()).await.unwrap().parent_id.as_ref(), Some(&t.id));
    t.r.rt.rewind_undo(id).await.unwrap();
    assert_eq!(t.r.rt.get(id).await.unwrap().ext["wisp.runtime"]["children"], json!({ "old": "kid-old", "new": "kid-new" }));
}

#[tokio::test(flavor = "multi_thread")]
async fn it_is_off_by_default_and_only_your_own_messages_offer_it() {
    let folder = Arc::new(Folder::default());
    let t = task(Fake::forks("fake", "Fake CLI"), &["first", "second"]).await;
    let mut turn = t.r.rt.turns(t.id.as_str(), None, None).await.unwrap().remove(1);
    turn.by = Some("later".into());
    let row = turn.clone();
    t.r.rt
        .repo
        .store
        .write(move |w| {
            wisp_runtime::repo::save_turn(w, &row, None).unwrap();
            Ok(())
        })
        .await
        .unwrap();
    let a = RewindArgs { id: t.id.clone(), turn_id: turn.id.clone(), ..RewindArgs::default() };
    assert!(t.r.rt.rewind(a.clone()).await.unwrap_err().to_string().contains("Only a message you sent"));
    let off = rig_on(Recorder { parts: vec![folder], ..Recorder::default() }, vec![Fake::forks("fake", "Fake CLI")]).await;
    assert!(off.rt.rewind(a).await.unwrap_err().to_string().contains("is off"));
}

#[tokio::test(flavor = "multi_thread")]
async fn other_plugins_hear_it() {
    let t = task(Fake::forks("fake", "Fake CLI"), &["first", "second"]).await;
    let was = t.r.rt.turns(t.id.as_str(), None, None).await.unwrap();
    back(&t, &was[1], false).await;
    t.r.rt.rewind_undo(t.id.as_str()).await.unwrap();
    let heard: Vec<(i64, bool)> =
        t.r.host
            .events
            .lock()
            .unwrap()
            .iter()
            .filter_map(|e| if let Emitted::Rewound(x) = e { Some((x.since, x.undone)) } else { None })
            .collect();
    assert_eq!(heard, [(was[1].started_at, false), (was[1].started_at, true)]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_task_that_went_back_takes_what_left_to_another_computer_and_can_still_undo() {
    let t = task(Fake::forks("fake", "Fake CLI"), &["first mark:msg-1", "second", "third"]).await;
    let id = t.id.as_str();
    let was = t.r.rt.turns(id, None, None).await.unwrap();
    assert_eq!(back(&t, &was[1], false).await.how, RewindHow::Native);
    let pack = t.r.rt.pack_task(id).await.unwrap();
    assert_eq!(pack.removed.len(), 2);

    for undo in [true, false] {
        let folder = Arc::new(Folder::default());
        let (h, runs) = Recording::of(Fake::forks("fake", "Fake CLI"));
        let there = T { r: rig_on(host(&folder), vec![h]).await, runs, folder, id: t.id.clone() };
        let a = UnpackArgs {
            pack: pack.clone(),
            cwd: Some(common::tmp()),
            restore: true,
            moved_from: "a sandbox".into(),
            ..UnpackArgs::default()
        };
        there.r.rt.unpack_task(a, false).await.unwrap();
        assert_eq!(prompts(&there.r.rt.repo.removed_turns(id, None).await.unwrap()), ["second", "third"]);
        if undo {
            assert_eq!(there.r.rt.rewind_undo(id).await.unwrap().messages, 2);
            assert_eq!(prompts(&there.r.rt.turns(id, None, None).await.unwrap()), ["first mark:msg-1", "second", "third"]);
        }
        say(&there, "go on").await;
        done(&there.r, id, if undo { 4 } else { 2 }).await;
        let run = there.runs.lock().unwrap().last().unwrap().clone();
        assert_eq!((run.resume_id, run.resume_at), (None, None), "that conversation isn't on this computer");
        assert!(run.prompt.contains("### Turn 1"), "{}", run.prompt);
        assert_eq!(run.prompt.contains("third"), undo, "{}", run.prompt);
    }
}
