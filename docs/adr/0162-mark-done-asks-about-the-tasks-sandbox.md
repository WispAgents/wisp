# ADR-0162: Mark done asks about the task's sandbox, under the worktrees' setting

- Status: accepted
- Date: 2026-12-03
- Source: the owner asked whether sandboxes go by themselves like worktrees, and whether Mark done offers to delete
  one; neither was so. "Add the task's sandbox to the Mark done modal, following the same on-done setting as
  worktrees." Extends ADR-0047 §5 (sandboxes are deleted with their owner) and design/worktrees-on-done.md.

## Context

A `/sandbox` task's sandbox went only when the task was **deleted** (`session.deleted`, or the minute's look finding
its task gone on the sandbox's own wisp). Mark done and Archive left it on the grid. The grid stops an idle box, but its
home stays, and it still counts toward the user's sandboxes, so done tasks used them up. Mark done's dialog
(*Remove its worktree?*) listed only folders on disk, so nothing asked.

## Decision

1. **The dialog lists the task's sandboxes as rows.** `sandbox.ofTask {task}` (wisp.sandbox, read-only, on this
   client's own wisp, where sandbox machines live) answers the sandboxes Done asks about: the task's own (`{task}`)
   and its goal's judges' (`{judges}`). A delegate's or a crew job's sandbox is left out: it may still be at work, and
   when its lead is deleted, ADR-0047 already keeps one that holds work its lead never got. A row's path is
   `sandbox:<machine>`, so worktrees' UI sends folders to `worktrees.done.apply` and sandboxes to `sandbox.drop`.
2. **What deleting a sandbox loses.** `sandbox.patch` (inside a sandbox) also says `uncommitted` (git status' count)
   and `pushed` (HEAD is on a remote branch). These fields are additive; an older sandbox sends neither, so its changes
   count as unpushed. A sandbox **holds work** when its project changed since it came in and those changes aren't
   both committed and pushed (`wisp_sandbox_core::holds`). Nothing changed means all of it came from this computer.
   One that can't be asked within 20 s (an asleep box wakes first) counts as holding work, like a folder git can't
   read. A judges' sandbox holds none.
3. **The same setting, and the same rules as a folder.** `worktrees.onDone`: *Ask* shows every row, with clean ones
   ticked. *Remove clean ones* deletes clean sandboxes with no dialog and asks about the ones holding work, unticked.
   *Keep* leaves them: a sandbox has no pin, so it stays until Settings → Sandboxes or the task's deletion takes it.
   A task that runs **in** a sandbox lives on the sandbox's wisp, whose settings aren't the user's. Its question
   follows this client's own wisp's setting, and *Always do this* writes it there.
4. **`/sandbox` launches note their folder** (`data.cwd`), as `sandbox.place` already did. For one made before this
   change, its task's `cwd` there is read instead.

Reaches: the app (the dialog), MCP and the CLI (`sandbox.ofTask`, `sandbox.drop` are commands like any other, so
`wisp sandbox ofTask --task …` and the MCP tool list have it).

## Consequences

- No new dependency and no new kind of state. Two git calls are added to each `sandbox.patch`.
- Done from anywhere else (a channel, `wisp_task done`, Ship it's merge) still asks nothing and deletes no sandbox. The
  task lives on the sandbox's wisp, so this wisp never sees it end. Deleting the task still takes the sandbox.
- The dialog opens once its sandbox has answered. Waking an asleep box can take a few seconds, and it waits 20 s at
  most.

## Edge cases (tested)

1. Only the task's own sandbox and its judges' are asked about; a delegate's, a crew job's, another task's and one
   being dropped are not (`wisp_sandbox_core` `done_asks_about_the_tasks_own_sandbox_and_its_judges_never_a_delegates`).
2. Holds work: commits never pushed; pushed with files left uncommitted; couldn't be asked. Holds none: nothing
   changed (even with uncommitted files that came in from here), changes committed and pushed, a judges' sandbox
   (`a_sandbox_holds_work_until_its_changes_are_pushed_and_committed`; real git in
   `plugins/sandbox/host/tests/seed.rs` `a_patch_says_what_is_uncommitted_and_whether_its_commits_went_up`).
3. A sandbox made before launches noted their folder is asked about its task's `cwd`; one that fails to answer is
   `holds: null` (`plugins/sandbox/host/tests/of_task.rs`).
4. Remove sends folders and sandboxes each to their own command; a task in a sandbox writes *Always do this* to this
   client's wisp; one holding work starts unticked (`plugins/worktrees/ui/test/done-sandbox.test.tsx`,
   `done.test.ts`).
