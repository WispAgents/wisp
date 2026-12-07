# ADR-0184: an agent leaves a message for another task, and it waits in that task's queue

- Status: accepted (the owner picked B of `design/mockups/task-messages.html`, 2026-12-06: a message card on the left, a chip on the queue row)
- Date: 2026-12-06
- Source: the owner, 2026-12-06: an agent in "iPhone TestFlight" needed to hand "Mobile app release QA" a note.
  `runtime.followUp` refused it ("an agent's token speaks for its own task only"), so it went around wisp with Claude
  Code's own cross-session SendMessage, which reached the other Claude session while the owner saw nothing in wisp:
  "wisp should handle this itself. Agents shouldn't have to go around it."

## Context

An agent can already reach other tasks in two ways, and neither is a message:

1. **`wisp_task` `reply`** (v1 `POST /internal/task/:id`) sends a follow-up *in the user's name*: it interrupts the
   other task by default, the turn reads as the user's (`by: "agent"`, the ledger's "Agent"), nothing says which task
   sent it, and its tool description limits it to "when the user asks, or for tasks you started". Two agents using it
   on each other would loop with nothing to stop them.
2. **`runtime.followUp` through the catalogue** is scoped by the kernel (`wisp_kernel::scope`): an agent's token
   speaks for its own task and the tasks under it. That stays: a raw follow-up is the user's act.

So a hand-off between two of the user's own tasks had no wisp path. Harness-side tools (Claude Code's SendMessage)
bypass the queue, the transcript, every frontend and every guard, and they only work between two sessions of the
same harness on the same computer.

## Decision

1. **A tool and a command.** `wisp_message { task, text, now? }` on every task's MCP (ADR-0040: Claude Code, Codex,
   opencode, Cursor and the rest get it the same way), running `runtime.agent.message { session, task, text, now }`.
   `session` is the caller's own task (the kernel's `TASK_ARGS`); `task` is checked by wisp.runtime, like
   `runtime.agent.task`'s. No new wire message, no new table, no new field: the message is a follow-up.
2. **It is a follow-up from a task.** wisp.runtime sends it through `runtime.followUp` (its hooks: budget, usage
   limits, a terminal task's CLI) with `by: "task:<sender id>"` and `queue: true`: it **waits in the other task's
   queue and runs when that task is free**. `now: true` interrupts the run, as a user's follow-up does. The turn and
   the queue item keep the message's own words; the receiving harness hears a header first ("A message from another
   wisp task, “<title>” (`<id>`), not from the user. To answer it, call wisp_message with task `<id>`…"), so it knows
   who wrote and answers the same way: a two-way thread between the tasks, each side in its own transcript.
3. **Every frontend shows the sender from `by`** (the owner's pick B). A `task:<id>` sender is looked up by id in the
   client's own task list (the live title, so a rename shows). The turn's prompt is drawn on the left as a quiet
   bordered card (no accent edge: the owner found it curved badly round the radius), headed "Message from <task>" (a link to it), so it can't be read as the user's own
   words; its queue row carries a chip with the task's name. Web, desktop and the Android and iPhone apps are the
   same shell; the TUI prints "Message from <task>" over the prompt band and on the queue line. The ledger counts it
   as a notice ("From a task"). A sender that is gone reads as its short id.
4. **Guards** (`wisp_runtime_core::task_message`, pure, with a model test that two agents answering each other stop):
   - *Default deny* (ADR-0003): the command is reachable only through `agent:session`'s `runtime:*`; a channel's
     capped task is refused (`capabilities.json` `capped`: "message another task"), and its MCP doesn't list the tool.
     Side discussions (read-only) don't get it either.
   - *Same owner, same wisp*: the target is read from this wisp's own store. One wisp is one person's (every grid
     user has their own box), so another owner's task is never found: "No task `<id>` on this computer". Tasks on
     another computer aren't reached (that is `machines.route`'s, and a later ADR's).
   - *Not*: itself, an archived task ("<name> is archived. The user unarchives it…"), a subagent (message its lead), a
     subagent sending (its lead does), an empty text or one over 20,000 characters.
   - *Per pair*: at most **10 messages an hour** from one task to another, sent or still queued (read from the
     other task's newest 60 turns and its queue: no counter to keep).
   - *Loops*: a task that ran **3 turns in a row on other tasks' messages** with no word from the user sends no more;
     a turn of the user's (or anything not a task's message) resets it. Two agents answering each other stop after 5
     messages; the user carries on from either task.
5. **The owner's switch, off by default.** `runtime.taskMessages` (bool, default `false`, Settings). D-0023 says new
   integrations ship off behind a switch, and this project's rule is that a new feature does too. This is a new way
   for agents to act on other tasks, so it is treated as one: off until the owner turns it on. Off, the tool is still
   listed and answers "Messages between tasks are off. The user turns them on in Settings…", so the agent says so in
   its report instead of going around wisp.

The writes a task's agent reaches, as of this ADR (ADR-0115's list, kept by the last ADR that changes it): ADR-0176's,
plus `runtime.agent.message` and ADR-0182's `terminal.agent.preview` (merged first).

```agent-writes
connectors.call
crew.agent.kit
crew.ask
crew.assign
crew.checkin
crew.export
crew.reply
crew.wake
crew.wakeMentions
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
workflows.run
workflows.stop
```

## Where it reaches (ADR-0040)

- Inside wisp: the other task's queue, transcript and ledger, on every frontend.
- From the user's harness: `wisp_message` is a tool of every task's wisp MCP, whatever the harness. `wisp mcp` (the
  user's own editor) doesn't get it: there is no sending task there; the user follows up themselves.
- CLI: `wisp reply` stays the user's follow-up; the catalogue lists `runtime.agent.message` as an agent command.

## Consequences

- An agent hands a task a note without going around wisp, and the owner sees it where it lands, marked with who sent it.
- The limits are counted from turns and queues already stored: nothing to migrate, nothing lost on a restart, and
  the counts are exact. The cost is two small reads per message (8 of the sender's turns, 60 of the target's).
- `by` gains a family (`task:<id>`). Code that matches `by` exactly (`compact`, `wisp`, `lead`) is unaffected; the
  ledger and the turn/queue by-lines learn the prefix.
- Not here: messages to tasks on other computers, a message that starts a new task, attachments, and showing the
  exchange as one thread across both tasks.
