//! wisp-proc: the kernel's `proc` service (plan §6.1, ADR-0013). Every child process wisp starts goes
//! through it: `which` (PATH, and on Windows PATHEXT, `.cmd` shims and `.ps1` launchers, as v1's
//! server/proc.js), `spawn` on pipes or a PTY (portable-pty), `exec` to completion, and killing a tree
//! so nothing it started survives (gate G12: process groups on Unix, a Job Object per child on Windows).
//!
//! A child may belong to a scope (a plugin's `ctx.scope()`): cancelling the scope kills its tree. However wisp
//! itself ends (a clean stop, or SIGKILL and a crash) its children end too: on Unix a guard process ends their
//! groups when wisp is gone (guard.rs), on Windows each child's job is created `KILL_ON_JOB_CLOSE` and the child
//! joins it before it runs.
//!
//! The service is a trait object so an install can swap it (the grid's sandboxed spawner, `sim::SimProc`
//! in tests). A plugin gets it with `ctx.service::<wisp_proc::Proc>()`; the binary provides `local()`.
//!
//! The only `unsafe` in wisp lives in `sys/`: each block is one OS call with a `SAFETY:` comment.

mod canon;
mod child;
pub mod contain;
pub mod error;
#[cfg(unix)]
mod guard;
mod heap;
mod index;
mod local;
mod outlive;
mod pipes;
mod pty;
mod remove;
pub mod resolve;
pub mod sim;
mod sys;
mod tree;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

pub use canon::{
    canonical, canonical_blocking, plain_path, plain_path_blocking, plain_str, plain_str_blocking, spell_out_with, strip_verbatim,
    within_blocking, within_with, without_verbatim,
};
pub use child::{Child, ChildControl, ChildHandle};
pub use tokio_util::sync::CancellationToken as Scope;

/// The same type as `wisp_kernel::BoxFuture`, named here so this crate needs no wisp crate.
pub type BoxFuture<'a, T> = std::pin::Pin<Box<dyn std::future::Future<Output = T> + Send + 'a>>;
pub use error::{ProcError, Result};
pub use heap::{HEAP_ARENAS, HEAP_MMAP_AT, tune_heap};
pub use index::{copy_index, copy_index_blocking};
pub use local::{LocalProc, search_path, set_env, set_path, terminal_command, var, vars};
pub use outlive::{CREATE_BREAKAWAY_FROM_JOB, Jobs, PARENT_JOB_ENV, jobs, outliving_flags};
pub use remove::{remove_tree, remove_tree_blocking};

/// The kernel service plugins ask for: `ctx.service::<Proc>()`.
pub type Proc = Arc<dyn ProcService>;

/// The proc service on this computer.
pub fn local() -> Proc {
    Arc::new(LocalProc::new())
}

/// SIGTERM (SIGHUP for a terminal), then SIGKILL for what is left after this long.
pub const KILL_GRACE: Duration = Duration::from_secs(2);
/// The most `exec` keeps of each stream unless told otherwise.
pub const MAX_EXEC_OUTPUT: usize = 32 * 1024 * 1024;

/// A terminal's size. Set when the PTY is made, before the program's first look (v1: `stty size`
/// said `0 0` when the size came after).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PtySize {
    pub cols: u16,
    pub rows: u16,
}

/// The child's environment: the parent's (unless `clear`), minus `remove`, plus `set`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Env {
    pub clear: bool,
    pub set: Vec<(String, String)>,
    pub remove: Vec<String>,
}

impl Env {
    /// Exactly these variables and nothing inherited.
    pub fn exactly(vars: impl IntoIterator<Item = (String, String)>) -> Self {
        Self { clear: true, set: vars.into_iter().collect(), remove: Vec::new() }
    }
    #[must_use]
    pub fn with(mut self, k: impl Into<String>, v: impl Into<String>) -> Self {
        self.set.push((k.into(), v.into()));
        self
    }
    #[must_use]
    pub fn without(mut self, k: impl Into<String>) -> Self {
        self.remove.push(k.into());
        self
    }
    /// `GIT_OPTIONAL_LOCKS=0` added when `bin` is git and the caller didn't set it: a read wisp makes
    /// (status, diff, a watcher's refresh) must never take `index.lock` from the user's own `git commit`.
    /// Only optional locks go; a write still takes the locks it needs.
    #[must_use]
    pub fn for_program(mut self, bin: &str) -> Self {
        if is_git(bin) && !self.set.iter().any(|(k, _)| k == GIT_OPTIONAL_LOCKS) {
            self.set.push((GIT_OPTIONAL_LOCKS.to_owned(), "0".to_owned()));
        }
        self
    }
    /// The variables the child sees, given the parent's.
    pub fn resolve(&self, parent: impl IntoIterator<Item = (String, String)>) -> Vec<(String, String)> {
        let mut out: Vec<(String, String)> = if self.clear { Vec::new() } else { parent.into_iter().collect() };
        out.retain(|(k, _)| !self.remove.iter().any(|r| r == k));
        for (k, v) in &self.set {
            out.retain(|(x, _)| x != k);
            out.push((k.clone(), v.clone()));
        }
        out
    }
}

pub const GIT_OPTIONAL_LOCKS: &str = "GIT_OPTIONAL_LOCKS";

/// Whether a program is git, by its file name (`git`, `/usr/bin/git`, `C:\\…\\git.exe`).
pub fn is_git(bin: &str) -> bool {
    let name = bin.rsplit(['/', '\\']).next().unwrap_or(bin);
    name.eq_ignore_ascii_case("git") || name.eq_ignore_ascii_case("git.exe")
}

#[derive(Debug, Clone, Default)]
pub struct SpawnOpts {
    /// the folder it runs in; a missing folder fails the spawn (portable-pty would quietly use $HOME)
    pub cwd: Option<PathBuf>,
    pub env: Env,
    /// on a terminal of this size (stdout and stderr are the one terminal stream)
    pub pty: Option<PtySize>,
    /// stdin is `/dev/null` (pipes only; a PTY always has input)
    pub no_stdin: bool,
    /// cancelling it kills the child's tree (a plugin's scope, a request's)
    pub scope: Option<CancellationToken>,
    /// SIGTERM → SIGKILL grace for `kill()` and the scope; `KILL_GRACE` when `None`
    pub grace: Option<Duration>,
    /// Windows: pass args as written (already quoted for cmd.exe)
    pub verbatim: bool,
    /// Windows, `spawn_detached`: leave every job around wisp, the one it was started in too (the desktop shell's,
    /// which ends everything in it when the app quits). Only the update's relaunch helper asks: it stops wisp, the
    /// app quits with it, and the helper must still be there to install and start the new one. Without it a detached
    /// start leaves wisp's own nursery only when that's the one job there is ([`outliving_flags`]).
    pub leave_every_job: bool,
}

#[derive(Debug, Clone, Default)]
pub struct ExecOpts {
    pub cwd: Option<PathBuf>,
    pub env: Env,
    /// written to stdin, which is then closed
    pub input: Option<Vec<u8>>,
    /// the tree is killed (SIGKILL) after this long; `timed_out` says so
    pub timeout: Option<Duration>,
    /// bytes kept of stdout and of stderr each; `MAX_EXEC_OUTPUT` when 0
    pub max_output: usize,
    pub scope: Option<CancellationToken>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Stream {
    Stdout,
    Stderr,
}

/// Bytes the child wrote. On a PTY everything is `Stdout`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Output {
    pub stream: Stream,
    pub data: Vec<u8>,
}

/// How a child ended: an exit code, or the signal that ended it (`"SIGTERM"`).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Exit {
    pub code: Option<i32>,
    pub signal: Option<String>,
}

impl Exit {
    pub fn success(&self) -> bool {
        self.code == Some(0)
    }
    /// v1's shell convention: the code, else 128 + the signal's number (129 for SIGHUP).
    pub fn shell_code(&self) -> i32 {
        self.code.unwrap_or_else(|| 128 + self.signal.as_deref().and_then(signal_number).unwrap_or(1))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExecResult {
    pub exit: Exit,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub timed_out: bool,
    /// more was written than `max_output` kept
    pub truncated: bool,
}

impl ExecResult {
    pub fn stdout_text(&self) -> String {
        String::from_utf8_lossy(&self.stdout).into_owned()
    }
    pub fn stderr_text(&self) -> String {
        String::from_utf8_lossy(&self.stderr).into_owned()
    }
}

/// What a tree kill reached: processes signalled, and how many were still there at the end (0 = G12).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct KillReport {
    pub signalled: usize,
    pub survivors: usize,
}

/// The signals wisp sends. `Int` is a key press (^C) for the tree; Windows maps every ending one to
/// `TerminateJobObject`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Signal {
    Term,
    Kill,
    Int,
    Hup,
}

/// `"SIGTERM"` (or `"TERM"`) → its number on this OS.
pub fn signal_number(name: &str) -> Option<i32> {
    sys::signal_number(name)
}

/// The proc service. Every method is cheap to call from async code: blocking work runs off the
/// runtime's workers.
pub trait ProcService: Send + Sync + 'static {
    /// `bin` on PATH (`env`'s PATH when given), as the platform finds it, or `None`.
    fn which(&self, bin: &str, env: Option<Vec<(String, String)>>) -> BoxFuture<'static, Option<PathBuf>>;
    /// Starts `bin args`. A missing program is `Err(ProcError::NotFound)`, never a panic.
    fn spawn(&self, bin: &str, args: &[String], opts: SpawnOpts) -> Result<Child>;
    /// Runs to completion, keeping what it printed (up to `max_output` per stream).
    fn exec(&self, bin: &str, args: &[String], opts: ExecOpts) -> BoxFuture<'static, Result<ExecResult>>;
    /// A program on its own (a terminal app): its own session, no pipes, never killed with wisp.
    fn spawn_detached(&self, bin: &str, args: &[String], opts: SpawnOpts) -> Result<u32>;
    /// Children started and not yet exited.
    fn live(&self) -> usize;
    /// Kills every live tree side by side (one grace period, not one per child). On shutdown.
    fn kill_all(&self, grace: Duration) -> BoxFuture<'static, ()>;
}

/// Output channel depth: a slow reader holds the child back (backpressure) instead of growing a buffer.
pub(crate) const OUTPUT_DEPTH: usize = 64;

pub(crate) fn output_channel() -> (mpsc::Sender<Output>, mpsc::Receiver<Output>) {
    mpsc::channel(OUTPUT_DEPTH)
}

/// macOS: each pid's `phys_footprint` (what Activity Monitor shows as Memory), from one syscall per pid.
/// Pids that are gone or another user's are left out; elsewhere the map is empty (keep RSS).
pub fn footprints(pids: &[u32]) -> std::collections::HashMap<u32, u64> {
    pids.iter().filter_map(|&p| sys::footprint(p).map(|b| (p, b))).collect()
}

/// `sig` to one process that isn't a child of this service (This Mac's Stop on a left-behind process).
/// Refuses pid 0, 1 and wisp itself. Windows: Term and Kill end it, others are unsupported.
pub fn signal_pid(pid: u32, sig: Signal) -> Result<()> {
    if pid == std::process::id() {
        return Err(ProcError::Unsupported("signalling wisp itself"));
    }
    let gone = |e: std::io::Error| if no_such_process(e.raw_os_error(), cfg!(windows)) { ProcError::Exited } else { ProcError::Io(e) };
    #[cfg(unix)]
    {
        sys::signal_pid(pid, pipes::sig_number(sig)).map_err(gone)
    }
    #[cfg(windows)]
    {
        match sig {
            Signal::Term | Signal::Kill | Signal::Hup => sys::terminate_pid(pid, 1).map_err(gone),
            Signal::Int => Err(ProcError::Unsupported("SIGINT on Windows")),
        }
    }
}

/// [`signal_pid`], only when `pid` is still the process seen earlier: its start (`ProcInfo::start`) is `start`. A pid
/// that is gone, a zombie, or another process's now (the OS handed it out again since) is `Exited`, never signalled.
/// A start of 0 on either side (unknown) checks only that the pid is running. One process-table read.
pub fn signal_if_same(pid: u32, start: u64, sig: Signal) -> Result<()> {
    // signal_pid's own refusals (pid 0, 1, wisp itself), whatever the table says
    if pid <= 1 || pid == std::process::id() {
        return signal_pid(pid, sig);
    }
    let same = sys::processes()?.iter().any(|p| p.pid == pid && !p.zombie && (start == 0 || p.start == 0 || p.start == start));
    if !same {
        return Err(ProcError::Exited);
    }
    signal_pid(pid, sig)
}

/// The OS's "no such process": `ESRCH` on Unix; on Windows `OpenProcess` answers a pid that isn't
/// running with `ERROR_INVALID_PARAMETER` (87, "The parameter is incorrect").
const fn no_such_process(code: Option<i32>, windows: bool) -> bool {
    const ESRCH: i32 = 3;
    const ERROR_INVALID_PARAMETER: i32 = 87;
    matches!((code, windows), (Some(ESRCH), false) | (Some(ERROR_INVALID_PARAMETER), true))
}

/// Is `pid` still running (not a zombie)? One process-table read.
pub fn pid_alive(pid: u32) -> bool {
    sys::processes().is_ok_and(|t| t.iter().any(|p| p.pid == pid && !p.zombie))
}

/// Files and connections a server may hold at once. macOS starts an app with 256: a few windows, terminals and agents
/// reach it, and then every new connection is turned away. macOS takes no more than 10,240.
pub const OPEN_FILES: u64 = 10_240;

/// Raises this process's open-file limit to [`OPEN_FILES`] where its hard limit allows. What it is now.
pub fn raise_open_files() -> std::io::Result<u64> {
    sys::raise_open_files(OPEN_FILES)
}

/// Hands the heap's free pages back to the OS where the allocator keeps them (glibc, ADR-0084): a long-lived server
/// calls it once a burst of big reads is over. False when nothing was released or there is nothing to do (macOS,
/// Windows, musl).
pub fn trim_heap() -> bool {
    sys::trim_heap()
}

/// This computer's memory in bytes; 0 when the OS doesn't say.
pub fn total_memory() -> u64 {
    sys::total_memory()
}

/// Keeps processes of the same user out of this one's memory where the OS can (Linux: not dumpable, so no ptrace and
/// no `/proc/<pid>/mem`): a BYOC sandbox's wisp holds its bearer and its runs' sign-ins (ADR-0192 §3.1). True when
/// taken; false where there is nothing to do.
pub fn not_dumpable() -> bool {
    sys::not_dumpable()
}

/// Call before starting a program that outlives this one (the desktop app, a browser): it then can't hold this
/// process's stdout or stderr, so whoever reads them (a script, a test) sees EOF when this process ends. Windows hands
/// a child every inheritable handle whatever its stdio is; this clears the flag on our own three. Unix: nothing to do.
pub fn keep_std_handles() {
    sys::keep_std_handles();
}

/// Windows (ADR-0070): puts this process in its nursery, a `KILL_ON_JOB_CLOSE` job of its own, so every process it
/// starts from now on (a harness probe, a run, a terminal, an exec plugin, a grid box) is born in a job and ends when
/// this one ends, however it ends: a per-child job is joined only after `CreateProcess` returns, and a server killed
/// in between left that child outside every job, suspended for ever, holding whatever it inherited (CI's log pipe).
/// Call it first thing in a long-lived process that starts others (`wisp serve`). A start meant to outlive it goes
/// through [`spawn_outliving`] or `spawn_detached`, which break away. Unix: nothing (the guard does it, guard.rs).
pub fn nursery() -> std::io::Result<()> {
    sys::nursery()
}

/// Turns Ctrl-C back on for this process when whoever started it turned it off (Windows: a parent started with
/// `CREATE_NEW_PROCESS_GROUP`, as a CI runner does, hands "ignore Ctrl-C" down, and then no handler hears it). For a
/// command that answers Ctrl-C itself (`wisp "task"` attached). Unix: nothing to do.
pub fn take_ctrl_c() {
    sys::take_ctrl_c();
}

/// Spawns `cmd`, a program meant to outlive this process (the desktop app, a browser), outside this process's
/// nursery ([`nursery`]) when that's the only job around it: Windows, with `CREATE_BREAKAWAY_FROM_JOB` added to `flags`
/// (its other creation flags). Inside a job wisp was started in (the desktop shell's, a CI runner's) it stays in it
/// and ends with it ([`outliving_flags`]), as it does when that job refuses breakaway. Its stdio is never this process's
/// ([`keep_std_handles`]). Unix: `cmd.spawn()`.
pub fn spawn_outliving(cmd: &mut std::process::Command, flags: u32) -> std::io::Result<std::process::Child> {
    keep_std_handles();
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        let [first, then] = outliving_flags(flags, jobs(), false);
        cmd.creation_flags(first);
        match cmd.spawn() {
            Err(e) if first != then && e.raw_os_error() == Some(ERROR_ACCESS_DENIED) => {}
            r => return r,
        }
        cmd.creation_flags(then);
    }
    #[cfg(not(windows))]
    let _ = flags;
    cmd.spawn()
}

/// What `CreateProcess` says when a job around this process allows no breakaway.
#[cfg(windows)]
pub(crate) const ERROR_ACCESS_DENIED: i32 = 5;

/// A row of the process table: enough to walk a tree.
pub use sys::ProcInfo;

/// Every process this user can see (pid, parent, group, zombie). Blocking: one table read.
pub fn processes() -> std::io::Result<Vec<ProcInfo>> {
    sys::processes()
}

#[cfg(test)]
mod signal_tests {
    #[test]
    fn a_pid_that_already_ended_is_exited_on_every_os() {
        // the Windows CI failure: Stop on an ended pid said "The parameter is incorrect. (os error 87)"
        assert!(super::no_such_process(Some(87), true));
        assert!(super::no_such_process(Some(3), false));
        assert!(!super::no_such_process(Some(5), true), "access denied stays an error");
        assert!(!super::no_such_process(Some(1), false), "EPERM stays an error");
        assert!(!super::no_such_process(None, true));
    }
}
