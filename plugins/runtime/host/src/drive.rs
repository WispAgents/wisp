//! Driving a run (v1 runner.js `#startTurn`'s `onEvent`, `release`, `LINGER_MS`): output lines into the
//! harness's driver, its events into the turn's head and log. Activity is appended through the store's
//! Coalescer, one shared by every running turn (ADR-0083): all of them commit together, `ACTIVITY_WINDOW_MS` after
//! the first line buffered, or at once on a tool's result, a wait and the turn's end (plan §4.1). It is
//! published as one `turn.activity` per output chunk, never per token. A CLI may outlive its result: it gets `LINGER_MS`, then it is let go.

use std::sync::Arc;
use std::time::Duration;

use tokio::sync::mpsc;
use tokio::time::Instant;
use wisp_proc::{ChildHandle, Output, Stream};
use wisp_runtime_api::RunDriver;
use wisp_runtime_api::events::{TurnActivity, TurnLimits};
use wisp_runtime_api::harness::{Exit, ParserInput, ParserOutput, StopHow};
use wisp_runtime_api::model::{Activity, Step};
use wisp_runtime_core::activity::{self, Effect, Head};
use wisp_store::{Coalescer, CoalescerOptions};

use crate::host::Emitted;
use crate::rows;
use crate::run::Ctl;
use crate::runtime::Runtime;
use crate::sys::ProcSys;

mod join;

/// How long a CLI may keep running after it reported its result (v1 `LINGER_MS`).
pub const LINGER: Duration = Duration::from_secs(3);
/// stderr kept for an exit without a result.
const STDERR_TAIL: usize = 8000;
/// `turn.activity` goes out at most this often (and at the turn's end): never once per line or token.
const PUBLISH_EVERY: Duration = Duration::from_millis(100);
/// The shared coalescer's window (ADR-0083): a line waits at most this long for its commit. With every running
/// turn in one commit, 10 commits a second keep the bytes written under the 15× budget at any number of tasks.
pub const ACTIVITY_WINDOW_MS: u64 = 100;
/// The list row's live line ("Reading src/a.ts") is rewritten at most this often while a turn runs: its first step at
/// once, then the latest one a second (each is a write of the task's row, so never once per step).
const ROW_EVERY: Duration = Duration::from_secs(1);

/// The turn a drive runs, and how it was asked to answer.
pub(crate) struct Driven {
    pub sid: String,
    pub tid: String,
    /// the harness it runs on (`Turn::agent`) and what it was handed: a parked process is asked again with them
    pub agent: String,
    pub run: wisp_runtime_api::harness::HarnessRun,
    /// what interrupts its turn in place (`Harness::interrupt`), for a CLI kept running
    pub interrupt: Option<Vec<u8>>,
}

impl Driven {
    pub fn new(
        s: &wisp_runtime_api::model::Session,
        t: &wisp_runtime_api::model::Turn,
        h: &dyn wisp_runtime_api::Harness,
        run: &wisp_runtime_api::harness::HarnessRun,
    ) -> Self {
        let interrupt = if run.keep_running { h.interrupt(run) } else { None };
        Self { sid: s.id.0.clone(), tid: t.id.0.clone(), agent: t.agent.clone(), run: run.clone(), interrupt }
    }
}

/// How long a CLI interrupted in place has to end its turn before it is stopped as before.
const IN_PLACE_WAIT: Duration = Duration::from_secs(10);

/// How often a parked process's time limit is read again (ms).
const LOOK_AGAIN: i64 = 60_000;

/// The CLI a drive reads, for as long as it lives (one turn, or several with `runtime.keepRunning`: ADR-0183).
pub(crate) struct Process {
    pub handle: ChildHandle,
    pub rx: mpsc::Receiver<Output>,
    pub pid: u32,
    /// closed when the drive lets go of it
    pub ended: tokio::sync::watch::Receiver<()>,
}

/// How long a CLI may stay after its result: none when it is parked for the next turn (ADR-0183), it keeps running.
fn linger_for(keep: bool, d: &Drive) -> Duration {
    if keep && d.parkable { Duration::ZERO } else { LINGER }
}

/// Why one turn's drive loop ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ended {
    /// the process's output ended (it exited)
    Exited,
    /// its result is in and it was let go (or lingered long enough)
    LetGo,
}

pub(crate) struct Drive {
    pub sid: String,
    pub tid: String,
    pub head: Head,
    pub seq: u64,
    pub coal: Coalescer,
    pub finished: bool,
    /// the conversation already written on the task's row (`keep_conversation`)
    kept: Option<String>,
    /// steps appended but not yet published, and when the last batch went
    pending: Vec<Step>,
    published: Instant,
    out: Vec<u8>,
    err: Vec<u8>,
    stderr: String,
    /// the live line the task's row was last written with, and when: a newer step rewrites it (`ROW_EVERY`)
    row_label: Option<String>,
    row_at: Instant,
    /// its turn landed cleanly and its process may take the task's next turn (ADR-0183: `finish.rs` decides)
    pub parkable: bool,
    /// what hides the task's secrets in each line before anything reads it (`runtime.redact@1`, ADR-0190)
    redact: Vec<Arc<dyn wisp_runtime_api::points::Redact>>,
    /// ADR-0217: follow-ups written to the CLI for this turn that it hasn't echoed as taken yet (`join.rs`)
    pub joined: Vec<wisp_runtime_api::model::QueueItem>,
    /// ADR-0217: a result that came while a follow-up written to the CLI wasn't taken yet: the CLI takes it as its next
    /// turn, which this turn carries on with; kept to end the turn with if it never does (by `JOIN_WAIT`)
    pub held: Option<(Effect, Instant)>,
    /// the text being written now, sent as live frames (ADR-0221 §2)
    live_text: wisp_runtime_core::live::Live,
}

/// `lines` with the task's secrets hidden: the one place a run's output enters wisp, so a value it was given never
/// reaches the parser, a step, a row, the stream or a log (ADR-0190).
fn hidden(redact: &[Arc<dyn wisp_runtime_api::points::Redact>], sid: &str, mut lines: Vec<String>) -> Vec<String> {
    for r in redact {
        for line in &mut lines {
            if let Some(h) = r.redact(sid, line) {
                *line = h;
            }
        }
    }
    lines
}

fn take_lines(buf: &mut Vec<u8>, data: &[u8], last: bool) -> Vec<String> {
    buf.extend_from_slice(data);
    let mut lines = Vec::new();
    let mut start = 0;
    while let Some(i) = buf[start..].iter().position(|&b| b == b'\n') {
        let end = start + i;
        let line = buf[start..end].strip_suffix(b"\r").unwrap_or(&buf[start..end]);
        lines.push(String::from_utf8_lossy(line).into_owned());
        start = end + 1;
    }
    buf.drain(..start);
    if last && !buf.is_empty() {
        lines.push(String::from_utf8_lossy(buf).into_owned());
        buf.clear();
    }
    lines
}

impl Runtime {
    pub(crate) async fn drive(
        self: Arc<Self>,
        first: Driven,
        driver: Box<dyn RunDriver>,
        mut p: Process,
        ctl: mpsc::UnboundedReceiver<Ctl>,
    ) {
        let sys = ProcSys::new(self.proc.clone());
        let mut turn = Some((first, driver, ctl));
        while let Some((run, mut driver, mut ctl)) = turn.take() {
            let mut d = self.new_drive(&run.sid, &run.tid).await;
            let ended = self.drive_turn(&mut d, &mut *driver, &p.handle, &mut p.rx, &mut ctl, &sys, &run).await;
            if ended == Ended::LetGo
                && d.parkable
                && d.joined.is_empty()
                && run.run.keep_running
                && (run.run.talk || self.keep_running())
                && p.handle.running()
                && self.warm.may_park(&d.sid)
            {
                self.publish(&mut d, true);
                d.coal.flush().await;
                self.env_remember(&d.sid, &d.head.env_values);
                drop(driver);
                turn = self.park(run, &mut p).await.map(|r| {
                    if let Err(err) = p.handle.write(r.bytes) {
                        tracing::warn!(task = %r.run.sid, %err, "runtime: the prompt didn't reach the parked CLI");
                    }
                    (r.run, r.driver, r.ctl)
                });
                if turn.is_none() {
                    // let go while parked (or it exited): stdin closed first, so a CLI that ends on EOF ends cleanly
                    p.handle.close_stdin();
                    if p.handle.running() {
                        let _ = p.handle.kill().await;
                    }
                    let _ = p.handle.exited().await;
                }
                continue;
            }
            self.wind_down(d, &mut *driver, &p.handle, &sys).await;
        }
    }

    /// A turn's drive state, its activity seq and the .env values its task's earlier turns read.
    async fn new_drive(&self, sid: &str, tid: &str) -> Drive {
        let seq = self.repo.next_seq(sid).await.unwrap_or(1);
        // the .env values the task's earlier turns read (ADR-0050); a store that can't say is read again next turn
        let known = self.env_known(sid).await.unwrap_or_else(|e| {
            tracing::warn!(task = %sid, error = %e, "runtime: the task's earlier .env reads are unknown to this turn");
            wisp_runtime_core::activity::EnvValues::default()
        });
        Drive {
            sid: sid.to_owned(),
            tid: tid.to_owned(),
            // a turn's steps name their clipped outputs' whole text, kept in the store's blobs (`keep_full`)
            head: Head { keep_full: true, ..Head::seeded(known) },
            seq,
            coal: self.coalescer(),
            finished: false,
            kept: None,
            pending: Vec::new(),
            published: Instant::now(),
            out: Vec::new(),
            err: Vec::new(),
            stderr: String::new(),
            row_label: None,
            row_at: Instant::now(),
            redact: self.host.redactors(),
            parkable: false,
            joined: Vec::new(),
            held: None,
            live_text: wisp_runtime_core::live::Live::new(tid),
        }
    }

    /// ADR-0183: the turn landed and its process waits for the task's next turn. Its run is released (which may start a
    /// queued follow-up, handed to it at once). The next turn, or None when it was let go or exited meanwhile.
    async fn park(self: &Arc<Self>, run: Driven, p: &mut Process) -> Option<crate::warm::Resume> {
        let (tx, mut next) = mpsc::channel(1);
        let Driven { sid, agent, run, .. } = run;
        // a call's agent stays for the length of the call (ADR-0242)
        let (talks, since, mut waits) = (run.talk, self.now(), true);
        self.warm.put(&sid, crate::warm::Parked::new(agent, run, p.pid, p.ended.clone(), tx), self.keep_running_max());
        // marked Done or archived while its turn ended: that write's let-go may have come before the park
        // (a call's agent is Done after each answer: only archiving it, which hanging up does, lets it go)
        let done = |s: &wisp_runtime_api::model::Session| s.state == wisp_runtime_api::model::SessionState::Done && !s.talks();
        if self.repo.session(&sid).await.is_ok_and(|s| done(&s) || s.archived) {
            self.warm.drop_if(&sid, p.pid);
        }
        tracing::debug!(task = %sid, pid = p.pid, "runtime: its process waits for the next turn");
        self.release_run(&sid).await;
        loop {
            // looked at again each minute, so a limit changed meanwhile counts
            let left = if talks { None } else { self.keep_running_ms().map(|ms| since + ms - self.now()) };
            let look = left.unwrap_or(LOOK_AGAIN).clamp(0, LOOK_AGAIN).unsigned_abs();
            tokio::select! {
                () = self.clock.sleep(look), if waits => if left.is_some_and(|l| l <= LOOK_AGAIN) {
                    // out of the pool, `next` closes; a turn already on its way to it is still taken
                    tracing::info!(task = %sid, "runtime: its process waited runtime.keepRunningFor: it goes");
                    waits = false;
                    self.warm.drop_if(&sid, p.pid);
                },
                o = p.rx.recv() => if o.is_none() {
                    // it exited while parked: nothing to finish, its entry goes
                    self.warm.drop_if(&sid, p.pid);
                    return None;
                },
                r = next.recv() => return r,
            }
        }
    }

    /// One turn's lines through its driver, until its process exits or, its result in, it is let go: at once when it
    /// stays for the next turn (`keep`), else after `LINGER`.
    #[allow(clippy::too_many_arguments)]
    async fn drive_turn(
        self: &Arc<Self>,
        d: &mut Drive,
        driver: &mut dyn RunDriver,
        handle: &ChildHandle,
        rx: &mut mpsc::Receiver<Output>,
        ctl: &mut mpsc::UnboundedReceiver<Ctl>,
        sys: &ProcSys,
        run: &Driven,
    ) -> Ended {
        let keep = run.run.keep_running;
        // an interrupt written in place: past `IN_PLACE_WAIT` with no result, it is stopped as before
        let mut in_place: Option<Instant> = None;
        let mut linger: Option<Instant> = None;
        // when a turn that waits only on the background commands it left running gives up on them (the kernel's clock,
        // `runtime.backgroundWait` after the answer that left it waiting, however quiet the CLI is meanwhile): wisp
        // stops them, its answer is the one it gave, and the queue behind it goes on
        let mut wait_until: Option<i64> = None;
        loop {
            let wait_ms = wait_until.map_or(0, |at| u64::try_from(at - self.now()).unwrap_or(0));
            tokio::select! {
                o = rx.recv() => match o {
                    Some(o) => {
                        let (buf, stderr) = if o.stream == Stream::Stderr { (&mut d.err, true) } else { (&mut d.out, false) };
                        for line in hidden(&d.redact, d.sid.as_str(), take_lines(buf, &o.data, false)) {
                            let input = if stderr { ParserInput::Stderr(&line) } else { ParserInput::Stdout(&line) };
                            if stderr {
                                d.stderr.push_str(&line);
                                d.stderr.push('\n');
                            }
                            let out = self.feed(driver, input, sys).await;
                            if self.apply(d, out, handle).await && linger.is_none() {
                                linger = Some(Instant::now() + linger_for(keep, d));
                                // ADR-0217: a CLI whose input stayed open only for follow-ups to join reads no more
                                if run.run.join && !keep {
                                    handle.close_stdin();
                                }
                            }
                        }
                        // armed once, when it starts waiting: a watcher's silence, or its CLI's chatter, moves nothing
                        wait_until = (!d.finished && d.head.waits_on_shell()).then(|| wait_until.unwrap_or_else(|| self.now() + self.background_wait_ms()));
                    }
                    None => return Ended::Exited,
                },
                () = self.clock.sleep(wait_ms), if wait_until.is_some() => {
                    wait_until = None;
                    if !d.finished && d.head.waits_on_shell() {
                        tracing::info!(task = %d.sid, "runtime: its background commands ran past runtime.backgroundWait: wisp stops them and the turn ends with its answer");
                        let effect = activity::exit_without_result(&mut d.head);
                        self.publish(d, true);
                        self.finish(d, effect).await;
                        linger.get_or_insert_with(|| Instant::now() + linger_for(keep, d));
                    }
                }
                () = tokio::time::sleep_until(d.held.as_ref().map_or_else(Instant::now, |h| h.1)), if d.held.is_some() && !d.finished => {
                    // ADR-0217: the CLI never took the follow-up after its answer: the turn ends with that answer, the
                    // process goes, and the follow-up goes back to the queue
                    tracing::info!(task = %d.sid, "runtime: the CLI didn't take the follow-up after its answer: the turn ends");
                    if let Some((e, _)) = d.held.take() {
                        self.finish(d, e).await;
                    }
                    linger.get_or_insert_with(|| Instant::now() + LINGER);
                }
                () = tokio::time::sleep_until(in_place.unwrap_or_else(Instant::now)), if in_place.is_some() && !d.finished => {
                    in_place = None;
                    tracing::info!(task = %d.sid, "runtime: the CLI didn't end its turn on the interrupt: it is stopped");
                    let out = self.feed(driver, ParserInput::Stop, sys).await;
                    let asked = out.stop.is_some();
                    self.apply(d, out, handle).await;
                    if !asked {
                        let _ = handle.kill().await;
                    }
                }
                c = ctl.recv() => match c {
                    // the turn's answer is in: the follow-up waits in `joining`, which the run's release queues first
                    Some(Ctl::Join(_) | Ctl::Release) if d.finished => return Ended::LetGo,
                    Some(Ctl::Join(item)) => {
                        if in_place.is_none() && handle.running() {
                            self.join_turn(d, handle, driver, sys, *item).await;
                        }
                    }
                    // a CLI with a follow-up it hasn't taken would run it after the interrupt: it is stopped instead
                    Some(Ctl::Interrupt) if in_place.is_none() && !d.finished && run.interrupt.is_some() && handle.running() && d.joined.is_empty() => {
                        // ADR-0183: the CLI ends its turn and stays for the follow-up that interrupted it
                        if let Some(b) = &run.interrupt
                            && handle.write(b.clone()).is_ok()
                        {
                            if let Some(l) = self.live.lock().unwrap_or_else(std::sync::PoisonError::into_inner).get_mut(&d.sid) {
                                l.in_place = true;
                            }
                            in_place = Some(Instant::now() + IN_PLACE_WAIT);
                        }
                    }
                    Some(Ctl::Stop | Ctl::Interrupt) => {
                        let out = self.feed(driver, ParserInput::Stop, sys).await;
                        let asked = out.stop.is_some();
                        self.apply(d, out, handle).await;
                        if !asked {
                            let _ = handle.kill().await;
                        }
                    }
                    Some(Ctl::Release) | None => {}
                },
                () = tokio::time::sleep_until(linger.unwrap_or_else(Instant::now)), if linger.is_some() => return Ended::LetGo,
                () = tokio::time::sleep_until(d.published + PUBLISH_EVERY), if !d.pending.is_empty() => self.publish(d, true),
                () = tokio::time::sleep_until(d.row_at + ROW_EVERY), if !d.finished && self.row_stale(d) => self.refresh_row(d),
            }
            // the first step shows at once: until then the row says Working
            if d.row_label.is_none() && !d.finished && self.row_stale(d) {
                self.refresh_row(d);
            }
        }
    }

    /// The process is gone or let go: its last words, then the turn ends (if it hasn't) and the run is
    /// released, which starts the next queued follow-up.
    async fn wind_down(self: &Arc<Self>, mut d: Drive, driver: &mut dyn RunDriver, handle: &ChildHandle, sys: &ProcSys) {
        for line in hidden(&d.redact, d.sid.as_str(), take_lines(&mut d.out, &[], true)) {
            let out = self.feed(driver, ParserInput::Stdout(&line), sys).await;
            self.apply(&mut d, out, handle).await;
        }
        // stderr's last line too, when the CLI left it without a newline: its refusal or its error is often just that
        for line in hidden(&d.redact, d.sid.as_str(), take_lines(&mut d.err, &[], true)) {
            d.stderr.push_str(&line);
            d.stderr.push('\n');
            let out = self.feed(driver, ParserInput::Stderr(&line), sys).await;
            self.apply(&mut d, out, handle).await;
        }
        if d.finished && handle.running() {
            let _ = handle.kill().await;
        }
        let exit = handle.exited().await;
        let stopping =
            self.live.lock().unwrap_or_else(std::sync::PoisonError::into_inner).get(&d.sid).is_some_and(|l| l.stopping || l.interrupting);
        let tail: String = d.stderr.chars().rev().take(STDERR_TAIL).collect::<Vec<_>>().into_iter().rev().collect();
        let exit =
            Exit { code: exit.code, signal: exit.signal, stderr: tail.trim().to_owned(), stopped: stopping, stop_requested: stopping };
        // ADR-0217: it exited after an answer, before it took the follow-up: that answer ends the turn
        if !d.finished
            && let Some((e, _)) = d.held.take()
        {
            self.finish(&mut d, e).await;
        }
        if !d.finished {
            let out = self.feed(driver, ParserInput::Exit(&exit), sys).await;
            self.apply(&mut d, out, handle).await;
        }
        if !d.finished {
            let effect = if exit.stderr.is_empty() || stopping {
                activity::exit_without_result(&mut d.head)
            } else {
                Effect::Finish {
                    text: exit.stderr.clone(),
                    is_error: true,
                    stopped: false,
                    stats: None,
                    auth_failed: false,
                    stop_reason: String::new(),
                }
            };
            self.finish(&mut d, effect).await;
        }
        self.publish(&mut d, true);
        // the shared buffer stays open for the other turns: this one's last lines commit now
        d.coal.flush().await;
        self.env_remember(&d.sid, &d.head.env_values);
        self.unjoin(&mut d);
        self.release_run(&d.sid).await;
        self.peeked(&d.tid);
    }

    async fn feed(&self, driver: &mut dyn RunDriver, input: ParserInput<'_>, sys: &ProcSys) -> ParserOutput {
        let mut out = ParserOutput::default();
        driver.on(input, self.now(), sys, &mut out).await;
        out
    }

    /// One driver answer: events into the head and log, stdin writes, a stop. true: the turn just ended.
    async fn apply(self: &Arc<Self>, d: &mut Drive, out: ParserOutput, handle: &ChildHandle) -> bool {
        for w in out.writes {
            let _ = handle.write(w);
        }
        if out.close_stdin {
            handle.close_stdin();
        }
        match out.stop {
            Some(StopHow::Interrupt) => {
                let _ = handle.signal(wisp_proc::Signal::Int, true);
            }
            Some(StopHow::Terminate) => {
                let _ = handle.kill().await;
            }
            None => {}
        }
        let mut ended = false;
        let mut now = false;
        let mut frames = Vec::new();
        for ev in &out.events {
            if d.finished {
                break;
            }
            if let wisp_runtime_api::harness::HarnessEvent::UserMessage { text } = ev {
                join::took(d, text);
            }
            match activity::apply(&mut d.head, ev) {
                Effect::Append(a) => {
                    // a tool's result is something to read now (and the next step waits on it): no window
                    now |= matches!(a, Activity::ToolOutput { .. } | Activity::ToolError { .. } | Activity::Tool { output: Some(_), .. });
                    self.keep_full(&d.sid, d.head.take_full());
                    // a thought stored while the answer is already being written (Claude Code stores a hidden thought
                    // late) doesn't end the answer's live block: it streams on (QA r2 desktop #5)
                    let late_thought = matches!(a, Activity::Thinking { .. }) && d.live_text.writing() == Some(false);
                    let step = self.append(d, a);
                    d.pending.push(step);
                    // any other stored step ends the block written live: the whole prose or thought, or the call that
                    // came after it (a harness whose thought is stored without its text, Codex's)
                    if !late_thought {
                        frames.extend(d.live_text.end(&d.head.env_values.0));
                    }
                }
                Effect::Live { text, thinking } => {
                    // `after`: the last step stored; the block's own step comes after it
                    frames.extend(d.live_text.delta(&text, thinking, d.seq.saturating_sub(1), &d.head.env_values.0));
                }
                Effect::Waiting(a) => {
                    now = true;
                    let step = self.append(d, a);
                    d.pending.push(step);
                }
                Effect::Limits(limits) => self.limits(d, limits),
                // ADR-0217: an answer before the CLI took a follow-up written to it: it runs that next, in this turn
                e @ Effect::Finish { is_error: false, stopped: false, .. } if !d.joined.is_empty() => {
                    d.held = Some((e, Instant::now() + join::JOIN_WAIT));
                }
                e @ Effect::Finish { .. } => {
                    frames.extend(d.live_text.end(&d.head.env_values.0));
                    self.publish(d, true);
                    self.finish(d, e).await;
                    ended = true;
                }
                Effect::Context(patch) if self.peeking(&d.tid) => {
                    let (rt, sid, tid) = (self.clone(), d.sid.clone(), d.tid.clone());
                    self.host.spawn(Box::pin(async move { rt.merge_context(&sid, &tid, &patch).await }));
                }
                Effect::Context(_) | Effect::Billing(_) | Effect::None => {}
            }
            if let Some(id) = d.head.resume_id.clone() {
                self.resumable(&d.sid, &id);
                if !d.finished && d.kept.as_ref() != Some(&id) {
                    d.kept = Some(id.clone());
                    let (rt, sid, tid) = (self.clone(), d.sid.clone(), d.tid.clone());
                    self.host.spawn(Box::pin(async move { rt.keep_conversation(&sid, &tid, &id).await }));
                }
            }
        }
        // one splice per batch of deltas (a read's worth), not one per delta
        frames.extend(d.live_text.take(&d.head.env_values.0));
        if !frames.is_empty() {
            self.host.live(&d.sid, &frames);
        }
        self.live_changes(d);
        if now && !d.finished {
            d.coal.step().await;
        }
        self.publish(d, false);
        ended
    }

    /// The runtime's one activity buffer, made on first use (inside the server's tokio runtime, for its timer).
    pub(crate) fn coalescer(&self) -> Coalescer {
        self.coal
            .get_or_init(|| {
                Coalescer::new(&self.repo.store, CoalescerOptions { interval_ms: ACTIVITY_WINDOW_MS, ..CoalescerOptions::default() })
            })
            .clone()
    }

    /// A clipped output's whole text into the store's blobs (once per content), held by its task (`runtime.session`, let
    /// go when the task is deleted): off the event loop, as a screenshot is. `runtime.fullOutput` reads it back.
    fn keep_full(&self, sid: &str, texts: Vec<String>) {
        for text in texts {
            let (store, owner) = (self.repo.store.clone(), (crate::full_output::FULL_OWNER.to_owned(), sid.to_owned()));
            self.host.spawn(Box::pin(async move {
                if let Err(e) = store.put_blob(text.into_bytes(), Some(owner)).await {
                    tracing::warn!(error = %e, "keeping a step's whole output");
                }
            }));
        }
    }

    fn append(&self, d: &mut Drive, a: Activity) -> Step {
        let t = self.now();
        let step = Step { seq: self.alloc_seq_now(&d.sid, d.seq), t, activity: a };
        d.seq = step.seq + 1;
        if let Ok(row) = rows::event_row(&d.sid, &d.tid, step.seq, t, &step.activity) {
            let _ = d.coal.append("event", vec![row]);
        }
        if let Activity::Tool { label, hide, .. } = &step.activity
            && let Some(l) = self.live.lock().unwrap_or_else(std::sync::PoisonError::into_inner).get_mut(&d.sid)
        {
            // the list row's live line: never a .env value it quotes (ADR-0050)
            l.label = Some(hide.get("label").map_or_else(|| label.clone(), |h| wisp_envmask::mask_spans(label, h)));
        }
        step
    }

    /// The run's live line differs from what its row was last written with.
    fn row_stale(&self, d: &Drive) -> bool {
        let l = self.live.lock().unwrap_or_else(std::sync::PoisonError::into_inner).get(&d.sid).and_then(|l| l.label.clone());
        l.is_some() && l != d.row_label
    }

    /// Rewrites the task's row with the run's live line (the list says what the agent does, not Starting up for the
    /// whole turn). Updates the in-memory list row at once and buffers `/summary/live` on the shared activity
    /// coalescer (ADR-0083), so it rides the window's commit instead of opening a transaction of its own.
    fn refresh_row(&self, d: &mut Drive) {
        let Some(label) = self.live_label(&d.sid) else { return };
        d.row_label = Some(label.clone());
        d.row_at = Instant::now();
        {
            let mut list = self.lock_list();
            let Some(sum) = list.get_mut(&d.sid).filter(|s| s.state == wisp_runtime_api::model::SessionState::Running) else {
                return;
            };
            Arc::make_mut(sum).live.clone_from(&label);
        }
        let _ = d.coal.patch(
            "session",
            d.sid.as_str(),
            vec![wisp_store::PatchOp::Replace { path: "/summary/live".into(), value: serde_json::Value::String(label) }],
        );
    }

    /// Publishes the pending steps when `now`, or when the last batch is old enough.
    fn publish(&self, d: &mut Drive, now: bool) {
        if d.pending.is_empty() || (!now && d.published.elapsed() < PUBLISH_EVERY) {
            return;
        }
        d.published = Instant::now();
        // what the turn read so far, known to the task now: a /btw or a row written mid-turn masks it too (ADR-0050)
        self.env_remember(&d.sid, &d.head.env_values);
        let items = std::mem::take(&mut d.pending);
        self.host.emit(Emitted::Activity(TurnActivity { session_id: d.sid.as_str().into(), turn_id: d.tid.as_str().into(), items }));
    }

    fn limits(&self, d: &Drive, limits: serde_json::Value) {
        let agent = self.lock_list().get(&d.sid).map(|s| s.agent.clone()).unwrap_or_default();
        // the run's account: a second account's windows are its own, never the CLI's own login's
        let account = self.live.lock().unwrap_or_else(std::sync::PoisonError::into_inner).get(&d.sid).and_then(|l| l.account.clone());
        self.host.emit(Emitted::Limits(TurnLimits {
            session_id: d.sid.as_str().into(),
            turn_id: d.tid.as_str().into(),
            agent,
            account,
            limits,
        }));
    }

    /// The running turn's newly changed files onto its `Live` (a side discussion's write checks them: `touched`).
    /// The list is the turn's as it is now, not appended to: a failed call takes its change back, so it may shrink
    /// (QA r4: slicing from the count told panicked the drive and hung the turn).
    fn live_changes(&self, d: &mut Drive) {
        if let Some(l) = self.live.lock().unwrap_or_else(std::sync::PoisonError::into_inner).get_mut(&d.sid)
            && (l.changes.len() != d.head.changes.len() || l.changes.iter().zip(&d.head.changes).any(|(a, c)| *a != c.file))
        {
            l.changes = d.head.changes.iter().map(|c| c.file.clone()).collect();
        }
    }

    fn resumable(&self, sid: &str, id: &str) {
        if let Some(l) = self.live.lock().unwrap_or_else(std::sync::PoisonError::into_inner).get_mut(sid) {
            l.resumable = true;
            if l.talk.as_deref() != Some(id) {
                l.talk = Some(id.to_owned());
            }
            if !l.stopping
                && !l.interrupting
                && !l.finished
                && self.pending_interrupt.lock().unwrap_or_else(std::sync::PoisonError::into_inner).remove(sid)
            {
                l.interrupting = true;
                let _ = l.ctl.send(Ctl::Interrupt);
            }
        }
    }
}
