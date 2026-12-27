# ADR-0290: a worktree made while you type is on by default, and cleans up after itself

- Status: accepted
- Date: 2026-12-27
- Source: owner, 2026-12-27, on making the worktree while you type by default, though one you don't send was made for nothing:
  "so we delete it and being smart about created worktree lifetime". Supersedes ADR-0198 §1 (off by default), §3 (one per
  folder) and §5 (10 minutes, leftovers), and changes §4.

## Context

A new task with a worktree starts 2 to 5 s after Send, the time to make it. ADR-0198 makes it while you type, but was off, and:

- A Send before it was ready made a second one, and the first stayed unused.
- One nobody took stayed 10 minutes from when it was made, even while you still typed, and each project had its own.
- Clearing what a stopped server left went by the folder's name. A task that took a spare keeps that name, so its folder could be
  removed under it.

## Decision

1. **`worktrees.makeAhead` is on by default.** Settings → Worktrees turns it off.
2. **Send waits for one being made**, rather than making another. It was started earlier, so it's there sooner.
3. **It goes 3 minutes after you last typed.** Typing on keeps it.
4. **There is one spare**, for the project typed for last. Typing for another project removes it.
5. **One behind its base is made again while you type**, not at Send.
6. **Only a plain new task touches it.** A fork, a rerun of an older commit and a recurring run leave it. One that doesn't fit is
   removed behind Send, which doesn't wait for that.
7. **What a stopped server left goes at the next start.** A spare is known by its branch (`wisp/ahead-*`), which Send renames, never
   by its folder's name alone, and only one made before this start is a leftover.

## Consequences

- A project's setup can run before Send, under the same trust as at Send: one you haven't trusted is held as before.
- A draft you give up costs one worktree for up to 3 minutes after the last key.
- Reaches: New task on desktop, phones and web, against any wisp with this version. The CLI, MCP and the TUI have no warm-up, so
  they start as before.
