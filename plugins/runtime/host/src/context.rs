//! What went into a task's first request (ADR-0208), kept on its first turn as `ext["wisp.runtime"].context` while it
//! runs, so the page's button under the first message has it before the agent's first word. Behind
//! `runtime.contextPeek` (on by default, ADR-0215).
//!
//! Three writers, merged by `wisp_runtime_core::context::merge`: wisp's own view at the start (the instruction files the
//! harness reads, its skill folders, the MCP servers wisp passed: every harness has these), the harness's `Context`
//! events (Claude's init lists and the first request's total), and its context probe when it has one (Claude's
//! `/context`: exact tokens, run beside the turn, spending nothing).

use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};
use wisp_proc::{Env, ExecOpts};
use wisp_runtime_api::Harness;
use wisp_runtime_api::harness::{HarnessRun, Launch, Stdin};
use wisp_runtime_api::model::{Session, Turn};

use crate::runtime::Runtime;

/// The switch (ADR-0208).
pub(crate) const CONTEXT_PEEK: &str = "runtime.contextPeek";
/// How long the probe may take: it starts the run's MCP servers, as the turn does.
const PROBE_TIMEOUT: Duration = Duration::from_secs(60);
/// What the probe may print (a machine with hundreds of MCP tools lists each).
const PROBE_OUTPUT: usize = 2 * 1024 * 1024;
/// How long a first piece of context waits for the next before its write: Claude's init and first usage usually
/// follow wisp's own view within it, so they are kept in one write (ADR-0215: the budget's write amplification).
const CONTEXT_WINDOW_MS: u64 = 500;
/// How far up from the run's folder instruction files are looked for when no repo root comes first.
const UP_TO: usize = 8;

impl Runtime {
    pub(crate) fn context_peek(&self) -> bool {
        self.host.setting(CONTEXT_PEEK).and_then(|v| v.as_bool()).unwrap_or(true)
    }

    /// The task's first turn starts: its context is gathered when the switch is on (a side discussion's or a lean run's
    /// never is). The harness's `Context` events count from now (`drive.rs`), wisp's view goes in at once, the probe's
    /// when it answers.
    pub(crate) fn peek_context(self: &Arc<Self>, s: &Session, t: &Turn, h: &Arc<dyn Harness>, run: &HarnessRun) {
        if t.idx != 0 || run.lean || crate::run::is_side(s) || !self.context_peek() {
            return;
        }
        self.context_turns.lock().unwrap_or_else(std::sync::PoisonError::into_inner).insert(t.id.0.clone());
        let (rt, h, run) = (self.clone(), h.clone(), run.clone());
        let (sid, tid) = (s.id.0.clone(), t.id.0.clone());
        self.host.spawn(Box::pin(async move {
            let base = base_context(h.as_ref(), &run).await;
            rt.merge_context(&sid, &tid, &base).await;
            let Some(launch) = h.context_probe(&run) else { return };
            let out = rt.context_probe_run(&launch, &run).await;
            if let Some(v) = out.as_deref().and_then(|o| h.context_of(o)) {
                rt.merge_context(&sid, &tid, &v).await;
            } else {
                tracing::debug!(task = %sid, answered = out.is_some(), "runtime: no context from the probe");
            }
        }));
    }

    /// Whether `tid`'s harness events count towards its context (its turn is a first turn with the switch on).
    pub(crate) fn peeking(&self, tid: &str) -> bool {
        self.context_turns.lock().unwrap_or_else(std::sync::PoisonError::into_inner).contains(tid)
    }

    /// The turn's run ended: its later events no longer count (a probe still on its way still writes). Pieces held
    /// for a turn's end that didn't take them (a run that ended without one) are written now.
    pub(crate) fn peeked(self: &Arc<Self>, tid: &str) {
        self.context_turns.lock().unwrap_or_else(std::sync::PoisonError::into_inner).remove(tid);
        let held = {
            let mut pending = self.context_pending.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            if pending.get(tid).is_some_and(|p| p.held) { pending.remove(tid) } else { None }
        };
        if let Some(p) = held {
            let (rt, tid) = (self.clone(), tid.to_owned());
            self.host.spawn(Box::pin(async move { rt.write_context(&p.sid, &tid, &p.patch).await }));
        }
    }

    /// `patch` into the turn's context (ADR-0215). The first pieces are written together once, `CONTEXT_WINDOW_MS`
    /// after the first, so the page has them before the agent's first word; what comes after while the turn runs is
    /// held for the turn's end, which writes the turn anyway (`take_context`); what comes after the end (a slow probe)
    /// is written as the first. `merge` is order-preserving, so pieces merged together first end the same.
    pub(crate) async fn merge_context(self: &Arc<Self>, sid: &str, tid: &str, patch: &Value) {
        {
            let mut pending = self.context_pending.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            if let Some(p) = pending.get_mut(tid) {
                wisp_runtime_core::context::merge(&mut p.patch, patch);
                return;
            }
            let mut first = Value::Null;
            wisp_runtime_core::context::merge(&mut first, patch);
            let held =
                self.peeking(tid) && !self.context_written.lock().unwrap_or_else(std::sync::PoisonError::into_inner).insert(tid.to_owned());
            pending.insert(tid.to_owned(), PendingContext { sid: sid.to_owned(), patch: first, held });
            if held {
                return;
            }
        }
        self.clock.sleep(CONTEXT_WINDOW_MS).await;
        let taken = self.context_pending.lock().unwrap_or_else(std::sync::PoisonError::into_inner).remove(tid);
        let Some(p) = taken else { return };
        // while the turn runs, a patch on the run's activity window (ADR-0083), not a write of the whole task
        if !(self.peeking(tid) && self.patch_context(tid, &p.patch).await) {
            self.write_context(&p.sid, tid, &p.patch).await;
        }
    }

    /// `patch` into the running turn's context as one op on the shared activity coalescer: it rides the window's commit
    /// with the run's steps (the turn topic gets it as any patch). false: not buffered (no coalescer, no turn row).
    async fn patch_context(&self, tid: &str, patch: &Value) -> bool {
        let (Some(coal), Ok(t)) = (self.coal.get(), self.repo.turn(tid).await) else { return false };
        let mut next = t.clone();
        if !fold_context(&mut next, patch) {
            return true;
        }
        // no slot yet: the caller writes it under the task's lock, as the delegations are
        let Some(op) = context_op(&t, &next) else { return false };
        coal.patch("turn", tid, vec![op]).is_ok()
    }

    /// The turn its end rewrites, with what went into its first request (ADR-0215): the early patch committed first
    /// (it's buffered on the activity window), then the pieces held for this write folded in. Taken before `peeked`,
    /// which would write held pieces on their own; a piece after both is written as a first one.
    pub(crate) async fn ending_turn(self: &Arc<Self>, tid: &str) -> crate::error::Result<Turn> {
        if self.peeking(tid)
            && let Some(c) = self.coal.get().filter(|c| !c.is_empty())
        {
            c.flush().await;
        }
        let mut turn = self.repo.turn(tid).await?;
        self.take_context(&mut turn);
        self.peeked(tid);
        Ok(turn)
    }

    /// The turn ends (its row is written next, under the task's lock): what its context still waits for goes into
    /// it, and nothing is held for it after. true: the turn changed.
    pub(crate) fn take_context(&self, t: &mut Turn) -> bool {
        self.context_written.lock().unwrap_or_else(std::sync::PoisonError::into_inner).remove(&t.id.0);
        let taken = self.context_pending.lock().unwrap_or_else(std::sync::PoisonError::into_inner).remove(&t.id.0);
        taken.is_some_and(|p| fold_context(t, &p.patch))
    }

    /// `patch` into the turn's context, under the task's lock (a turn's end writes it too, and reads it fresh). A patch
    /// that changes nothing writes nothing.
    async fn write_context(self: &Arc<Self>, sid: &str, tid: &str, patch: &Value) {
        let _guard = self.task_lock(sid).await;
        let (Ok(mut s), Ok(mut t)) = (self.repo.session(sid).await, self.repo.turn(tid).await) else { return };
        if t.session_id != s.id {
            return;
        }
        if !fold_context(&mut t, patch) {
            return;
        }
        if let Err(e) = self.persist(&mut s, vec![t]).await {
            tracing::warn!(task = %sid, error = %e, "runtime: couldn't keep the turn's context");
        }
    }

    /// Runs the harness's probe to its end (its own private folder for its files, as a turn's): what it printed.
    async fn context_probe_run(&self, launch: &Launch, run: &HarnessRun) -> Option<String> {
        let tmp = crate::run::write_files(&format!("wisp-context-{}", wisp_kernel::ids::uuid7()), launch).await.ok()?;
        let _files = crate::run::LaunchDir::of(launch, &tmp);
        let fill = |x: &str| x.replace("{tmp}", &tmp);
        let set = run
            .env
            .iter()
            .chain(&run.account_env)
            .map(|(k, v)| (k.clone(), v.clone()))
            .chain(launch.env.iter().map(|(k, v)| (k.clone(), fill(v))));
        let cwd = if launch.cwd.is_empty() { &run.cwd } else { &launch.cwd };
        let opts = ExecOpts {
            cwd: (!cwd.is_empty()).then(|| std::path::PathBuf::from(cwd)),
            env: Env { clear: false, set: set.collect(), remove: launch.env_remove.clone() },
            input: match &launch.stdin {
                Stdin::Bytes(b) | Stdin::Stream(b) => Some(b.clone()),
                _ => None,
            },
            timeout: Some(PROBE_TIMEOUT),
            max_output: PROBE_OUTPUT,
            scope: self.host.scope(),
        };
        let args: Vec<String> = launch.args.iter().map(|a| fill(a)).collect();
        let r = self.proc.exec(&launch.program, &args, opts).await.ok()?;
        (!r.timed_out).then(|| r.stdout_text())
    }
}

/// A first turn's context pieces waiting for their write: `held` ones wait for the turn's end (`take_context`).
pub(crate) struct PendingContext {
    sid: String,
    patch: Value,
    held: bool,
}

/// `patch` into the turn's `ext["wisp.runtime"].context`. false: it changed nothing.
fn fold_context(t: &mut Turn, patch: &Value) -> bool {
    let own = t.ext.entry("wisp.runtime".to_owned()).or_insert_with(|| json!({}));
    if !own.is_object() {
        *own = json!({});
    }
    let had = own.get("context").cloned().unwrap_or(Value::Null);
    let mut cur = had.clone();
    wisp_runtime_core::context::merge(&mut cur, patch);
    if cur == had {
        return false;
    }
    own["context"] = cur;
    true
}

/// The op that puts `next`'s context into turn `t` on the activity window: only the `context` key, so what else is in
/// the slot when the window commits (the delegations written meanwhile under the task's lock) stays. None when `t` has
/// no slot yet: an op adding the whole slot would replace one written before the window commits.
fn context_op(t: &Turn, next: &Turn) -> Option<wisp_store::PatchOp> {
    t.ext.get("wisp.runtime").filter(|o| o.is_object())?;
    let context = next.ext.get("wisp.runtime").and_then(|o| o.get("context")).cloned().unwrap_or(Value::Null);
    Some(wisp_store::PatchOp::Add { path: "/body/ext/wisp.runtime/context".into(), value: context })
}

/// wisp's own view of what a run starts with, for any harness: the instruction files it reads from its folder up to
/// the repo's root (their size in tokens, estimated at 4 bytes each: `approx`), its skill folders' skills, the MCP
/// servers wisp passed it, and its model.
pub(crate) async fn base_context(h: &dyn Harness, run: &HarnessRun) -> Value {
    let mut files = Vec::new();
    // as the CLI names it (macOS's /tmp is /private/tmp): one file, one row, when its exact count comes
    let mut dir = match run.cwd.as_str() {
        "" => None,
        cwd => Some(wisp_proc::canonical(cwd).await.unwrap_or_else(|_| std::path::PathBuf::from(cwd))),
    };
    for _ in 0..UP_TO {
        let Some(d) = dir else { break };
        for name in h.instruction_files() {
            let p = d.join(name);
            if let Ok(m) = tokio::fs::metadata(&p).await
                && m.is_file()
            {
                files.push(json!({ "path": p.to_string_lossy(), "kind": "project", "tokens": m.len().div_ceil(4), "approx": true }));
            }
        }
        if tokio::fs::metadata(d.join(".git")).await.is_ok() {
            break;
        }
        dir = d.parent().map(std::path::Path::to_path_buf);
    }
    let mut skills = Vec::new();
    for (path, label) in h.skill_dirs(&run.cwd) {
        let Ok(mut rd) = tokio::fs::read_dir(&path).await else { continue };
        while let Ok(Some(e)) = rd.next_entry().await {
            if skills.len() >= wisp_runtime_core::context::MAX_ITEMS {
                break;
            }
            if tokio::fs::metadata(e.path().join("SKILL.md")).await.is_ok() {
                skills.push(json!({ "name": e.file_name().to_string_lossy(), "source": label }));
            }
        }
    }
    let mcp: Vec<Value> = run.mcp_servers.keys().map(|n| json!({ "name": n, "status": "configured" })).collect();
    let mode = match run.mode {
        wisp_runtime_api::model::Mode::Plan => "plan",
        wisp_runtime_api::model::Mode::Edits => "edits",
        wisp_runtime_api::model::Mode::Auto => "auto",
    };
    let mut out = json!({ "files": files, "skills": skills, "mcp": mcp, "mode": mode });
    if !run.model.is_empty() {
        out["model"] = run.model.clone().into();
    }
    out
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    struct Fake;
    impl Harness for Fake {
        fn info(&self) -> &wisp_runtime_api::harness::HarnessInfo {
            static I: std::sync::OnceLock<wisp_runtime_api::harness::HarnessInfo> = std::sync::OnceLock::new();
            I.get_or_init(wisp_runtime_api::harness::HarnessInfo::default)
        }
        fn detect<'a>(
            &'a self,
            _sys: &'a dyn wisp_runtime_api::harness::HarnessSys,
        ) -> wisp_kernel::BoxFuture<'a, wisp_runtime_api::harness::HarnessFound> {
            Box::pin(async { wisp_runtime_api::harness::HarnessFound::default() })
        }
        fn launch(&self, _run: &HarnessRun) -> wisp_kernel::Result<Launch> {
            Ok(Launch::default())
        }
        fn driver(&self, _run: &HarnessRun) -> Box<dyn wisp_runtime_api::harness::RunDriver> {
            struct Quiet;
            impl wisp_runtime_api::harness::HarnessParser for Quiet {
                fn on(
                    &mut self,
                    _i: wisp_runtime_api::harness::ParserInput<'_>,
                    _now: i64,
                    _out: &mut wisp_runtime_api::harness::ParserOutput,
                ) {
                }
            }
            wisp_runtime_api::harness::pure(Quiet)
        }
        fn skill_dirs(&self, cwd: &str) -> Vec<(std::path::PathBuf, String)> {
            vec![(std::path::Path::new(cwd).join(".x/skills"), ".x/skills".into())]
        }
    }

    /// The window's op never replaces the turn's whole slot: a delegation written into it before the window commits
    /// stays (a turn with no slot yet goes through the locked write instead).
    #[test]
    fn the_windowed_patch_keeps_the_rest_of_the_slot() {
        let mut t = Turn::default();
        let mut next = t.clone();
        assert!(fold_context(&mut next, &json!({ "files": [] })));
        assert!(context_op(&t, &next).is_none(), "no slot: the caller writes it under the lock");

        t.ext.insert("wisp.runtime".into(), json!({ "delegations": [{ "name": "far" }] }));
        let mut next = t.clone();
        assert!(fold_context(&mut next, &json!({ "files": [] })));
        let op = context_op(&t, &next).unwrap();
        // the row as it is when the window commits: a second delegation came in meanwhile
        let mut row = json!({ "body": { "ext": { "wisp.runtime": { "delegations": [{ "name": "far" }, { "name": "near" }] } } } });
        wisp_store::json_patch::apply_in_place(&mut row, &[op]).unwrap();
        let slot = &row["body"]["ext"]["wisp.runtime"];
        assert_eq!(slot["delegations"].as_array().map(Vec::len), Some(2), "{slot}");
        assert_eq!(slot["context"], json!({ "files": [] }));
    }

    /// Any harness: the instruction files from its folder up to the repo's root (one above it isn't read), its skill
    /// folders' skills, wisp's MCP servers.
    #[tokio::test]
    async fn the_base_names_files_up_to_the_repo_skills_and_servers() {
        let root = std::env::temp_dir().join(format!("wisp-context-test-{}", wisp_kernel::ids::uuid7()));
        let repo = root.join("repo");
        let sub = repo.join("pkg");
        std::fs::create_dir_all(repo.join(".git")).unwrap();
        std::fs::create_dir_all(sub.join(".x/skills/review")).unwrap();
        std::fs::create_dir_all(sub.join(".x/skills/notes")).unwrap();
        std::fs::write(sub.join(".x/skills/review/SKILL.md"), "x").unwrap();
        std::fs::write(root.join("AGENTS.md"), "outside the repo").unwrap();
        std::fs::write(repo.join("AGENTS.md"), "a".repeat(400)).unwrap();
        std::fs::write(sub.join("AGENTS.md"), "b".repeat(10)).unwrap();
        let mut run = HarnessRun { cwd: sub.to_string_lossy().into_owned(), model: "opus".into(), ..HarnessRun::default() };
        run.mcp_servers.insert("wisp".into(), json!({}));
        let c = base_context(&Fake, &run).await;
        let (sub, repo) = (wisp_proc::canonical_blocking(&sub).unwrap(), wisp_proc::canonical_blocking(&repo).unwrap());
        let files: Vec<(String, u64)> = c["files"]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| (f["path"].as_str().unwrap().to_owned(), f["tokens"].as_u64().unwrap()))
            .collect();
        assert_eq!(
            files,
            [(sub.join("AGENTS.md").to_string_lossy().into_owned(), 3), (repo.join("AGENTS.md").to_string_lossy().into_owned(), 100)]
        );
        assert_eq!(c["skills"], json!([{ "name": "review", "source": ".x/skills" }]), "a folder without SKILL.md isn't one");
        assert_eq!(c["mcp"], json!([{ "name": "wisp", "status": "configured" }]));
        assert_eq!(c["model"], "opus");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// ADR-0215: the switch is on unless a user turns it off, in the manifest Settings and `wisp.yml` read.
    #[test]
    fn the_switch_is_on_by_default() {
        let m: Value = serde_json::from_str(include_str!("../wisp-plugin.json")).unwrap();
        let all = m.pointer("/contributes/settings").and_then(Value::as_array).unwrap();
        let s = all.iter().find(|s| s["key"] == CONTEXT_PEEK).unwrap();
        assert_eq!(s["default"], json!(true));
    }
}
