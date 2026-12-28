# ADR-0303: A side discussion runs on the agent, mode and computer you pick

- Status: accepted
- Date: 2026-12-28
- Source: owner, 2026-12-28: "i should be able to create side discusion in any model or any machine and so on, it should be like a
  normal discussion input"
- Changes: ADR-0123 (a side always has its main task's mode) and ADR-0239 (no card, ever) for a side whose mode was picked

## Context

The box of a new side discussion took words and nothing else. `runtime.create` already took another agent for one, but the app never
sent it. A mode couldn't be picked at all: every run of a side was raised or lowered to its main task's mode, also after you picked
another in the box of one that was there. And a side had to be on its main task's computer, since it works in that task's folder.

## Decision

1. **One box for both.** A new discussion and one that's there share the same box: agent, model, thinking, mode, files, dictation.
   What isn't picked isn't sent, and is the main task's as before.
2. **A picked mode is the side's own.** `runtime.create` with a mode, and `runtime.setMode`, set `sideOf.ownMode`. Its runs then have
   that mode, Plan included, and it asks as that mode does. Without it nothing changes: the main task's mode, never below Edits, no
   cards.
3. **On another computer it's a side discussion still.** The app gets the project there as it does for a follow-up that moves
   (`git.origin`, `git.checkout`: what's pushed), then creates it on that computer with the main task's id. `sideOf.on` names the
   computer the main task is on, and `sideStands` in runtime's slot says how it stood: what it was asked first, its last answer, its
   branch. The agent hears that before each message, and that it can't read the task. The main task isn't stopped.
4. **It's never lost.** Where its main task is in sight it's in that task's Side tab. On a wisp that doesn't have the main task, it's in
   the list as a task of its own.

## Consequences

- What the main task hasn't pushed isn't on the other computer, and how it stands isn't refreshed there after the start.
- A computer with an older wisp starts it too, but its agent is told the main task was deleted.
- A sandbox isn't offered: it's made by a command of its own that starts a task, not a side discussion.

## Where it reaches (ADR-0040)

The app on every system and in the browser. The terminal app and the CLI don't start side discussions.
