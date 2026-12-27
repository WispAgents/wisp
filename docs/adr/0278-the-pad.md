# ADR-0278: The Pad: what you'd write in a notes app, whose lines run as tasks

- Status: accepted
- Date: 2026-12-27
- Source: owner, 2026-12-27: "I always go to Notes and back to wisp to do stuff", asking for notes "in a way that really help
  the workflow of a builder and not just another notes app". Built from the mocks in `design/mockups/pad/` after their
  corrections: a line opens its task and there's a way back, no sidebar, markdown, ⇧↵ in the same line, drag and drop, a board,
  tools on selected words, Tab for subtasks.

## Context

What people keep in a notes app beside wisp is a list: things to do, half of them thoughts, some already running. It was
copied into a prompt line by line, and nothing in the list knew what came of it. For later (ADR-0040) keeps a prompt until a
time, and the thread's Notes (ADR-0079) are the agent's own; neither is a place to write.

## Decision

1. **A plugin of its own, `wisp.pad`** (api, core, host), off until `pad.show` is on. A line is one row of `pad_line` on the
   topic `plugin:wisp.pad:lines`: its text as typed, its place (`ord`), how deep it is (0 to 3), and the task it runs as. A
   project has one Pad, by its folder.
2. **A line is one thing, however it's looked at.** List and Board are two views of the same rows. The Board's columns (To do,
   Working, Needs you, Done) are never stored: they are read from the line's task and its pull request
   (`wisp_pad_core::stand`), so they can't be wrong. Moving a card to Working starts it, to Done ticks it.
3. **Only the wisp says which task a line runs as.** Clients write lines (`pad.put`); `task` in what they send is ignored.
   `pad.run` claims a line before its task is made, so two presses start one. A task gets the line, its parts and the heading
   it's under; a line with parts runs its parts. A merged pull request marks the line done, and a deleted task gives it back.
4. **Agents are asked, and you decide.** Asking about words, breaking a line up, saying it clearer and sorting what you pasted
   are one short read-only run each (`runtime.quick`, Plan mode in the project). What comes back is shown; nothing changes and
   nothing starts until you press it.
5. **Agents may suggest.** `wisp_pad` reads the project's Pad and suggests lines, which stand apart as "Agents noticed" until
   you keep or drop them; at most 20 wait. An agent can't write, run or tick a line (`pad:read` and `pad:suggest` only).
6. **Markdown is text.** A line keeps what was typed; clients draw headings, bold, italics, code, links and bullets, and show
   the marks where you write. Lines sort by a number between their neighbours, so moving one writes one row.

## Where it reaches

The app on macOS, Windows, Linux, iPhone, Android and in the browser (one app draws them); ⌥W's box on macOS keeps what you
wrote there with ⌥↵ (ADR-0274); the terminal: `wisp pad` and the TUI's `gp`; and any agent, in wisp or not, by `wisp_pad`.

## Edge cases

| Case | What happens |
|---|---|
| Two windows write the same line | the last one wins, line by line; the window you type in keeps your words until they're sent |
| The wisp can't be reached | the change is taken back and said, never shown as kept |
| Enter at a line's start | the new line goes above, so a running line keeps its task |
| A line whose task is gone from the list | "Working" until it's known; deleted, it can run again |
| Pasted code between fences | stays one line |
| The task a pasted line goes to is over | it isn't offered: only tasks that aren't merged are |
| A line is changed while an agent makes it clearer | the new words replace the whole line, never the wrong half |
| 2,000 lines in one project | no more are taken, and it's said why |

## Consequences

- Everything that starts work goes through `runtime.create` and `runtime.followUp`, as from the prompt box: limits, modes and
  worktrees are theirs.
- Asking and sorting cost a short run on the agent you picked, and only when you ask or paste three lines or more.
- The mocks' "Tonight" and "When a task touches a file" are not in this: starting a line later is For later's to do.

## What an agent may write

The list as it was, and `pad.suggest`:

```agent-writes
browser.start
connectors.call
crew.agent.kit
crew.ask
crew.assign
crew.checkin
crew.export
crew.reply
crew.wake
crew.wakeMentions
devices.agent
git.checkout
git.clone
git.commit
git.restoreTurn
git.revert
git.stage
goal.check
goal.drop
goal.pause
goal.resume
goal.set
history.resumeRequest
later.add
later.agent.schedule
later.cancel
later.cancelPlan
later.done
later.edit
later.editPlan
later.park
later.plan
later.tick
machines.bring
machines.carry
machines.dropCopies
machines.route
machines.send
machines.uncarry
mcp.rpc
pad.suggest
runtime.agent.message
runtime.agent.tag
runtime.agent.task
runtime.agent.watch
runtime.answer
runtime.appState
runtime.approval
runtime.archive
runtime.ask
runtime.btw
runtime.btw.drop
runtime.card
runtime.compact
runtime.create
runtime.delegate
runtime.followUp
runtime.forLater
runtime.fork
runtime.held
runtime.markRead
runtime.moveStuck
runtime.note
runtime.pin
runtime.probe
runtime.projectRun
runtime.queue.cancel
runtime.queue.edit
runtime.queue.merge
runtime.queue.order
runtime.queue.sendNow
runtime.queue.text
runtime.quick
runtime.quickCancel
runtime.release
runtime.rename
runtime.rerun
runtime.restoreSession
runtime.retitle
runtime.reveal
runtime.setAgent
runtime.setLean
runtime.setMode
runtime.setState
runtime.settle
runtime.setup.ask
runtime.stop
runtime.terminal
runtime.unask
sandbox.bring
sandbox.dismiss
sandbox.drop
sandbox.launch
sandbox.own
sandbox.place
sandbox.retry
sandbox.seed
sandbox.start
secrets.ask
ship.agent.pr
ship.agent.run
stuff.addStarter
stuff.agent.save
stuff.launch
stuff.receive
stuff.remove
stuff.removeUpload
stuff.resetData
stuff.restore
stuff.reveal
stuff.save
stuff.stop
stuff.update
terminal.agent.preview
threads.fresh
threads.notesUpdate
workflows.edit
workflows.rerun
workflows.run
workflows.stop
```
