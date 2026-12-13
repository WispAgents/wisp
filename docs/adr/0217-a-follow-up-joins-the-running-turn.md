# ADR-0217: A follow-up joins the running turn

- Status: accepted (owner, 2026-12-13)
- Date: 2026-12-13
- Source: owner, 2026-12-13: "right now a follow up interrupt the sessions can we just continue in the harness or
  something similar of it's supported?", then "Build it: follow-ups join the running turn by default on Claude
  (fallback to interrupt elsewhere)", then "add for other harness … do all of it in one PR, and check every one of
  them". On by default by the owner's word, against D-0023's off-by-default rule for new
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
- **The other harnesses, each measured on the owner's Mac the same day** (a turn running `sleep 15`, a second message
  written 8–9 s in, asking for a word at the end of the reply):
  - *Codex* (0.177.1): `codex exec` reads nothing after its prompt. `codex app-server` (JSON-RPC on stdio) has
    `turn/steer {threadId, expectedTurnId, input, clientUserMessageId}`: it answers with the turn's id and echoes the
    message as a `userMessage` item (with that client id) in the running turn.
  - *Antigravity* (`agy --input-format stream-json`): a second `user` event on its open input is read once the turn is
    answered (a `user_input` step, no text in it) and run as the next turn on the same process (a second `result`).
  - *ACP agents*: the protocol has no "add to the running prompt"; a second `session/prompt` on the session is up to the
    agent. Grok (`grok agent stdio`) queues it (`_x.ai/queue/changed`) and runs it after the first; OpenCode
    (`opencode acp`) folds it into the running turn and answers both prompts at once.
  - *Cursor* (`cursor-agent -p`: no `--input-format`), *Grok* and *OpenCode* as wisp runs them (`grok -p`,
    `opencode run`) and *Copilot* (`copilot -p`) take one prompt and read nothing more.

## Decision

1. **A follow-up joins the running turn when the harness can take one**, instead of interrupting it.
   `runtime.followUpJoins` (bool, **on** by default) switches it; Settings → Chat shows it under Follow-up behavior.
   Off, or on a harness that can't, a follow-up interrupts (or queues) exactly as before.
2. **The harness contract gains three additive pieces** (`wisp-runtime-api`):
   - `HarnessRun::join`: the runtime asks for a turn a follow-up may join (a task's own turn, not a side discussion's,
     a lean run or a fork's first, `runtime.followUpJoins` on). A harness that can launches with its input open for the
     turn; one that can't ignores it.
   - `Harness::joins(live) -> bool`: the turn on that process can take a follow-up. Default `false`.
   - `ParserInput::Join(text)`: the follow-up, to the run's driver, which writes what hands it over (it knows the
     run's state: a thread and turn id) or nothing when it can't now (the follow-up then waits for the turn's end).
   - `HarnessEvent::UserMessage { text }`: the CLI took a user line (also in `wisp-harness-kit`'s event). An echo that
     names no text takes the oldest follow-up written.
   The runtime closes a `join` run's stdin at its result when the process isn't kept, so it ends as before.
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

7. **Each harness that can, the way it can:**
   - *Claude Code*: launched with `--input-format stream-json --replay-user-messages`; the follow-up is the next
     stream-json user line; an `isReplay` user line is the echo.
   - *Codex*: a `join` run goes over `codex app-server` instead of `codex exec` (`wisp-codex-core::app`): the same `-c`
     config on its command line, `exec`'s own flags as the thread's params (`-m` → `model`, Full auto →
     `sandbox: danger-full-access`, `--dangerously-bypass-hook-trust` → `config.bypass_hook_trust`, `resume`/`fork` →
     `thread/resume`/`thread/fork`, `-i` → `localImage` input), `approvalPolicy: never` as `exec` runs. Its client turns
     the server's notifications into the `exec --json` lines `CodexParser` already reads, answers any request the
     server makes (turned down: nothing waits on you), and closes stdin at `turn/completed`, which ends the server. The
     follow-up is a `turn/steer`; its `userMessage` item with wisp's client id is the echo.
   - *Antigravity*: its input stays open; the follow-up is one more `user` event; a `user_input` step after the
     prompt's is the echo (no text: the oldest follow-up).
   - *ACP agents*: the follow-up is one more `session/prompt` on the session. The first prompt's answer is reported
     without stopping the agent (the runtime holds it); the follow-up counts as taken once the agent works on it (an
     update after that answer) or answers it, and the turn ends with the last prompt's answer. An agent that turns the
     prompt down never echoes it, so the runtime runs it as its own turn (rule 5).
   - *Cursor, Copilot, and Grok/OpenCode as wisp runs them*: no way in; a follow-up interrupts or queues as before.
     (Grok and OpenCode added as ACP agents join.)

## Where it reaches (ADR-0040)

- **wisp's app** (web, desktop, phone): the reply box; Settings → Chat.
- **The CLI and harness tools** (`wisp reply`, `wisp_task` reply, `runtime_followUp`): a plain follow-up joins; the answer
  says `joins`. An agent's reply (`by: agent`) and a message from another task interrupt or queue as before.
- **Every harness**: `Harness::joins` and `ParserInput::Join` are open to any plugin; Claude Code, Codex, Antigravity
  and every ACP agent implement them today.

## Consequences

- A correction typed while Claude works lands in the work under way instead of throwing it away; the transcript shows
  it in that turn.
- Codex runs go over `codex app-server` (marked experimental by Codex) whenever joining is on; switched off, they run
  `codex exec` as before. Its notifications are read as `exec`'s lines, so a Codex turn reads the same either way.
- An ACP agent that queues the follow-up (Grok) answers it as its own prompt: the turn's answer is the last one, the
  first stays a step in the turn.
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
| Claude: `join` launches stream-json with the echo; the follow-up is a user line | `plugins/claude/host/src/launch.rs` `join_keeps_the_input_open_and_echoes_what_it_takes` |
| An echo with no text (agy's) takes the oldest follow-up | `plugins/runtime/host/tests/join.rs` `an_echo_with_no_text_takes_the_oldest_follow_up` |
| Codex: exec's argv as app-server config and params; the handshake, a turn read as exec's, a steer and its echo, a steer turned down or too late, resume/fork/images, a failed turn, another thread's events and the server's requests | `plugins/codex/core/tests/app.rs`, `plugins/codex/core/src/app.rs`, `plugins/codex/host/src/launch.rs` `a_joinable_run_goes_over_the_app_server` |
| Antigravity: a `user_input` after the answer is the echo, then the next result | `plugins/antigravity/core/tests/joined.rs`; launch keeps stdin open: `plugins/antigravity/host/src/lib.rs` `the_prompt_is_one_user_event_on_stdin` |
| ACP: a follow-up the agent queues, folds (cancels for), turns down; none once over or stopped | `plugins/acp/core/tests/joined.rs` |
| End to end with the real CLIs (2026-12-13): Claude, Antigravity, Grok and OpenCode as ACP agents join (one turn, the answer follows the follow-up); Grok `-p` and OpenCode `run` interrupt as before; Codex's app-server path signed out ends with the sign-in card | manual, PR #1526 |
| The reply box draws no turn for a follow-up that joins, and does for one with extras | `packages/shell/test/queue-reply.test.ts` |
