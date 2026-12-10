# ADR-0202: A sandbox is made while you type a task with Sandbox picked

- Status: proposed
- Date: 2026-12-10
- Source: owner, 2026-12-10, on a sandboxed task that took 81 s to start: "find ways to make it faster to start; warm
  sandboxes for example while user is typing?", then "let's do warm sandboxes also, make sure we warmed up when user
  select sandbox and start typing". Extends ADR-0047 (sandboxes), ADR-0197 (thin seed) and ADR-0198 (a worktree made
  while you type).

## Context

The owner's launch `01a25dbb` (prompt "hi", from `~/Downloads/wisp`, 2026-12-10) spent, from Send to the task:

| step | time | what |
|---|---|---|
| make | 0.1 s | the grid's sandbox row |
| wake | 28.0 s | the container (gVisor) starts, its wisp starts, the link connects |
| copy | 51.6 s | the project goes in (the grid's boxes ran alpha.31, before the thin seed, so it went whole: 205 MB) |
| start | 1.4 s | the task is made there |

Even with the thin seed, this repository's copy is a partial clone plus a checkout of 7,815 files and 346 MB (12 s on
the owner's Mac, more in a gVisor box). Both waits happen after Send, while the user has nothing to do. The draft is
typed for seconds to minutes before that.

## Decision

1. **A switch, off by default** (D-0023): `sandbox.makeAhead` (bool, wisp.sandbox), in Settings → Computers →
   Sandboxes → *Start faster*. A warm sandbox holds one of the user's few sandboxes while it waits.
2. **Asked for on the first key with Sandbox picked**, and at once when Sandbox is picked with a draft already typed.
   Unlike ADR-0198's 1.5 s, it doesn't wait: a box takes ~25 s to come up, longer than most drafts take to type.
   New task calls the picked place's new optional `LaunchTargetDef.warm(prompt, {client, launch})` (shell contract,
   additive). wisp.sandbox's UI sends `sandbox.warm {cwd?, destination?}` at most every 30 s for the same folder and
   destination; another project or destination asks at once. The destination is the draft's `@name` or Run on's pick,
   as the launch will use.
3. **One spare per wisp.** `sandbox.warm` (uiOnly: an agent has no draft being typed) answers at once. With the switch
   on, it keeps the spare it has for the same folder and destination (its wait starts again). For another folder or
   destination, the old spare goes and a new one is made the way a launch makes one: the grid (or the destination)
   makes it, it's owned `pending`, woken, and seeded with the project (thin first, ADR-0197). It is kept in memory
   only: no task owns it yet.
4. **The launch takes it.** `sandbox.launch`/`sandbox.start` from the same folder to the same destination takes the
   spare, waiting for it if it's still coming (the launch row says *starting*, and a cancel deletes it as before), names
   its machine after the task, and seeds it with `SeedArgs.refresh`. A sandbox that has the folder from the seed ahead
   brings it to Send's head in place: the bundle of what the origin lacks, the origin's newer commits when the head
   isn't there, `checkout --force` of the head, `clean -fd` (ignored files such as a setup's `node_modules` stay), then
   the uncommitted patch as before. Anything that fails there clones afresh, as before. A spare that couldn't be made
   is never taken: the launch makes its own.
5. **Nothing left behind.** A spare nobody took goes 10 minutes after the last key. A spare replaced while coming goes
   once it's made. Its `pending` owner means a spare a stopped server left behind goes with the sweep (30 minutes), as
   a launch's does.

## Consequences

- With the spare ready, a sandbox start is the refresh (a fetch of a few KB, a checkout of what changed, the patch)
  and the task's start: seconds instead of the boot plus the copy. Taken while still coming, the launch waits only for
  what's left.
- Mixed versions: an older sandbox ignores `refresh` (`serde(default)`) and clones afresh, so a launch onto a spare is
  never slower than today's. An older server never sends `sandbox.warm`, and a newer UI's call to an older server fails
  quietly (it is fire-and-forget).
- Cost: one sandbox per user, kept awake for at most 10 minutes after the last key. The grid's per-user cap still
  holds; a full grid just means no spare (the launch then says the grid is full, as before).
- Reaches: New task on the web, the desktop app and the phones (one shared `HomeView` and `LaunchTargetDef`), and
  Settings → Computers → Sandboxes. Agents and the CLI can turn it on (`settings_set`, `wisp settings set
  sandbox.makeAhead true`). `sandbox.warm` stays `uiOnly`: a harness or the CLI starting a sandbox task has no draft
  being typed, and its `sandbox.start` is unchanged.
- Not done here, left for later ADRs: a pool of booted boxes on the grid, claimed by `POST /api/sandboxes`, so starts
  that never go through New task (delegates, crew jobs, judges, the CLI) skip the boot too; a per-user git object cache
  on the grid host, so the first seed is a local clone.
- Tests: `wisp-sandbox-core` `a_warm_folder_is_refreshed_in_place_and_keeps_its_ignored_files`; `wisp-sandbox`
  `a_launch_takes_only_the_spare_made_for_its_folder_and_destination`; `serve_sandbox`
  `a_sandbox_warmed_while_typing_is_taken_by_the_launch_and_refreshed_in_place` over a real grid and boxes;
  `sandbox-ui` `a_warm_sandbox_is_asked_for_on_the_first_key_then_every_30_s_and_at_once_for_another_place`.
