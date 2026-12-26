# ADR-0255: Past sessions are brought in from Home and Settings

- Status: accepted
- Date: 2026-12-26
- Source: owner, 2026-12-26: "in paseo there is an onboarding step to import from providers old sessions, we need to do that",
  "user should be able to find it again in settings", then, from the mock (`design/mockups/import-sessions`): "A row in home ->
  B by project"
- Extends: ADR-0035 (adopting outside sessions)

## Context

`wisp adopt` takes a session run outside wisp as a task, one at a time, from the folder you're in. Someone new to wisp has
months of sessions in other agents, doesn't know the command, and starts from an empty list.

## Decision

1. **A line on Home, before the first task**, first under *Make it yours*: how many sessions there are and whose. It isn't there
   when there are none, and Hide puts it away with the others. No step stands between someone and their first task.
2. **It opens Settings, Past sessions**, the one place for it, so where it was is where it is later. Sessions are by project,
   found by words and by agent. From Home the last 30 days are ticked; from Settings nothing is.
3. **`runtime.pastSessions` lists them all.** `harness.sessions` gets `all`, which reads each log only up to its first prompt: a
   store can hold gigabytes (8.1 GB in 2,760 logs on the owner's computer). When it was last worked on is the file's own time.
   A repo's worktrees and subfolders are one project. Sessions whose folder is gone are together, last, and never ticked for you.
4. **What wisp ran isn't listed**, nor what a script ran (`claude -p`, `codex exec`), nor a subagent's log. One already brought in is
   listed as in wisp.
5. **They come one after another** (`runtime.adoptSession` with `past`), the window counting. One that can't be read is counted and
   doesn't stop the rest. Asking again never makes a second task (ADR-0035).
6. **One from the past keeps its times.** Worked on in the last 7 days it stays in the list; older, it's settled, so hundreds don't
   bury what you do now. Search finds both, and a follow-up goes on in the same session.

## What was considered

- **A step before Home**, as the first screen. The owner preferred the line: nothing to answer before starting.
- **By agent, with how far back.** Quicker, but you don't see what comes in.
- **One command that brings in a list.** It needs its own progress and its own stop. One call each has both, and the same check.

## Where it reaches

The app on every platform, through its Settings. An agent, MCP and the CLI have the two commands, and `wisp adopt` stays for one
session from a terminal. `wisp tui` has no Settings, so it has no page for this.
