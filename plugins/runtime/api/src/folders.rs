//! `runtime.folders@1` (ADR-0183): the harness processes wisp runs in a folder let go of it. wisp.runtime keeps a task's
//! process up between its turns, in the task's folder; whoever removes that folder (wisp.worktrees) asks for this first:
//! Windows refuses to delete a folder a process works in. Additive (2026-12-26).

use wisp_kernel::{BoxFuture, Call, Result as WireResult, Service};

pub trait Folders: Send + Sync + 'static {
    /// Ends the processes waiting for their task's next turn in `path` (or a folder inside it), and returns once they,
    /// and any already on their way out, are gone (or after a bounded wait). The caller has made sure no task works
    /// there: a working one isn't stopped. Needs `runtime:release`.
    fn let_go(&self, call: &Call, path: &str) -> BoxFuture<'static, WireResult<()>>;
}

/// The service contract, requested by contract (`runtime.folders@^1`).
#[derive(Debug)]
pub struct FoldersService;

impl Service for FoldersService {
    const ID: &'static str = "runtime.folders";
    const MAJOR: u32 = 1;
    type Api = dyn Folders;
}
