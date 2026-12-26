//! A task's harness process kept between its turns (ADR-0183, `runtime.keepRunning`): once a turn landed cleanly, its
//! drive parks the CLI here instead of letting it go, and the task's next turn is written to it (`Harness::next_turn`)
//! instead of spawning a new one. Done, archive, delete, a scheduled wake, a run it can't take, and more than
//! `runtime.keepRunningMax` parked processes let one go: its entry leaves the map, which ends its drive's wait, and the
//! drive ends the process. One that waited `runtime.keepRunningFor` minutes goes too.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use tokio::sync::{mpsc, watch};
use tokio::time::Instant;
use wisp_runtime_api::RunDriver;
use wisp_runtime_api::harness::HarnessRun;

use crate::drive::Driven;
use crate::run::Ctl;

/// The switch (on unless switched off: ADR-0243).
pub const KEEP_RUNNING: &str = "runtime.keepRunning";
/// How many processes may be parked at once (each holds a CLI's memory: Claude Code takes 200–400 MB). Its default goes by
/// this computer's memory (`max_for`).
pub const KEEP_RUNNING_MAX: &str = "runtime.keepRunningMax";
/// The minutes a parked process waits for its task's next turn (0: no limit).
pub const KEEP_RUNNING_FOR: &str = "runtime.keepRunningFor";
pub const DEFAULT_MINUTES: i64 = 10;

/// How many processes this much memory keeps unless the user says: one per 8 GB, 8 at most, and 3 where the OS doesn't say.
pub fn max_for(memory: u64) -> usize {
    const EACH: u64 = 8 << 30;
    if memory == 0 { 3 } else { usize::try_from(memory.div_ceil(EACH)).unwrap_or(8).clamp(1, 8) }
}

/// The next turn handed to a parked process's drive.
pub(crate) struct Resume {
    pub run: Driven,
    pub driver: Box<dyn RunDriver>,
    pub ctl: mpsc::UnboundedReceiver<Ctl>,
    /// what starts it, written to the process's stdin
    pub bytes: Vec<u8>,
}

/// A process waiting for its task's next turn.
pub(crate) struct Parked {
    /// the harness it runs (`Turn::agent`)
    pub agent: String,
    /// what it was launched with, for `Harness::next_turn`
    pub run: HarnessRun,
    pub pid: u32,
    /// closed when its drive let go (the process is gone): a delete waits on it
    pub ended: watch::Receiver<()>,
    pub tx: mpsc::Sender<Resume>,
    since: Instant,
}

impl Parked {
    pub fn new(agent: String, run: HarnessRun, pid: u32, ended: watch::Receiver<()>, tx: mpsc::Sender<Resume>) -> Self {
        Self { agent, run, pid, ended, tx, since: Instant::now() }
    }
}

/// A harness process wisp spawned, from its spawn until it is gone: working, parked, or let go and on its way out.
#[derive(Clone)]
struct Home {
    task: String,
    pid: u32,
    cwd: PathBuf,
    ended: watch::Receiver<()>,
}

#[derive(Default)]
pub(crate) struct Warm {
    parked: Mutex<HashMap<String, Parked>>,
    /// tasks whose running turn must not be parked: a wake-up was scheduled on them meanwhile
    no_park: Mutex<HashSet<String>>,
    /// the folder each process works in, for `let_go`
    homes: Mutex<Vec<Home>>,
}

impl std::fmt::Debug for Warm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Warm").field("parked", &self.len()).finish_non_exhaustive()
    }
}

impl Warm {
    fn map(&self) -> std::sync::MutexGuard<'_, HashMap<String, Parked>> {
        self.parked.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn len(&self) -> usize {
        self.map().len()
    }

    /// Parks `p` for `task`; past `max`, the one idle longest goes (its drive ends it).
    pub fn put(&self, task: &str, p: Parked, max: usize) {
        let mut m = self.map();
        m.insert(task.to_owned(), p);
        Self::trimmed(&mut m, max, Some(task));
    }

    /// `runtime.keepRunningMax` changed: the ones idle longest go until `max` are left.
    pub fn trim(&self, max: usize) {
        Self::trimmed(&mut self.map(), max, None);
    }

    /// A call's agent neither counts nor goes: it stays for the length of the call (ADR-0242).
    fn trimmed(m: &mut HashMap<String, Parked>, max: usize, newest: Option<&str>) {
        while m.values().filter(|p| !p.run.talk).count() > max.max(1) {
            let idle = m.iter().filter(|(k, p)| Some(k.as_str()) != newest && !p.run.talk);
            let Some(oldest) = idle.min_by_key(|(_, p)| p.since).map(|(k, _)| k.clone()) else {
                break;
            };
            tracing::info!(task = %oldest, "runtime: more parked processes than runtime.keepRunningMax: the idlest goes");
            m.remove(&oldest);
        }
    }

    /// The task's parked process, taken out (dropped, it goes).
    pub fn take(&self, task: &str) -> Option<Parked> {
        self.map().remove(task)
    }

    /// Lets the task's parked process go; what to wait on until it's gone.
    pub fn cool(&self, task: &str) -> Option<watch::Receiver<()>> {
        self.take(task).map(|p| p.ended)
    }

    /// Lets every parked process go (the switch turned off).
    pub fn cool_all(&self) {
        self.map().clear();
    }

    /// The parked entry of `task` is still the process `pid` (it exited while parked: its entry goes).
    pub fn drop_if(&self, task: &str, pid: u32) {
        let mut m = self.map();
        if m.get(task).is_some_and(|p| p.pid == pid) {
            m.remove(task);
        }
    }

    /// A wake-up was scheduled on the task (ADR-0183 §4): its parked process goes, and its running turn isn't parked.
    pub fn scheduled(&self, task: &str, running: bool) {
        self.take(task);
        if running {
            self.no_park.lock().unwrap_or_else(PoisonError::into_inner).insert(task.to_owned());
        }
    }

    /// Whether the task's turn may be parked now (consumes a `scheduled` mark).
    pub fn may_park(&self, task: &str) -> bool {
        !self.no_park.lock().unwrap_or_else(PoisonError::into_inner).remove(task)
    }

    /// `task`'s process `pid` was spawned in `cwd`; `ended` closes when it is gone.
    pub fn spawned(&self, task: &str, pid: u32, cwd: PathBuf, ended: watch::Receiver<()>) {
        let mut all = self.homes.lock().unwrap_or_else(PoisonError::into_inner);
        all.retain(|h| h.ended.has_changed().is_ok());
        all.push(Home { task: task.to_owned(), pid, cwd, ended });
    }

    /// Lets the processes parked in `path` go, and waits (at most `most`) until no process is left there. One whose turn
    /// just ended may not be parked yet, and one already let go may still be exiting: both are waited on.
    pub async fn let_go(&self, path: &str, most: Duration) -> bool {
        let path = real(Path::new(path)).await;
        let all = async {
            loop {
                let homes = self.homes.lock().unwrap_or_else(PoisonError::into_inner).clone();
                let mut left = false;
                for mut h in homes {
                    if h.ended.has_changed().is_err() || !real(&h.cwd).await.starts_with(&path) {
                        continue;
                    }
                    left = true;
                    self.drop_if(&h.task, h.pid);
                    // not parked yet: looked at again
                    let _ = tokio::time::timeout(Duration::from_millis(50), h.ended.changed()).await;
                }
                if !left {
                    return;
                }
            }
        };
        tokio::time::timeout(most, all).await.is_ok()
    }

    /// The (task, pid) of each parked process (This computer lists them as idle).
    pub fn pids(&self) -> Vec<(String, u32)> {
        self.map().iter().map(|(k, p)| (k.clone(), p.pid)).collect()
    }
}

/// `p` as the disk sees it (as given when it can't say).
async fn real(p: &Path) -> PathBuf {
    wisp_proc::canonical(p).await.unwrap_or_else(|_| p.to_owned())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn parked(pid: u32) -> (Parked, mpsc::Receiver<Resume>, watch::Sender<()>) {
        let (tx, rx) = mpsc::channel(1);
        let (etx, erx) = watch::channel(());
        (Parked::new("claude".into(), HarnessRun::default(), pid, erx, tx), rx, etx)
    }

    /// ADR-0183 §4: past `keepRunningMax`, the process idle longest goes (its drive hears its channel close).
    #[tokio::test]
    async fn the_idlest_goes_past_the_cap() {
        let w = Warm::default();
        let (a, mut ra, _ea) = parked(1);
        w.put("a", a, 2);
        tokio::time::sleep(std::time::Duration::from_millis(2)).await;
        let (b, _rb, _eb) = parked(2);
        w.put("b", b, 2);
        tokio::time::sleep(std::time::Duration::from_millis(2)).await;
        let (c, _rc, _ec) = parked(3);
        w.put("c", c, 2);
        assert_eq!(w.len(), 2);
        assert!(w.take("a").is_none(), "the oldest went");
        assert!(ra.recv().await.is_none(), "its drive hears it go");
    }

    /// A lower `keepRunningMax` lets the extra ones go at once, never a call's agent.
    #[test]
    fn a_lower_cap_trims_and_spares_a_call() {
        let w = Warm::default();
        let (mut call, _rc, _ec) = parked(9);
        call.run.talk = true;
        w.put("call", call, 3);
        let kept: Vec<_> = (1..=3u32).map(|n| (n, parked(n))).collect();
        let mut held = Vec::new();
        for (n, (p, r, e)) in kept {
            w.put(&n.to_string(), p, 3);
            held.push((r, e));
        }
        assert_eq!(w.len(), 4, "the call's isn't counted");
        w.trim(1);
        assert_eq!(w.len(), 2);
        assert!(w.take("call").is_some());
    }

    #[test]
    fn the_cap_goes_by_the_computers_memory() {
        let gb = |n: u64| max_for(n << 30);
        assert_eq!([gb(4), gb(8), gb(16), gb(24), gb(32), gb(64), gb(192)], [1, 1, 2, 3, 4, 8, 8]);
        // Linux and Windows say a little less than what is fitted
        assert_eq!(max_for((16 << 30) - (400 << 20)), 2);
        assert_eq!(max_for(0), 3, "unknown");
        assert!(wisp_proc::total_memory() > 1 << 30);
    }

    /// A process that exited while parked leaves only its own entry: a newer one parked under the task stays.
    #[test]
    fn an_exit_drops_only_its_own_entry() {
        let w = Warm::default();
        let (a, _ra, _ea) = parked(7);
        w.put("t", a, 8);
        w.drop_if("t", 6);
        assert_eq!(w.len(), 1);
        w.drop_if("t", 7);
        assert_eq!(w.len(), 0);
    }

    /// A wake-up scheduled mid-turn: that turn isn't parked, and the next one may be again.
    #[test]
    fn a_scheduled_wake_skips_parking_once() {
        let w = Warm::default();
        w.scheduled("t", true);
        assert!(!w.may_park("t"));
        assert!(w.may_park("t"));
    }

    /// A folder about to be removed: the process parked in it goes, one let go a moment before (its task marked Done) and
    /// one parked only now are waited on too, and one in another folder stays.
    #[tokio::test]
    async fn a_folder_to_remove_waits_for_every_process_in_it() {
        const MOST: Duration = Duration::from_secs(10);
        let warm = std::sync::Arc::new(Warm::default());
        let home = |task: &str, p: &Parked, cwd: &str| warm.spawned(task, p.pid, cwd.into(), p.ended.clone());
        let ((a, mut ra, ea), (b, _rb, eb)) = (parked(1), parked(2));
        let ((c, mut rc, ec), (d, _rd, _ed)) = (parked(3), parked(4));
        home("a", &a, "/nowhere/tree/sub");
        home("b", &b, "/nowhere/tree");
        home("c", &c, "/nowhere/tree");
        home("d", &d, "/nowhere/tree-2");
        warm.put("a", a, 8);
        warm.put("b", b, 8);
        warm.put("d", d, 8);
        // b's task was marked Done: out of the map, its process still exiting
        warm.cool("b");
        let gone = tokio::spawn({
            let warm = warm.clone();
            async move { warm.let_go("/nowhere/tree", MOST).await }
        });
        assert!(ra.recv().await.is_none(), "a's drive hears it go");
        drop(ea);
        // c's turn had just ended: it parks only now
        warm.put("c", c, 8);
        assert!(rc.recv().await.is_none(), "c's drive hears it go");
        drop(ec);
        tokio::time::sleep(Duration::from_millis(120)).await;
        assert!(!gone.is_finished(), "b is still exiting");
        drop(eb);
        assert!(gone.await.unwrap(), "every process left");
        assert_eq!(warm.len(), 1, "d, in another folder, stays");
        assert!(!warm.let_go("/nowhere/tree-2", Duration::from_millis(80)).await, "one that doesn't exit is waited on for so long");
    }
}
