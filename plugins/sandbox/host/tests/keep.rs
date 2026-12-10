//! ADR-0203: a sandbox packs its task and its folder's work for the computer that keeps it (`sandbox.keep`), and a
//! new sandbox takes them back: the work through a thin seed (only the commits no remote has, then what wasn't
//! committed), the task through `sandbox.restore`. Real git; runtime is a stand-in that records what it was asked.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use wisp_kernel::{Caller, Command as Cmd, Manifest, Plugin, Result, Setup};
use wisp_runtime_api::SessionId;
use wisp_runtime_api::model::Session;
use wisp_sandbox::SandboxPlugin;
use wisp_store::{Location, Store, SystemClock};
use wisp_testkit::TestApp;

macro_rules! cmd {
    ($name:ident, $id:literal) => {
        struct $name;
        impl Cmd for $name {
            const ID: &'static str = $id;
            type Args = Value;
            type Out = Value;
        }
    };
}
cmd!(Get, "runtime.get");
cmd!(Pack, "runtime.pack");
cmd!(Unpack, "runtime.unpack");

/// wisp.runtime as the sandbox's wisp has it: task `t1` in `cwd`, and the unpacks it was asked for.
struct Runtime {
    cwd: String,
    unpacked: Arc<Mutex<Vec<Value>>>,
}
impl Plugin for Runtime {
    fn manifest(&self) -> Manifest {
        Manifest::from_value(json!({ "wispPlugin": 1, "id": "wisp.runtime", "version": "1.0.0-alpha.1", "api": "^1" })).unwrap()
    }
    fn setup(&self, s: &mut Setup) -> Result<()> {
        let task = Session { id: SessionId::from("t1"), title: "fix the add bug".into(), cwd: self.cwd.clone(), ..Session::default() };
        let t = task.clone();
        s.command::<Get, _, _>(move |_, _, _| {
            let t = t.clone();
            async move { Ok(serde_json::to_value(t).unwrap()) }
        });
        s.command::<Pack, _, _>(move |_, _, _| {
            let t = task.clone();
            async move { Ok(json!({ "session": t, "turns": [], "events": [{ "seq": 1 }], "conversation": "bG9n" })) }
        });
        let u = self.unpacked.clone();
        s.command::<Unpack, _, _>(move |_, _, a: Value| {
            let u = u.clone();
            async move {
                u.lock().unwrap().push(a);
                Ok(json!({ "id": "t1", "resumes": true }))
            }
        });
        Ok(())
    }
}

fn dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("wisp-keep-{name}-{}", wisp_kernel::ids::uuid7()));
    std::fs::create_dir_all(&d).unwrap();
    wisp_proc::plain_path_blocking(d)
}

fn git(at: &Path, args: &[&str]) -> String {
    let o = Command::new("git").current_dir(at).args(args).output().unwrap();
    assert!(o.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&o.stderr));
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn commit(at: &Path, file: &str, text: &str, msg: &str) {
    std::fs::write(at.join(file), text).unwrap();
    git(at, &["add", "."]);
    git(at, &["-c", "user.name=T", "-c", "user.email=t@e", "commit", "-qm", msg]);
}

/// An origin (a bare repo, `file://`) with `main`, and its clone in the sandbox's `~/code/app` on branch `fix`.
fn sandbox_project(home: &Path) -> (PathBuf, String) {
    let src = dir("src");
    git(&src, &["init", "-q", "-b", "main"]);
    git(&src, &["config", "core.autocrlf", "false"]);
    commit(&src, "app.js", "one\n", "first");
    let bare = dir("origin").join("app.git");
    git(&src, &["clone", "-q", "--bare", ".", bare.to_str().unwrap()]);
    let url = format!("file://{}", bare.display());
    let code = home.join("code");
    std::fs::create_dir_all(&code).unwrap();
    git(&code, &["clone", "-q", &url, "app"]);
    let p = code.join("app");
    git(&p, &["config", "core.autocrlf", "false"]);
    git(&p, &["config", "user.name", "Ada"]);
    git(&p, &["config", "user.email", "ada@example.com"]);
    git(&p, &["checkout", "-qb", "fix"]);
    (p, url)
}

async fn sandbox(home: &Path, cwd: &Path) -> (wisp_kernel::Kernel, Arc<Mutex<Vec<Value>>>) {
    let unpacked = Arc::new(Mutex::new(Vec::new()));
    let app = TestApp::new()
        .service(Store::open(Location::Memory, Arc::new(SystemClock)).unwrap())
        .with(SandboxPlugin { inside: Some(true), home: Some(home.to_owned()) })
        .with(Runtime { cwd: cwd.display().to_string(), unpacked: unpacked.clone() })
        .service(wisp_proc::local())
        .start()
        .await;
    (app, unpacked)
}

fn outgoing(home: &Path, key: &str, part: &str) -> Vec<u8> {
    std::fs::read(home.join(".sandbox/outgoing").join(key).join(part)).unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_kept_task_takes_its_unpushed_commits_and_uncommitted_work_into_a_new_sandbox() {
    let home = dir("home");
    let (p, url) = sandbox_project(&home);
    commit(&p, "app.js", "one\ntwo, committed there\n", "the fix");
    std::fs::write(p.join("app.js"), "one\ntwo, committed there\nthree, not committed\n").unwrap();
    std::fs::write(p.join("new.txt"), "made there\n").unwrap();
    let (sb, _) = sandbox(&home, &p).await;
    let k = sb.call(Caller::user(), "sandbox.keep", json!({ "task": "t1" })).await.unwrap();
    assert_eq!((k["name"].as_str(), k["branch"].as_str(), k["thin"].as_bool()), (Some("app"), Some("fix"), Some(true)), "{k}");
    assert_eq!(k["head"].as_str().unwrap(), git(&p, &["rev-parse", "HEAD"]).trim());
    assert_eq!(k["origin"].as_str(), Some(url.as_str()));
    assert_eq!(k["authorEmail"], "ada@example.com");
    let key = k["key"].as_str().unwrap().to_owned();
    let task: Value = serde_json::from_slice(&outgoing(&home, &key, "task")).unwrap();
    assert_eq!((task["session"]["id"].as_str(), task["conversation"].as_str()), (Some("t1"), Some("bG9n")), "{task}");
    let bundle = outgoing(&home, &key, "bundle");
    assert_ne!(bundle.len(), 0, "the unpushed commit goes");
    let b = home.join("b.bundle");
    std::fs::write(&b, &bundle).unwrap();
    // only the commit no remote has: the origin's `first` is its prerequisite, not in it
    let heads = git(&p, &["bundle", "list-heads", b.to_str().unwrap()]);
    assert!(heads.contains("HEAD"), "{heads}");
    let patch = String::from_utf8(outgoing(&home, &key, "patch")).unwrap();
    assert!(patch.contains("+three, not committed") && patch.contains("new.txt"), "{patch}");
    assert!(!patch.contains("+two, committed there"), "the commit goes in the bundle: {patch}");

    // a new sandbox: the parts come in as a seed's upload, the task as part `task`
    let home2 = dir("home2");
    let incoming = home2.join(".sandbox/incoming");
    std::fs::create_dir_all(&incoming).unwrap();
    for part in ["bundle", "patch", "task"] {
        std::fs::write(incoming.join(format!("seed-x.{part}")), outgoing(&home, &key, part)).unwrap();
    }
    let (sb2, unpacked) = sandbox(&home2, &home2).await;
    let seeded = sb2
        .call(
            Caller::user(),
            "sandbox.seed",
            json!({ "name": "app", "key": "seed-x", "branch": "fix", "origin": url, "thin": true, "head": k["head"], "authorEmail": "ada@example.com" }),
        )
        .await
        .unwrap();
    let cwd = PathBuf::from(seeded["cwd"].as_str().unwrap());
    assert_eq!(git(&cwd, &["rev-parse", "HEAD"]).trim(), k["head"].as_str().unwrap(), "the unpushed commit is there");
    assert_eq!(git(&cwd, &["rev-parse", "--abbrev-ref", "HEAD"]).trim(), "fix");
    assert_eq!(std::fs::read_to_string(cwd.join("app.js")).unwrap(), "one\ntwo, committed there\nthree, not committed\n");
    assert_eq!(std::fs::read_to_string(cwd.join("new.txt")).unwrap(), "made there\n");
    let r = sb2.call(Caller::user(), "sandbox.restore", json!({ "key": "seed-x", "cwd": cwd })).await.unwrap();
    assert_eq!((r["id"].as_str(), r["resumes"].as_bool()), (Some("t1"), Some(true)), "{r}");
    let asked = unpacked.lock().unwrap().clone();
    assert_eq!(asked.len(), 1);
    assert_eq!((asked[0]["cwd"].as_str(), asked[0]["restore"].as_bool()), (cwd.to_str(), Some(true)), "{}", asked[0]);
    assert_eq!(asked[0]["pack"]["conversation"], "bG9n", "the conversation log goes back to its harness");
    assert!(!incoming.join("seed-x.task").exists(), "the upload goes once it's in");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_kept_task_whose_work_was_all_pushed_sends_an_empty_bundle() {
    let home = dir("home-pushed");
    let (p, _url) = sandbox_project(&home);
    commit(&p, "app.js", "one\ntwo\n", "the fix");
    git(&p, &["push", "-q", "origin", "fix"]);
    let (sb, _) = sandbox(&home, &p).await;
    let k = sb.call(Caller::user(), "sandbox.keep", json!({ "task": "t1" })).await.unwrap();
    let key = k["key"].as_str().unwrap();
    assert_eq!(outgoing(&home, key, "bundle").len(), 0, "the origin has it all: {k}");
    assert_eq!(outgoing(&home, key, "patch").len(), 0, "nothing uncommitted");
    assert_eq!(k["thin"], true);
}

#[tokio::test(flavor = "multi_thread")]
async fn only_a_sandbox_packs_a_task_to_be_kept() {
    let home = dir("home-here");
    let (p, _) = sandbox_project(&home);
    let here = TestApp::new()
        .service(Store::open(Location::Memory, Arc::new(SystemClock)).unwrap())
        .with(SandboxPlugin { inside: Some(false), home: Some(home.clone()) })
        .with(Runtime { cwd: p.display().to_string(), unpacked: Arc::default() })
        .service(wisp_proc::local())
        .start()
        .await;
    let no = here.call(Caller::user(), "sandbox.keep", json!({ "task": "t1" })).await.unwrap_err();
    assert!(no.message.contains("Only a sandbox"), "{no:?}");
    let no = here.call(Caller::user(), "sandbox.restore", json!({ "key": "k", "cwd": "/x" })).await.unwrap_err();
    assert!(no.message.contains("Only a sandbox"), "{no:?}");
}
