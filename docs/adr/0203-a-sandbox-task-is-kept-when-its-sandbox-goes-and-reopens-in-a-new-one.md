# ADR-0203: A sandbox task is kept here when its sandbox goes, and a follow-up reopens it in a new one

- Status: accepted
- Date: 2026-12-10
- Source: the owner: "when I mark a task as done it's deleted when ran on a sandbox. We should be able to save it in
  the db, and when reopened we recreate the sandbox and the session." Asked how the agent gets its conversation back,
  the owner picked *exact resume, the hand-off note as the fallback*. Extends ADR-0047 §5 and ADR-0162.

## Context

A `/sandbox` task lives in the sandbox's own wisp. This wisp keeps only its list row, in `machines_mirror`, and that
row goes with the sandbox's machine. So Mark done → *Remove its sandbox* (ADR-0162), or deleting the sandbox in
Settings → Sandboxes, deletes the task, its transcript and the agent's conversation too. Nothing can be read or
followed up afterwards.

## Decision

1. **A switch, `sandbox.keepTasks`** (bool, off by default, D-0023). Off: everything stays as it was.
2. **Kept before the drop.** On, `sandbox.drop` (by task or by machine) first keeps each sandbox a task owns
   (`{task}`) whose task is still there:
   - Inside the sandbox, `sandbox.keep {task}` (refused anywhere else) writes `~/.sandbox/outgoing/<key>/`: `task`,
     the task packed by `runtime.pack` (its session, turns, event rows, queue, and the harness's own conversation
     log through `harness.sessions@1` `raw`, base64); `bundle`, the commits of its folder's HEAD that no remote has
     (a thin bundle, ADR-0197; the whole HEAD and branch when there's no origin; empty when the origin has them all);
     and `patch`, what isn't committed, new files too, as one binary diff from HEAD. It answers with the key, the head,
     branch, origin and author.
   - This wisp reads each part raw (`GET /api/sandbox/kept/<key>/<part>` through `machines.peers@1`, so a big
     transcript never goes in a 2 MB sync message) into `<plugin dir>/kept/<task>/`, with `meta.json`.
   - `runtime.unpack {pack}` writes the task here under **the same id**, with
     `ext["wisp.sandbox"].kept = {at, name, destination}`; its worktree slot is dropped (the folder was the sandbox's).
     The row says `sandboxKept: true` (`runtime.summary@1`).
   - Then the drop goes on. Any step failing **keeps the sandbox** and the drop says why, so a task is never lost.
   A task already deleted on the sandbox is not kept (that deletion is what dropped its sandbox).
3. **A follow-up reopens it.** A follow-up on a kept task is a launch (`sandbox.start {args: {reopen: <task>,
   prompt}}`), with the launch's row, steps, Cancel and Retry as for `/sandbox` (ADR-0047):
   make the sandbox where the kept one ran (its destination), wait for it, seed it with the kept parts (a thin seed
   from the origin plus the bundle, then the patch), send the task in (part `task`, then `sandbox.restore {key, cwd}`
   inside, which unpacks it with `cwd` set to the seeded folder), then the follow-up there. The task's copy here is
   deleted once the sandbox has it; its `session.deleted` drops no sandbox (the reopen marks it).
   - The app's reply box sends it there itself (a prompt source on `reply`, for kept tasks only).
   - Elsewhere (the CLI, MCP, channels) `BeforeFollowUp` vetoes the follow-up with code `sandbox_reopen` and the same
     launch as its `then`, so every surface reopens it.
4. **Exact resume, else the hand-off note.** `runtime.unpack` with `restore` puts the conversation log back with the
   harness's `restore(id, cwd, raw)`, so the next run resumes the same conversation. A harness with no log, or a
   restore that fails, gets the task's resume id cleared and its turns marked `moved` (`ext["wisp.runtime"].moved`),
   and the follow-up opens with the hand-off note of every earlier turn, as a task moved from another computer
   (ADR-0125's note, "ran on a sandbox, and was moved here").

Reaches: the app (the reply box), the CLI and MCP (`runtime.followUp` reopens through the veto's `then`; `sandbox.drop`
keeps), channels (a reply is a follow-up). `runtime.pack`/`runtime.unpack`, `sandbox.keep`/`sandbox.restore` are
wisp's own plumbing between two wisps (`uiOnly`, with the reason).

## Consequences

- New wire messages: `runtime.pack`, `runtime.unpack`, `sandbox.keep`, `sandbox.restore`, the `kept` route, the
  launch's `reopen`, the veto code `sandbox_reopen`. No new dependency, no new table: the kept parts are files in the
  plugin's folder, the task is runtime's own rows.
- A kept task's commits that never reached a remote come back only through the kept bundle. A reopen seeds from the
  origin, so a sandbox that can't reach it fails the reopen with the clone's words. The launch row keeps it to retry.
- Attachments of the follow-up that reopens are not sent (the launch carries the prompt only).
- Deleting a kept task here deletes its kept files too.

## Edge cases (tested)

1. A pack unpacked elsewhere is the same task: same id, turns, events and queue; its worktree slot dropped
   (`plugins/runtime/host/tests/pack.rs` `a_packed_task_unpacks_as_the_same_task`).
2. Unpacked with `restore`: a harness that takes the log back keeps the resume id; one that can't gets it cleared and
   its turns marked moved, and the next prompt opens with the hand-off note
   (`a_task_whose_conversation_cant_come_back_hears_the_hand_off_note`).
3. Unpacking over a task already here replaces it whole (`unpacking_again_replaces_the_task`).
4. A kept task's follow-up is vetoed with `sandbox_reopen` and the launch as its `then`; another task's is not
   (`wisp_sandbox_core` `a_kept_task_reopens_and_no_other_does`).
5. The keep's git: a thin bundle of only the commits no remote has, an empty one when the origin has them all, the
   uncommitted changes and new files as the patch (`plugins/sandbox/host/tests/keep.rs`).
