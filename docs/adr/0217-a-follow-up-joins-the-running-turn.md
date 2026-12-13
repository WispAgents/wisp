# ADR-0217: A follow-up joins the running turn

- Status: accepted (owner, 2026-12-13)
- Date: 2026-12-13
- Source: owner, 2026-12-13: "right now a follow up interrupt the sessions can we just continue in the harness or
  something similar of it's supported?", then "Build it: follow-ups join the running turn by default on Claude
  (fallback to interrupt elsewhere)". On by default by the owner's word, against D-0023's off-by-default rule for new
  integrations: this changes how an existing action behaves rather than adding one, and the switch stays in Settings.
  Builds on ADR-0183 (stream-json input, `Harness::interrupt`) and ADR-0158 (`Stdin::Stream`).

## Context

- **A follow-up sent while a task works interrupts it** (`runtime.followUp`: `interrupt`, the default). The decider
  (`queue::follow_up`) answers `Plan::Interrupt`, the runtime stops the turn (ADR-0183: an `interrupt` control request
  to a CLI kept running, else a signal), the turn lands *Interrupted*, and the follow-up starts a new one. Whatever the
  agent was doing (a test run, a long edit) is cut short and redone.
- **Claude Code can take a message mid-turn.** Measured on the owner's Mac (2026-12-13, `claude` 2.1.345, haiku,
  `-p --input-format stream-json --output-format stream-json`), a second user line written to stdin while the turn runs:
  - *during a tool call* (`sleep 8`): the CLI finishes the call, reads the line into the same turn, and answers once
    with one result that follows it (`num_turns: 2`, the reply ended with the word the line asked for);
  - *while it only writes text*: it ends that turn with its result, then runs the line as its **next turn on the same
    process** (a new `system init`, a second result).
  - With `--replay-user-messages`, the CLI echoes each user line it takes (`type: user`, `isReplay: true`) at the
    moment it takes it: before the result in the first case, after it in the second.
- **The other harnesses can't.** Codex (`codex exec`), OpenCode, Cursor, Copilot, Grok, Antigravity and the ACP ones run
  a process per turn with their prompt as an argument or a closed stdin; ACP itself only cancels and prompts again.
  Codex's `app-server` may steer a turn, but wisp doesn't run Codex that way: moving it is its own decision.

## Decision

1. **A follow-up joins the running turn when the harness can take one**, instead of interrupting it.
   `runtime.followUpJoins` (bool, **on** by default) switches it; Settings → Chat shows it under Follow-up behavior.
   Off, or on a harness that can't, a follow-up interrupts (or queues) exactly as before.
2. **The harness contract gains three additive pieces** (`wisp-runtime-api`):
   - `HarnessRun::join`: the runtime asks for a turn a follow-up may join (a task's own turn, not a side discussion's,
     a lean run or a fork's first, `runtime.followUpJoins` on). A harness that can launches with its input open for the
     turn; one that can't ignores it.
   - `Harness::join(live, text) -> Option<Vec<u8>>`: the bytes that hand `text` to the turn running on that process.
     Default `None`.
   - `HarnessEvent::UserMessage { text }`: the CLI took a user line (also in `wisp-harness-kit`'s event).
   Claude Code: `join` launches with `--input-format stream-json --replay-user-messages` (and closes stdin at the result
   when the process isn't kept, so it ends as before), `join` is the next stream-json user line, and the parser turns
   an `isReplay` user line into `UserMessage`.
3. **Only a plain prompt from you joins**: no harness, model, mode, attachment, team or `confirmLimit` of its own, not a
   slash command, not from an agent or wisp (`by`), and, sent without saying queue or not, not while the running turn is
   one the queue started (audit I3: it waits behind it, as before). The decider (`Plan::Join`) joins only where it would have interrupted, and never
   ahead of a follow-up already waiting to interrupt; Queue on, a held turn and an open question decide as before.
4. **No follow-up is lost.** The runtime keeps a handed follow-up in `Runtime::joining` until the drive writes it to
   the CLI; the drive keeps it (`Drive::joined`) until the CLI echoes it. When the run lets go, whatever wasn't taken
   goes back to the front of the queue (`release_run`), held if the run was stopped, so a Stop still holds everything.
   A follow-up that arrives after the turn's answer is in lets the lingering CLI go and runs next, as before.
5. **The turn waits for the follow-up's answer.** A result that comes while a follow-up written to the CLI isn't taken
   yet is held: the CLI is about to run it as its next turn, which this turn carries on with (same parser, which
   already counts several results on one process). Its echo releases the hold and the next result ends the turn. No
   echo within `JOIN_WAIT` (10 s), or the CLI exits: the held answer ends the turn, the process goes (never parked with
   a line it may still read), and the follow-up runs as its own turn. An interrupt in place (Send now) with a follow-up
   not yet taken stops the process instead, for the same reason.
6. **You see where it joined.** The drive writes a step into the running turn, `You added: <text>` (an `Answer` tool row, drawn as your reply bubble like `You answered:`), the
   moment it hands the follow-up over. Chat mode keeps these rows in every view but Zen, and the working line and
   the action count skip them (they are yours, not the agent's). `runtime.followUp` answers `joins: true` (additive), and the turn carries
   `ext["wisp.runtime"].joins` from its start, so the reply box draws no turn card of its own for a follow-up that
   joins (it would flash and vanish on the ack); one that doesn't still shows its turn at once.

## Where it reaches (ADR-0040)

- **wisp's app** (web, desktop, phone): the reply box; Settings → Chat.
- **The CLI and harness tools** (`wisp reply`, `wisp_task` reply, `runtime_followUp`): a plain follow-up joins; the answer
  says `joins`. An agent's reply (`by: agent`) and a message from another task interrupt or queue as before.
- **Every harness**: `Harness::join` is open to any plugin; only Claude Code implements it today.

## Consequences

- A correction typed while Claude works lands in the work under way instead of throwing it away; the transcript shows
  it in that turn.
- A turn may now hold two of Claude Code's turns (case two above). Its cost is counted from both; its per-model split is
  the last result's (as for a turn its background tasks woke).
- The turn stays one turn: there is no *Interrupted* card for a joined follow-up, and its words live in the turn's
  steps, not as a turn prompt of their own.

## Edge cases and their tests

| Case | Test |
|---|---|
| Taken mid-turn: one turn, one process, the follow-up shown in it, `joins: true`, the turn marked joinable | `plugins/runtime/host/tests/join.rs` `a_follow_up_joins_the_running_turn` |
| Taken after the answer: the turn waits and ends with the follow-up's answer | same file, `a_follow_up_taken_after_the_answer_carries_the_turn_on` |
| Never taken (the CLI exits): the answer ends the turn, the follow-up runs next | same file, `a_follow_up_the_cli_never_took_runs_next` |
| Stopped before it was taken: back in the queue, held | same file, `a_stop_keeps_a_follow_up_the_cli_never_took` |
| Switched off: it interrupts, the input closes after the prompt as before | same file, `switched_off_a_follow_up_interrupts` |
| A follow-up with a mode of its own interrupts | same file, `a_follow_up_with_extras_interrupts` |
| With keepRunning, a joined turn parks its process and the next turn reuses it | same file, `a_joined_turn_keeps_its_process_for_the_next` |
| The decider joins only where it would interrupt, never past a waiting interrupt or Queue | `plugins/runtime/core/tests/queue.rs` `a_follow_up_the_run_can_take_joins_the_turn`, `a_follow_up_joins_only_where_it_would_have_interrupted`, `random_operations_keep_the_queue_sound` |
| Claude: the echo of a user line is a `UserMessage`, a tool result stays one, a plain user line says nothing | `plugins/claude/core/tests/joined.rs` |
| Claude: `join` launches stream-json with the echo, `join_line` only for such a process | `plugins/claude/host/src/launch.rs` `join_keeps_the_input_open_and_echoes_what_it_takes` |
| The reply box draws no turn for a follow-up that joins, and does for one with extras | `packages/shell/test/queue-reply.test.ts` |
