# ADR-0168: Vendor down: wisp sees one harness failing on several tasks and moves them all to another vendor in one click

- Status: proposed
- Date: 2026-12-05
- Source: Linear TRY-39 (the owner, 2026-12-05; rules by Karen). Codex "Selected model is at capacity" with 99% of
  the plan left (openai/codex#65794, #65771: unusable for a week, 302–371 s per retry; 13 such issues in 24 h), an
  Anthropic account suspended and every task stopped (HN 50716345). A native app can only retry its own models.
  Extends ADR-0125 (Continue on…).

## Context

When a vendor stops answering while the plan still has room (its model full, its servers erroring, the account
turned away), every task on that harness is stuck. wisp already has the pieces to get the work going again:
Continue on… hands one task to another harness with its context (ADR-0125), the refused card only offers another
vendor's model (`refused::vendor_of`), and wisp.budget knows each harness's plan left (the limit card ranks by it).
What's missing is seeing that it's the vendor, not the task, and doing it for every stuck task at once.

## Decision

1. **Why a turn stuck is on its list row.** `wisp-runtime-core::outage::stuck_turn` reads a failed turn (not
   stopped, not a usage limit, not a refusal: those have their own cards) and names one of three reasons: `capacity`
   (the model is at capacity), `server` (5xx said as an error, overloaded, the stream cut) or `auth` (suspended,
   disabled, signed out). Anything else is the task's own failure and says nothing. The row (`runtime.summary`)
   carries it as `stuck`, so every client sees it with the row and the banner is a selector: no poll, no new topic.
2. **An outage is 3 tasks on one harness within 30 minutes** (`MIN_TASKS`, `WINDOW_MS`): two is a bad half hour.
   Any of the three reasons counts toward it (a vendor down says capacity on one task and 503 on the next); it is
   named by what most say. Subagents' runs (their lead reads them) and archived tasks never count.
3. **`runtime.vendorDown`** (read) lists the outages from the list in memory (no store read): harness, name,
   reason, the tasks oldest first, the first and latest failure. Empty while the setting is off.
4. **`runtime.moveStuck { agent, to: {agent, model?}, ids? }`** hands every task stuck on `agent` (or the `ids` of
   them) to `to`, each through **one `runtime.followUp`** with `run: to`, `handoff: summary` and the words "<Codex>
   stopped answering (<why>), so this task moved here. Carry on from where it stopped." It is Continue on…'s own
   path, so the turn carries the switch mark (from, to, context) and the Timeline draws it; moving back is Continue
   on… to the old harness. It answers what moved and what was skipped and why (an id not stuck there, a follow-up
   refused).
5. **Karen's rules, enforced in the command, not only the UI.** It is refused whole unless `to` is another harness
   on a **known, different vendor** (`outage::may_take`: the target's model, else its home vendor; an unknown one
   might be the same company). wisp never moves a task by itself; never switches to another account of the same
   vendor; never calls `rateLimitResetCredit/consume`.
6. **The phone and the channels hear once per outage.** When a stuck turn makes an outage on its harness,
   `channels.send` (ntfy, Telegram, Slack…) gets "Codex isn't answering on 4 tasks" once; again only after a whole
   window with no notice (the outage's first failure is after the last notice). In memory: a restart may say it
   once more.
7. **Off by default** behind Settings → `runtime.vendorDown` (D-0023): nothing is listed and no one is told while
   it's off. `runtime.moveStuck` works either way: it is a hand-off the user asks for.
8. **The UI is mock B** of `design/mockups/vendor-down.html` (the owner's pick, 2026-12-05): a card that leads Needs
   you on Home, in the new `shell.home:needs` slot (Home's `NextList` takes a `lead`). It says who isn't answering and
   why, shows the stuck tasks as chips (untick one to leave it where it is; the kit's `ToggleChips`) and the harnesses
   on other vendors as tiles with what their plan has left (the kit's `ChoiceTiles`; `handoffTargets`, signed in,
   most plan left first and picked, a spent one never), and one Move button that says how many. Not now hides it
   until a task fails on that harness again. On the phone the same card leads the Tasks list (`shell.list:top`), as
   Home isn't there. The UI derives the outage from the list rows' `stuck` with the server's rule (3 in 30 min), so
   it needs no read of its own and appears with the rows.
9. **An agent may reach `runtime.moveStuck`** (the user's harness through MCP, ADR-0040): it moves only tasks stuck on
   the named harness, only to another vendor's, each through the follow-up Continue on… sends, and refuses a task's
   own token (`EVERY_TASK`) as it touches every task. The agent's writes, exactly (this block supersedes ADR-0126's;
   `serve_mcp_tools` reads the newest one):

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
threads.fresh
threads.notesUpdate
workflows.edit
workflows.run
workflows.stop
```

## Consequences

- One click gets every stuck task going on another vendor, each with its latest turn, and each can go back.
- A vendor's wording we don't know is missed (no banner), never a false one on a task's own failure: the classifier
  is a list of phrases and 5xx codes said as errors, with tests for numbers in the work ("the 500 lines").
- Places it reaches (ADR-0040): the app and the phone (the banner over the rows' `stuck`), channels (the notice), an
  agent or the user's harness through MCP (`runtime_vendorDown`, `runtime_moveStuck`; refused to a task's own token,
  like `runtime.list`, as they touch every task).
- Edge check: Orca 1.4.291's automatic account switching is on the same vendor; this never does that.
