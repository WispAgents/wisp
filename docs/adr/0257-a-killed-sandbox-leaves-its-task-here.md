# ADR-0257: A killed sandbox leaves its task here

- Status: accepted
- Date: 2026-12-26
- Source: the owner: when a sandbox is killed, "wisp should keep the logs etc., that's something wisp should handle".
  Extends ADR-0192 and ADR-0203.

## Context

ADR-0203 brings a task home before its sandbox is *deleted*. A sandbox can also go with no warning: out of memory, its
8-hour deadline, a reclaimed instance, someone stopping it in the cloud's console. Then its disk is gone before anything
can be asked of it, and the conversation, the changes and the reason went with it. The task's row stayed in the list
with nothing behind it.

## Decision

1. **A copy is kept here while it runs.** For a task's own sandbox on one of the user's destinations, this computer takes
   what `sandbox.keep` packs (the task with its conversation, its commits, its uncommitted changes) into
   `<plugin dir>/kept/<task>/`. A task that changed or is running is copied every 15 s, a big one less often (at most
   100 KB a second). Each copy replaces the last one whole, so a sandbox killed mid-copy leaves the one before.
   A copy is files only: no second task in the list.
2. **Gone means its provider says so.** One that only stopped answering is left alone. When `probe` says gone, the last
   copy becomes the task here, as ADR-0203 does, and what's left of the sandbox is removed. A reply reopens it in a new
   sandbox on the same destination.
3. **It says why, with the log.** `SandboxProvider::last_words` gives the reason and the last log lines, asked before the
   removal: Docker's exit state and container log, ECS's stopped reason and log stream, a MicroVM's state reason. The log
   is kept beside the copy as `sandbox.log`. A run that was going ends as an error that says why, how old the copy is and
   where the log is. A provider that has neither is simply not quoted.
4. **Always on.** It is not the switch of ADR-0203 (`sandbox.keepTasks`), which is about deleting on purpose. The copy goes
   when the sandbox is deleted without being kept.

## Consequences

- Up to about the last 30 s of a run (a copy every 15 s, and the time to make it; more for a big task) can be missing.
- One killed before its first copy, in its first 15 s or so, leaves its machine in the list as before.
- A grid sandbox needs no copy: its disk stays on the grid, and it wakes with its task.
- A MicroVM has no log to give once it's gone. Its image has no execution role to write one with (ADR-0254).
- `sandbox.keep` clears what earlier ones packed after ten minutes, so a long task doesn't fill its sandbox's disk.

## Edge cases (tested, `plugins/sandbox/host/tests/killed.rs`)

1. Killed mid-run: the task lands once, its run an error with the reason and the log's path; the bundle and patch stay
   for the reopen.
2. Not answering while its provider says it runs: nothing lands, nothing is removed.
3. Killed while it was being copied, its link still open: the provider's word ends the wait, and the copy before lands.
