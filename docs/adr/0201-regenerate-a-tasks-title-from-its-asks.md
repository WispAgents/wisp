# ADR-0201: Regenerate a task's title from its asks

- Status: proposed
- Date: 2026-12-10
- Source: owner, 2026-12-10: "let's add the option to regenerate title in the task header".

## Context

A task is named twice at most: its first prompt's first line when it starts (`land::auto_title`), then its first
answer's hero `topic` (`land::topic_title`) while `titleAuto` holds. After that the title only changes by hand
(Rename). A task that grew past its first ask, a first answer with no topic, or a title the user renamed to something
stale had no way back to a good name short of writing one.

## Decision

1. **A new command, `runtime.retitle {id} → {title}`.** The runtime reads the task's first turn and its newest seven
   (compactions and empty prompts left out), builds one prompt from each ask (600 characters at most) and its answer's
   hero title and summary (`land::retitle_prompt`), and asks for a noun-phrase title of at most 6 words through the
   same path as `runtime.quick`: plan mode, lean, 60 s, on **the task's own harness and model** (known to work on this
   computer; the cheapest one when that harness is gone), in the **temp folder** (a title needs no repo, and the task's
   worktree may be gone). The answer is cleaned (`land::retitle_answer`: first line, no `Title:` label, quotes,
   markdown or full stop, 64 characters at most) and applied with `rename`, so `titleAuto` goes off as a rename's does.
   No answer left after cleaning is refused (`conflict`), and the title stays.
2. **The head's More gets *Regenerate title*** right under Rename (the task menu's group 2), on desktop and phone (one
   menu, `task-menu.ts`). It is `optimistic: 'none'`: the click shows a loading toast at once (*Writing a new
   title…*), then *Renamed "…"*; a refusal is the runner's red toast. The new title syncs in as a rename does.

## Where it reaches (ADR-0040)

The command is in the catalogue, so it is the MCP tool `runtime_retitle` and the CLI's `wisp runtime retitle <id>`.
`runtime:*` already lets an agent write its own task's title (`runtime.rename`), so `runtime.retitle` joins the
agent's capability set: the exact list in `serve_mcp_tools` gains it. It only renames the task it names, through
the same `edit` path as Rename.

The agent's writes from here on (supersedes the list in ADR-0191), `runtime.retitle` added:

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
workflows.run
workflows.stop
```

## Consequences

- Each Regenerate is one short harness run (a few hundred tokens in, a few out) billed to the task's harness account.
- No new state, table or wire message beyond the command and its `Retitled` answer (ts-rs binding).
