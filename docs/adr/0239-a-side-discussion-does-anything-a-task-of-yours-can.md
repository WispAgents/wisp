# ADR-0239: A side discussion does anything a task of yours can

- Status: accepted
- Date: 2026-12-25
- Source: owner, 2026-12-25: "a side thread should do anything it wants". Supersedes ADR-0123's points 3 to 5 (its
  writes as proposals) and, for a side discussion, the subagent refusals of ADR-0184 and v1's goal rule.

## Context

A side discussion asked to pass a brief to another task was told "A subagent can't message other tasks", and asked the
user to carry it. It isn't a subagent: the user started it and talks to it. But it has a `parent_id` (the main task),
and most permission checks read `parent_id.is_some()` as "a subagent". So it also couldn't use `wisp_task`, schedule
itself (`resume_later`), change connectors, write Notes, have a goal or subagents of its own, and its pull requests,
runs and saved things went on the main task, which was then the one woken when they ended.

Two limits were on purpose: a write to a file the main task changed became a proposal there (Claude Code only: every
other harness wrote it), and its prompt told it not to commit, push or ship.

## Decision

1. **A side discussion is the user's own task.** `Session::lead()` is the task a subagent works for, and None for a
   side discussion (`Session::side_of()`). Whatever decides what a task may do asks `lead()`, never `parent_id`.
   `parent_id` stays what it is for: where a task is listed, and what goes with it when its parent does.
2. **It writes its files itself.** The write gate, `Harness::file_write` and the making of proposals are gone. A
   proposal already waiting on a main task can still be applied or discarded there.
3. **Its prompt says so.** It may commit, push, open pull requests, and message or steer any task. It is told what
   sharing a folder means: read a file again before changing it, tell the main task when its work changed, and reset,
   stash, rebase or force-push only when asked, since those take the main task's uncommitted work with them.
4. **What stays.** A subagent's limits. A channel's cap, which a side of a capped task inherits. The user's switch for
   messages between tasks, and that feature's stops on two agents answering each other.

## Where it reaches (ADR-0040)

Every harness's side discussions, through wisp's MCP tools and the system prompt; the goal, Notes and "send at" controls
in the apps, which hid themselves on a side discussion. `sideOf` is on the task's row, so any client can tell.

## Consequences

- A side discussion and its main task can edit one file at once. Claude Code refuses an edit to a file that changed
  since it was read; other harnesses may not, as before.
- A side discussion's Notes, goal, pull requests and saved things are its own, no longer its main task's.
- Tests: `a_side_discussions_agent_does_what_any_task_of_the_users_may_adr_0239` (`crates/wisp/tests/serve_mcp_tools.rs`),
  `plugins/runtime/host/tests/side_access.rs`, `plugins/claude/host/src/launch.rs`, `plugins/runtime/core/tests/plan.rs`.
