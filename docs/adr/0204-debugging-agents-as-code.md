# ADR-0204: Debugging agents as code: a workflow run's trace, and why/inspect/timeline/replay/test/diff/rerun/export over it; why-not for triggers, factories and crew

- Status: proposed
- Date: 2026-12-10
- Source: owner, 2026-12-10: "let's think about debugging tools we can provide for workflows and factories, agents,
  crew members etc. imagine a user creating a flow using agents as code and want to understand an issue in his flow",
  then "build all of it and run real world scenarios to check how useful each tool is and improve from there".

## Context

A workflow, a factory, a trigger or a crew member is code (ADR-0026) that runs agents. When it does the wrong thing,
the user had the run's view (each step's state and output) and each step's task, and nothing that said *why*: why a
step was skipped, what an `if` or a `foreach` read when it decided, what the prompt was after its `${{ }}` were filled
in, which step held the others up, whether a fix to the workflow would have changed the outcome, why a trigger didn't
fire on an event, why a factory looped, why a crew member takes no work. The runner made each of those decisions and
kept none of them.

## Decision

1. **A run's trace.** The workflows core records every decision as it makes it (`TraceEntry {at, node, kind, why,
   data}`: started, skipped, failed, finished, fanned, held, edited, stopped), with what it read: each `${{ }}` with
   its value, each path in it with the step it comes from and that step's state, and when a path read nothing, why
   (`tasks.find.output has no failures (it has text)`). A start records the prompt as sent (32k characters at most),
   the agent, model, effort, mode and attempt; an end records the output, where it came from (an output block, answer
   blocks, the answer's text), the cost and what an output schema missed. The host appends the entries to its own
   table `workflows_trace (run, seq, at, node, kind, why, body)` (a new kind of state: this ADR), on its own topic
   `plugin:wisp.workflows:trace.<run>`, kept 30 days (pruned at start). It is always on: the run you need it for is
   the one you didn't expect to fail.
2. **Read-backs over it**, each a read-only command (`workflows:read`), so an MCP tool and a CLI verb (ADR-0040):
   - `workflows.why {id, step?}`: each step's state in words with its reasons and reads; for the run, the root
     causes first (what failed by itself, what that held back, what was skipped and why, which steps ran on an empty
     read, what waits on you: a step whose task holds a permission prompt or a question), what `lint` finds, and how
     to pick up a run wisp's restart cut.
   - `workflows.inspect {id, step?}`: what each try was sent and gave, where its output came from, who read it.
   - `workflows.timeline {id}`: when each step was ready, waited and worked; the critical path, the slowest, the
     costliest, the one that waited longest.
   - `workflows.replay {id, spec?}`: the recorded outputs through the workflow (or an edited one) with no agent: what
     each step would do now. A step whose prompt changed isn't answered by what it recorded; it says an agent is needed
     from there.
   - `workflows.test {name|spec, tests?}`: flow tests (a workflow's `tests:`, additive) with no agent: given outputs,
     the states each step must end in and text its prompt must hold.
   - `workflows.diff {a, b}`: two runs side by side (the workflow, inputs, each step; a fan-out that changed is one
     line).
   - `workflows.export {id, format: json|otlp}`: the run and its trace as a file, or OpenTelemetry spans (OTLP/JSON) for
     the user's own tracing tool. A file, never sent anywhere: no integration, so no switch (D-0023).
3. **`lint`**: what a workflow reads that it can't get, found before it runs: a step it doesn't wait on, a field its
   output schema doesn't give (no schema: only `.output.text`). Said by `workflows.run` as it starts, by `test` and by
   `why`.
4. **Breakpoints and rerun.** `workflows.run {pause: [step]}` makes those steps' tasks with their prompt held (the
   runtime's held queue: read and edit it on the task, then Start now). `workflows.rerun {id, from, spec?, pause?}`
   (`workflows:run`) starts a new run of the workflow (or an edited one) with every step before `from` and not after it
   kept done with its recorded output. An agent's rerun runs under its own task, in its folder, at its mode or lower,
   as its `workflows.run` does, so it joins the agent's writes.
5. **Why-not elsewhere.** `automations.trigger.why {seq | event}` dry-runs one event (by its seq, or written out, or
   pasted from `wisp events tail --json`) through every trigger and crew wake and says, for each, what it would do or
   why not (another type, switched off, the key already taken, a filter or `if` false with the values it read, a paused
   member). A factory run keeps a history of its rounds (`RunView.history`, additive: each station's start and result,
   every loop back with what failed, how it ended), read by `factory.why {id}` (`factory:read`). `crew.explain {id}`
   (`crew:read`) says what a member's next job runs with and where each value comes from, where and in which folder,
   its limit and queue, what wakes it, why it takes no work now (paused, held, at its limit), and the note its agent
   reads first.
6. **The CLI prints them for a person** (`crates/wisp/src/debug_said.rs`): the generic table showed three scalar
   columns and none of the reasons. A JSON flag of a generated verb takes `@file` (`--spec @flow.json`).

## Tried on real runs (the owner asked for it)

On a dev wisp with real Claude agents: a workflow whose fan-out read a step with no output schema (it ended "done"
having fixed nothing), the fix to it (a schema; then a permission prompt the step sat on for six minutes), a trigger
whose `if` compared the wrong value and one on the wrong event, a factory whose check failed and looped back, and a
paused crew member. Each tool's first answer was judged and improved until it named the cause and the fix: `why`'s
reasons on the summary line, the output-schema hint, `lint`, "waits on you", the restart hint, replay's stale prompts,
the critical path through skipped steps, the collapsed fan-out diff, one line per factory event, `trigger why` as a
verb (it was taken for a prompt and launched a task) taking a pasted event and saying what it would start.

## Where it reaches (ADR-0040)

Every read above is a catalogue command, so an MCP tool (`workflows_why`, `workflows_inspect`, …,
`automations_trigger_why`, `factory_why`, `crew_explain`) and a CLI verb (`wisp workflows why <id>`, `wisp trigger
why <seq>`, `wisp factory why <id>`, `wisp crew explain <member>`). The agent's capability set already has the read
permissions; `workflows.rerun` joins its writes.

An agent asked about a run another task keeps (*Debug this run*, below; any agent given a run's id) may not read that
task (`runtime.get` of another task) nor every task's slots (`runtime.slots` is UI-only), so the lookup of *where* a run
is kept is wisp.workflows' own read (its `runtime:get`/`runtime:slots`, `ctx.root_call()`). What comes back is only that
run's view and trace, which the read-backs exist to show; the agent still can't read the task itself.

The agent's writes from here on (supersedes the list in ADR-0201), `workflows.rerun` added:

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
workflows.rerun
workflows.run
workflows.stop
```

## The UI

Mocks first (D-0056, `design/mockups/workflow-debug.html`); the owner picked **B** (2026-12-10): a **Debug** button in
the run board's head opens a panel beside the board (the kit's new `SideBySide`, at the side panel's width; a `Sheet` where the shell stacks, a phone) with three
tabs over the same reads: *Why* (`workflows.why`: what happened, the likely cause, each step's line and *Inspect*),
*Timeline* (`workflows.timeline` as the kit's new `TimeBars`: each step's wait then work on one axis, the critical path
in the accent) and *Step* (`workflows.inspect`: reads, readers, the prompt sent, *Rerun from*). *Ask an agent* is
*Debug this run*: `runtime.create` in the run's folder with its agent, told to read the run with `workflows_why` …
and propose a fix without applying it. A factory run's band menu has *History* (`factory.why`). The panel, `TimeBars`
and History load with `import()` when first opened (ADR-0011). Not the kit's `Split` for the panel: Split is Zag's splitter,
and a new lazy user of it split Zag's shared helpers (`timers`, `mutation-observer`) into chunks of their own, whose
names in the entry's preload list put the phone's first screen over its budget in CI; `SideBySide` has no grip (mock B
had none). The step facts are plain label-over-value rows for the same reason (`Facts` became a chunk of its own).

## Consequences

- A run's decisions survive it for 30 days; a run from before the trace still answers from its view (reads re-made
  against the outputs it kept).
- The trace costs one row per decision (a few per step), written with the run's view.
- Pure logic lives in `wisp-workflows-core` (`trace`, `debug`), `wisp-automations-core` (`why_not`),
  `wisp-factory-core` (`why_of`) and `wisp-crew-core` (`explain`), each with tests from the real runs above.
