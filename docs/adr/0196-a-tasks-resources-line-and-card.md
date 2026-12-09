# ADR-0196: A task's Resources line and card

- Status: proposed
- Date: 2026-12-09
- Source: owner, 2026-12-09: "in the task under context let's add resources which show memory, cpu and disk; on click we
  show builds, files and processes ran and running by that agent and user can stop/delete them. Make it a nice modal,
  easy to understand, similar to what we have in This computer." Builds on ADR-0144 (This computer's Overview and Space).

## Context

This computer (`wisp.machine`) already measures every run: one `ps` per tick attributes each process to its task
(`WISP_TASK`, the run's tree), sums them per task (`TaskUse`), lists what finished runs left running (`leftovers`, with
their task), and reads each worktree's size and build output from Settings → Worktrees. But the page shows it per
computer: to see what one task costs, or to stop the dev server it started, you leave the task.

## Decision

1. **The task's details column gets a Resources line** under its usage lines: `1.9 GB · 14% CPU · 3.4 GB disk` (a
   finished task: its folder only; nothing on this computer: no line). It is `wisp.machine`'s extension on
   `shell.task:details` (order −200, before the workflows' card), drawn by a new kit control `TaskDetailLine` that looks
   like the usage lines (`plan-used`). It shows in the wide column only, as the usage lines do; a phone has This computer.
2. **A click opens the Resources card** (kit `Dialog`, md): memory, CPU and disk as This computer's `LoadRow` bars
   (of the computer's memory, of all its cores, of its disk), then three tabs:
   - **Processes**: the run's tree, heaviest first, and what it left running. Each has **Stop** (`machine.stop`, asks
     first, optimistic: the row goes at once, comes back with the refusal's toast); the run's own process (the harness
     CLI) reads "The agent" and offers **Stop task** (`runtime.stop`) instead, since stopping it alone would kill the
     agent mid-turn. **Stop all** per section.
   - **Disk**: its folder and, of it, its build output (`target/`, `node_modules/`, `.next/`, `.turbo/`) with **Delete**
     (`worktrees.clean {ids:[task], build:true}`, ADR-0144), disabled while the task works in it.
   - **Commands**: the shell commands it ran, newest first, from its transcript's run steps (every harness puts the
     command in `detail`, what it does in `label`), with how long each took or "running".
3. **Data: two additions to the snapshot row, no new row.** `TaskUse.list` holds each running task's processes (at
   most 30, `root` marking the run's own); `MachineView.folders` holds each task's folder size, build output and
   whether a task works in it (migration 3 adds the `folders` column). The line watches the snapshot topic passively
   (an open task never makes the peer sample; it samples anyway while something runs); the card watches it actively and
   asks `machine.read` as it opens and every 25 s while open, as This computer's pane does.

## Consequences

- No new command, route or MCP tool: an agent already reads all of it through `machine.read`, and stops through
  `machine.stop` and `worktrees.clean`. The card is UI over them.
- The snapshot row grows by at most 30 short process rows per running task and one entry per worktree; it is written
  per sample as before (history only when a point is added).
- "Commands it ran" are the ones the transcript knows: a command a harness runs without a tool call isn't listed.
