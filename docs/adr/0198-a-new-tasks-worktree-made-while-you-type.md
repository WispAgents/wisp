# ADR-0198: A new task's worktree is made while you type it

- Status: proposed
- Date: 2026-12-09
- Source: owner, 2026-12-09: "starting a new task should be faster: we can have warm sessions waiting for user when he
  start typing in the composer or something similar and be smart about it", then "Do all with a2" (A2: warm after
  about 1.5 s of typing, not on the first key). Extends ADR-0108's `worktrees.create` and v1's warm launch.

## Context

Measured over 871 Claude starts on the owner's machine (`docs/perf-2026-12-09-start-open-sandbox.md`): from Send to
the turn starting, a task in its own worktree waited **1.6 s at p50 and 5.3 s at p90** while `worktrees.create` added the
worktree, copied its ignored files and ran its setup. A task in place waits 0 s. New task already fetches the project's
remote while you type (`worktrees.warm`, v1's warmLaunch), so the base was ready but the folder wasn't.

Starting the harness process ahead was weighed too (ADR-0183 parks one between turns). It saves less (spawn to the
first request is 0.4 s p50 / 1.1 s p90 once `wisp mcp` answers at once, PR #1451). It also needs the task's identity
before the task exists: its agent token, its MCP config, the session id in its argv and its system prompt. It is left
for a later ADR.

## Decision

1. **A switch, off by default** (D-0023): `worktrees.makeAhead` (bool, wisp.worktrees), in Settings → General beside
   *Keep agents running between follow-ups*.
2. **A2: asked for after ~1.5 s of typing.** New task's warmer sends `worktrees.warm {path, ahead: true, mode}` once
   the draft has been typed `AHEAD_AFTER_MS` (1.5 s), never on the first key. It sends at most once per 30 s per
   folder, and a 10 s pause starts the count again. The fetch on the first key is unchanged. `ahead` and `mode` are
   additive; an older server ignores them.
3. **One spare per folder.** With the switch on, the server makes one spare per folder launched from (normalised). It
   is made the way `worktrees.create` makes one: from the base, prepared, with the setup hold of the mode New task
   will send with. It sits at `<home>/worktrees/<project>-ahead-<hex>` on branch `wisp/ahead-<hex>`. It is kept in
   memory only, never in the store: no task owns it yet.
4. **Send takes it.** `worktrees.create` takes the folder's spare when it fits, and only renames its branch to the
   task's (`git branch -m`, the git service's new additive `branch_rename`, under `git:worktree.add`). A spare fits a
   plain new task from the same folder, with the same setup hold, whose base hasn't moved since (fetched as a create
   fetches). A spare that doesn't fit goes (folder and branch), and a fresh worktree is made as before.
5. **Nothing left behind.** A spare nobody took goes after 10 minutes. Spares a stopped server left behind are
   removed, with their `wisp/ahead-*` branches, the next time a spare is made for that project. Until then they show
   as leftovers in Settings → Worktrees, which can remove them by hand.

## Consequences

- The worktree part of a start drops to a branch rename (milliseconds) when the spare fits. A spare costs one
  worktree's disk while it waits.
- A fork, a recurring run's kept folder (ADR-0108), a task from another folder, or a different setup hold never takes
  the spare, so their worktrees are exactly what they were.
- Reaches: New task on the web, the desktop app and the phones (one shared `HomeView`). Settings → General. Agents and
  the CLI can turn it on (`settings_set`, `wisp settings set worktrees.makeAhead true`). `worktrees.warm` stays
  `uiOnly`: a harness starting a task has no draft being typed, and its `worktrees.create` is unchanged.
- Tests: `wisp-worktrees` `ahead` unit tests. `tests/ahead.rs` over real repos: Send takes the spare under its own
  branch, a spare behind its base goes, a fork never takes it, a stopped server's spare goes. `packages/shell` `warm`
  for A2's timing. `shell-settings` source/search for the row.
