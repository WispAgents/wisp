# ADR-0183: A task's harness keeps running between follow-ups

- Status: accepted (owner, 2026-12-06)
- Date: 2026-12-06
- Source: owner, 2026-12-06: "Every follow up we restart the harness or something? Why its slow" → "Yes we should keep
  them running until task is mark as done or waiting for schedule, make sure work for all harnesses not only claude".
  Extends ADR-0013 (the harness contract: a launch is plain data, the parser is sans-IO) and ADR-0158 (`Stdin::Stream`).

## Context

- **Every turn is a new process.** `Runtime::spawn_run` asks the harness for a [`Launch`], spawns it, and the drive
  loop (`drive.rs`) kills the CLI `LINGER` (3 s) after its result. A follow-up starts the CLI again with its resume
  flag (`claude -p --resume <id>`, `codex exec resume`, `opencode run --session`, …).
- **What a restart costs, measured on the owner's Mac** (2026-12-06, `claude` 2.1.x): the time to `system init` is
  **1.68 s** with the user's MCP servers and plugins and **0.47 s** with none. wisp's own servers for the run (wisp,
  wisp-history, a connector's) come on top. Then the CLI loads hooks (`SessionStart`) and reads back the whole
  conversation from disk (516 KB here). In one process, a second turn's `init` came **0.04 s** after its message.
- **Every harness can take a second turn without a restart**, in one of two shapes:
  - *stdin*: the process reads the next turn on stdin and answers with a result per turn. Claude Code
    (`--input-format stream-json`: one `init` and one `result` per user line, the same session id), Antigravity
    (stream-json user events: "closing stdin ends the session once that turn's result is out"), and every ACP agent
    (`session/prompt` again on the open session: wisp.acp, `cursor-agent acp`, `copilot --acp`).
  - *server*: a long-lived server holds the agent (its MCP connections, its loaded config) and a thin per-turn
    client prints the same JSON the native parser reads: `codex app-server` + `codex exec --remote`, `opencode serve`
    + `opencode run --attach`, `grok agent leader` + `grok --leader`.
- **In wisp, end to end** (a scratch `wisp serve` with wisp's own MCP servers, Claude Code 2.1.334 on Haiku, one-word
  answers): a follow-up turn took **10.1–10.2 s** cold and **0.9–2.3 s** on the parked process (the same pid for every
  turn); a follow-up interrupting a turn mid-tool ran on the same process in 1.7 s. `codex exec --json` gave its first event after 5.1 s cold and 0.09 s with `--remote` to an `app-server` already
  up, with the same events.
- The model rereading the conversation (the prompt cache) is not part of this: it costs the same in a warm process.

## Decision

1. **`runtime.keepRunning` (bool, off by default, D-0023; on by default since [ADR-0243](0243-less-between-you-and-the-agent.md))**: a task's harness process stays up after its turn and
   takes the next follow-up. Off: today's behaviour, unchanged.
2. **The contract (`runtime.harness@1`, additive):**
   - `HarnessRun::keep_running: bool`: set by the runtime on a task's turn when the switch is on and the run may stay
     (not a side run, a lean run, a fork, a probe-only run). A harness that keeps processes launches so it can
     take more turns (Claude: `--input-format stream-json` and the prompt as a stream-json user line on a
     `Stdin::Stream`); one that can't ignores it and launches as before.
   - `Harness::next_turn(&self, live: &HarnessRun, next: &HarnessRun) -> Option<Vec<u8>>`: the bytes that start
     `next` on the process `live` launched, or `None` when that process can't run it (default: `None`, every harness
     keeps working as today). The harness decides with `harness::same_process(live, next)`, which compares
     every field that reaches the argv, env or launch files (cwd, folders, mode, model, effort, system prompt, MCP
     servers, account, env, gate, lean, untrusted, plan flags, browser, skills, delegating, bin) and ignores the
     turn's own (prompt, attachments the harness can carry, prior counters, the probe). A turn with grants the
     process wasn't started with, a fork, or a fresh thread is a new process.
   - The parser is unchanged: each turn gets a fresh `driver(run)` with that turn's `prior`, so a harness whose
     counters add up over the process (Claude's `total_cost_usd`, `modelUsage`) still counts one turn alone.
3. **The runtime parks a finished turn's process** (`warm.rs`): once its result is in and its turn landed (the
   same writes as today, then `release_run`, which may start the next queued turn), the drive keeps the child, its
   output channel and its launch files, and waits for the task's next turn. `spawn_run` for that task first asks
   the parked process: if `next_turn` answers, the bytes go to its stdin, a new `Live` entry and a new turn drive
   start on the same child, and nothing spawns. Otherwise the parked process is let go and the turn spawns as
   today. Output while parked is read and dropped (logged at debug); the process exiting while parked removes it.
4. **When a parked process is let go** (stdin closed, then `Terminate` after the launch's grace):
   - the task is marked Done, archived or deleted (`runtime.setState`, archive, `runtime.delete`, `stop_and_wait`);
   - the agent schedules its own wake-up (`later.added` with `by: agent`): the turn that called `resume_later` ends
     and its process goes, as a timer may be days away;
   - the next turn can't use it (`next_turn` → `None`: a new mode, model, account, harness, folder, fork);
   - Stop, a crash or an error result during a turn (the process is not trusted for the next one);
   - a follow-up that interrupts a running turn (the default `runtime.followUp`) on a harness that can't interrupt in
     place. One that can (`Harness::interrupt`: Claude Code's stream-json `interrupt` control request) gets those bytes
     instead of a signal: the turn ends with its result (Claude Code's is `error_during_execution` mid-tool, which is
     the interrupt's own, not a failure) and the process takes the follow-up. No result within 10 s: it is stopped as
     before;
   - `runtime.keepRunning` switched off (every parked process goes), wisp.runtime switched off or the server stops (the
     plugin's scope, as today);
   - its folder is about to be removed (a worktree, after a merge, Done or a delete): wisp.worktrees asks through
     `runtime.folders@1` and waits for it to exit, as Windows refuses to delete a folder a process works in (2026-12-26);
   - **more than `runtime.keepRunningMax` (int, default 8) parked processes**: the one idle longest goes. Memory is
     the reason: a Claude Code process holds 200–400 MB.
5. **Per harness** (each its own PR after the runtime one; the switch covers only harnesses that answer `next_turn`):

   | Harness | Shape | How the next turn starts |
   |---|---|---|
   | Claude Code | stdin | `--input-format stream-json`; a `{"type":"user",…}` line per turn |
   | Antigravity | stdin | its stream-json user event; stdin stays open |
   | wisp.acp (any ACP agent) | stdin | `session/prompt` on the open session (the driver's `AcpClient` keeps its ids) |
   | Cursor | stdin | `cursor-agent acp` through the ACP client (`wisp-acp-core`) |
   | Copilot | stdin | `copilot --acp` through the ACP client |
   | Codex | server | a parked `codex app-server --listen` per account; each turn is `codex exec --remote <addr> resume …` |
   | opencode | server | a parked `opencode serve --port 0` per folder; each turn is `opencode run --attach <url> --session …` |
   | Grok | server | a parked `grok agent leader`; each turn is `grok --leader …` |

   A *server* harness parks its server, not the per-turn client: its `Launch` gains `server: Option<ServerLaunch>`
   (program, args, env, the line that says it's ready and its address), the runtime keeps one per
   `ServerLaunch::key` and puts its address in the turn's `HarnessRun::server`. That part lands with the first server
   harness, in its own ADR section update (a later ADR supersedes this table if a CLI's way changes).
6. **What the user sees:** nothing new besides the switch (Settings → Agents, *Keep agents running between
   follow-ups*). A parked process is listed under This computer with its task, as idle.

## Consequences

- A follow-up on a warm task starts in tens of milliseconds instead of seconds; the agent keeps its MCP connections,
  loaded skills and in-memory state between turns.
- Up to `keepRunningMax` CLI processes stay in memory while their tasks are open; Done, archive and scheduling let
  them go.
- A change wisp makes between turns that the process can't hear (a new system prompt part, a new connector, an account
  switch from the budget) starts a new process: `same_process` is strict on purpose.
- A CLI that leaves state across turns that a restart would have cleared (a stuck MCP server, a leaked background
  shell) now carries it: Stop or any error lets the process go, so the next turn is a clean start.

## Checks

| What | Test |
|---|---|
| A finished turn's process is parked and the next turn reuses it (one spawn, two turns) | `plugins/runtime/host/tests/warm.rs` `a_follow_up_reuses_the_parked_process` |
| On by default; switched off, two turns spawn twice | same file, `on_by_default_a_follow_up_reuses_the_process`, `switched_off_every_turn_spawns` |
| A turn the process can't run (`next_turn` → None) lets it go and spawns | same file, `a_changed_run_lets_the_parked_process_go` |
| Done, delete and an agent's `resume_later` let it go | same file, `done_delete_and_a_scheduled_wake_let_it_go` |
| An error or Stop isn't parked | same file, `an_error_or_stop_is_not_parked` |
| An interrupting follow-up interrupts in place and the same process takes it (its error result included) | same file, `an_interrupting_follow_up_keeps_the_process` |
| At most `keepRunningMax` parked, the oldest goes | same file, `the_idlest_goes_past_the_cap` |
| `same_process` ignores the turn's own fields, not the launch's | `plugins/runtime/api/src/harness/run.rs` `same_process_*` |
| Claude: stream-json input, the next turn's user line, a fresh parser per turn counts one turn | `plugins/claude/host/src/launch.rs` `keep_running_*` |
