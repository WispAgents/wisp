# ADR-0221: The chat feed is items projected from the event log, text streams as live frames, and one projection draws every frontend

- Status: accepted (owner, 2026-12-18: "Build A as the default and B as the Detailed setting… Yes to token streaming
  for every harness, thinking as a one-line 'Thinking 12s' you can open, subagents 1 level inline. Start with the ADR
  and the item model.")
- Date: 2026-12-18
- Source: owner, 2026-12-18: "a full rework of chat feed in wisp, radical and full rewrite… how to handle subagents and
  show them, how to call the harnesses, how to show responses and continuation". Research on 8 apps:
  `docs/research/chat-feed-competitors.md`; proposal and measurements: `docs/research/chat-feed-rewrite.md`; mocks:
  `design/mockups/chat-feed.html` (A Quiet, B Rail, C Phases). Builds on ADR-0004 (one write path), ADR-0044 (events
  at two speeds), ADR-0050 (egress masking), ADR-0051 (a task's topic is a turn window), ADR-0085/0100 (write
  amplification), ADR-0217 (a follow-up joins the running turn).

## Context

The feed is drawn from the turn's append-only event log (`Step { seq, t, activity }`), and every frontend infers the
rest on its own:

1. **No text streams.** Claude Code runs `-p --output-format stream-json` without `--include-partial-messages`; Codex's
   `app-server` deltas and ACP's `agent_message_chunk`s are buffered into whole `Text` events. Answers land a paragraph
   at a time, seconds apart.
2. **A tool call has no status.** It is a `tool` step and, later, a `tool_output` or `tool_error` naming its `callId`;
   the web client pairs them (`chat-steps.ts` `turnSteps`) and guesses running / done / failed. A call that never
   ended looks live forever.
3. **Per-event work grows with everything held.** Each streamed event re-groups every event the client holds, all
   tasks (`eventsByTurn(allEvents())`), then rebuilds the turn's steps: 0.042 ms/event with an empty store, 0.548
   ms/event with 20 000 events held (M-series, unthrottled; the budget is a 4×-throttled CPU), before any DOM work.
4. **Two subagent models.** wisp's delegates draw a hand-off card; a harness's own subagents (`parent` on `tool`,
   TRY-24) are flattened into the lead's steps and shown only in the crew pane.
5. **Running and finished turns are drawn by different code** (`WorkingPanel`, `TurnTranscript`, the quiet pills, the
   TUI's own), so their rules drift.

## Decision

### 1. The event log stays the one durable truth; items are its projection

No new table, no migration. A **feed item** (`wisp_runtime_api::feed::Item`) is derived from the steps by a pure,
incremental reducer (`wisp_runtime_core::feed::Reducer`):

- **Id = the `seq` of the step that opened it.** Stable across reloads, devices and frontends.
- **Kinds:** `text`, `thinking`, `tool`, `subagent`, `ask`, `blocked`, `error`, `notice`.
- **Status:** `streaming | running | done | failed | interrupted`, a **monotonic** merge: `streaming|running → done →
  failed`; `interrupted` only from `streaming|running`; nothing goes back. A terminal item never reopens.
- **Rules from steps:**
  - `tool` with `output` → `done` at once (a harness that reports calls once run); with a `callId` and no output →
    `running`, closed by its `tool_output` (`done`, the output kept as `out`) or `tool_error` (`failed`, the error as
    `out`); with neither → `done` (nothing can close it).
  - `tool` of kind `agent` → a `subagent` item: with a `callId` it is the harness's own subagent (`via: harness`) and
    steps whose `parent` names that call belong to it; without one it is wisp's hand-off (`via: wisp`, `done`; its
    children are the delegate tasks, found as today by its time).
  - `tool` of kind `ask` / `answer` → an `ask` item (`done`). Approvals stay on the session (`asked`), not here.
  - `tool_error` naming no known call → an `error` item (`failed`); `blocked` → `blocked` (`failed`); `notice` →
    `notice`; `text` → `text`; `thinking` → `thinking`.
  - An output or error that arrives before its call is held and applied when the call comes: **the final items depend
    only on the set of steps, never their arrival order** (property-tested). A repeated `seq` is ignored.
  - **Turn end** closes every open item: `interrupted` when the turn was stopped or failed, `done` otherwise.
- `apply(step)` returns the ids it changed (usually one), so a frontend patches one row per event: **O(1) in events
  held**.
- The reducer takes steps as the caller has them: the web client gets them masked at egress (ADR-0050); a server-side
  caller (TUI, MCP) masks first, as it does today.
- The web client runs a TypeScript port (`packages/client`, phase 4) checked against the **same goldens**
  (`plugins/runtime/core/tests/goldens/feed/`): steps in → items out. No item rows on the wire, no extra bytes.

### 2. Text streams as live frames, never stored per token

- A harness's parser emits **`HarnessEvent::Delta { text, thinking }`** for a piece of prose or thought being written
  (additive; never stored, so the v1 G6 goldens compare only what's kept). Who streams, as built:
  - Claude Code and Grok: `--include-partial-messages` (`stream_event` → `content_block_delta`, `text_delta` /
    `thinking_delta`), the main thread only; fixtures recorded from Claude Code 2.1.345 and grok 1.0.112.
  - Codex: `app-server` (`item/agentMessage/delta`, `item/reasoning/summaryTextDelta` and `textDelta`, checked against
    `codex app-server generate-ts` 0.177.1); a streaming run goes over the app server as a joining one does.
  - ACP agents: `agent_message_chunk` / `agent_thought_chunk`. Antigravity: its `agent_response` text deltas.
  - Not yet: opencode (`run --format json` prints text only when done; its ACP mode would stream), Cursor
    (`--stream-partial-output`, its format unrecorded here), Copilot and Gemini (not installed here to record). They
    show the whole block when it ends, as today.
- The runtime (`wisp_runtime_core::live`, pure) turns a turn's deltas into **frames** `{ key, thinking, after, offset,
  text, end }`: `key` is the block (`<turn>:<n>`); `offset` (UTF-16 units, as JavaScript counts) says keep that much of
  what you have, then append `text`; `after` is the `seq` of the turn's last stored step when the block began; `end`
  says the block is over. Frames are masked as stored prose is (ADR-0050) and only **up to the last whitespace**: a
  value still being written (a key's first characters) never leaves before it is whole enough to be recognised.
- **No new wire message.** Frames ride the existing ephemeral, topic-scoped notice (the kernel's `Notify` service):
  `Notice { kind: "live", data: { session, frames } }` on topic `session:<id>`, so only that task's watchers get them,
  batched one send per stdout read.
- Any stored step ends the open block (a harness may store a reasoning step and never its text). A client drops a
  block once it is ended and a stored step with `seq > after` is there: the stored `text` / `thinking` step **is** the
  final value, same text, no swap. A client that missed frames heals from it.
- Gated by the setting `runtime.newFeed` (off by default; `HarnessRun.stream`): off, no harness is asked to stream and
  nothing is sent.
- Write amplification is unchanged (nothing new is written); the p99 patch-latency budget covers live frames.

### 3. One projection, two densities, every frontend

`items → rows` is a pure function (phase 3) with the owner's rules (`docs/research/chat-feed-rewrite.md` §4), the
same in Rust (TUI, `wisp attach`, MCP `wisp_session`) and the TS port (web, desktop, phone), against shared goldens:

- **Quiet (default, mock A):** prose streams; the work between two messages is one sentence of counts ("Read 5 files,
  searched 2 times"); a live *now* line; a finished turn folds its work and commentary into one "Worked 21m · 58
  actions" line above the answer.
- **Detailed (mock B):** every action on a rail, grouped, with output inline when it matters.
- **Both:** failures, edits' `+N −M`, asks and subagents are never hidden; a turn you opened something in never folds
  under you; thinking is one line, "Thinking 12s", that opens to its text; Settings → Chat → Feed (Quiet / Detailed)
  replaces Transcript on/off and tool-call visibility.

As built (phase 3): `wisp_runtime_core::project::project(items, running, &Prefs) -> Vec<Row>`, pure. `Prefs` is the
density, Show thinking, and the ids the reader opened in this turn. A `Row` names its items (never copies them), is
keyed by its first item's id (a lone call that becomes a group keeps its key; `worked` takes its first folded item's,
`now` is `0`), and carries per-kind `counts`, `failed`, `t`/`end` and a subagent's `children`. Row kinds: `prose`,
`answer`, `thinking`, `group`, `tool`, `edits`, `subagent`, `ask`, `blocked`, `error`, `notice`, `worked`, `now`.
The rules:

- Reads, searches, fetches and the like in a row are one `group` (commands too when Quiet). A call that failed or was
  cut, an edit, an ask, a refusal, an error and a notice get a row of their own in every density and are never folded.
- A thought is a `thinking` row while the turn runs (it lasts until the next item begins); a finished turn keeps it
  only with Show thinking.
- A harness subagent's items (`parent` = its call) are its `children`, projected by the same rules one level deep; a
  subagent inside it stays one row (opening it opens its task). A wisp hand-off has no children here: its tasks are
  watched on their own topics while opened (phase 5).
- Quiet, running: a last `now` row names the open call (else the newest), every call so far and the turn's start.
- Quiet, finished, nothing opened: one `worked` row (every call's counts and failures, the work's start and end,
  `interrupted` when the turn was cut) folds the commentary, thoughts and calls that ended well; one `edits` row
  holds the edits; what's never hidden follows on its own rows; the prose after the last call is the `answer`. A turn
  that called nothing doesn't fold.
- What items don't carry is the frontend's to add from the turn's other data: an edit's `+N −M` (the turn's changes)
  and a test run's "48 passed, 1 failed" (output recognition, later).
- After the QA round (2026-12-19), the rules above changed so: Detailed draws every call as its own row (no groups);
  Quiet running leaves the call under way out of every group (it is on the `now` row only), and thoughts and failures
  join the group rather than split it (`failed` counts them). Quiet finished: the thoughts after the last call fold
  into the work; a thought is folded only with Show thinking; prose of `LONG_PROSE` (500) characters or more written
  before the last call stays on its own `prose` row; `worked` counts only the calls it holds, and is left out when it
  holds nothing and nothing failed (a turn that only edited). wisp's "Waiting on subagents" call is a `wait`, not a
  subagent. A call the turn's Stop killed (`Exit code 130/137/143`, "interrupted by user") is `interrupted`, not
  `failed`. Frontends: a settled call reads in the past ("Read a.ts", `settled_label`); a `wait` opens to one line per
  report; a wisp hand-off says how each subagent did (`handoff_said`); a live answer never shows its ```` ```wisp ````
  block. A combined command that read a .env file (`cat .env; python3 t.py`) masks only its `KEY=value` lines and
  those values elsewhere (`wisp_envmask::mask_env_lines`); a read of the file alone stays masked whole.
- After QA round 2 (2026-12-19): `failed` is always 0 on `worked` (the failed call keeps its own red mark) and `worked`
  is left out when it holds nothing. Long prose written before the turn's first held call, edit or shown row is a
  `prose` row above `worked`, not under it. The `edits` row counts distinct files. Quiet running: a settled thought
  joins a non-empty group with Show thinking, otherwise it is skipped. The `now` line names a call only while it is
  open ("Working · 3 actions" between calls). The turn machine masks a combined command's output (and its
  `tool_error`) by its `KEY=value` lines at write time; an early edit is dropped only when it repeats a stored one.
  `wisp attach` holds a turn whose hand-off names subagents it hasn't looked up yet, so the finished line names them.
- After QA round 3: `worked` shows only when it holds a call; otherwise what it would hold keeps its own rows. A
  call that fails takes back the early change its input promised (`Head::early_edits`). The web's edit figures chain
  a file's edits (an edit whose old text is inside an earlier one's new text rewrites it), so they equal the diff;
  each edit row reads its own (`file#n`). The feed has one slot in `TurnView` (`feed`), above the working panel and
  the answer alike, so its node never moves at the turn's end. Settled labels turn every clause's verb past;
  a wait report that is only a block says its block's words. Claude Code sends the answer it writes after a tool
  call in one burst after a hidden thought (measured: every text delta in the same instant), so that answer
  can't stream; prose before the first call does.
- After QA round 4: the drive's live list of changed files is the turn's as it is now (a take-back shrinks it; it was
  sliced by a count and panicked). The answer's `diff` card chains edits too (`chainEdits` in `@wisp/ui/pure`, shared
  with the figures) under the path the block names. `wisp tui` reads figures from the turn's recorded changes, chained
  (Claude's edit steps carry no diff). A failed file change reads "Couldn't edit a.ts". `feed_words::relative` takes
  the task's folder (and macOS's `/private` form) off paths in the TUI, `wisp attach` and `wisp_session`.
- Cost: linear in the turn's items, ~13 µs for 128 items and ~185 µs for 3,048 (release build); a frontend
  re-projects a turn once per batch of events, never per event.
- Goldens: `plugins/runtime/core/tests/goldens/feed/rows.cases.json` names each case (steps files, the end, the
  prefs) and `rows.<case>.json` pins its rows; the TypeScript port runs the same cases.

### 4. Subagents and continuation

- Harness subagents and wisp delegates draw **one** subagent row: who, what it was asked, its current action, its
  count and time; opened, its feed inline **one level deep** (a delegate's topic is watched only while open), deeper
  opens its task.
- A follow-up that joins the running turn (ADR-0217) is drawn where the harness took it; a queued one docks above the
  composer; Stop closes open items as `interrupted`; a harness switch, compaction, a resume and a usage-limit wait are
  `notice` rows.

As built (phase 5):

- **One delegation, one row.** A harness reads wisp's `delegate` tool as an agent call (it has a call id), and wisp
  writes its own hand-off ("Delegated to a, b", no call) while that call runs. The projection joins them: a hand-off
  joins the newest agent call with no subagent steps of its own that was opened before it and hadn't ended. The row
  keeps the call's key, and the `now` line doesn't count the hand-off again. Rust and TypeScript agree on four new
  golden cases (`rows.{quiet,detailed}.delegate.{running,done}.json`), and the 400-turn property now writes hand-offs.
- **A wisp delegate opens inline.** The joined row is drawn by shell-task's hand-off card (who, status, time, live).
  With the new feed on, a subagent's row opens its feed in place (`SubtaskFeed`, `@wisp/shell`, loaded with
  `import()`), and the arrow beside it opens its task. Its task's topic is watched only while it's open. Inside, a
  hand-off of its own stays one row: deeper opens its task. Opening one keeps the card from folding under the reader.
- **A harness subagent** (`parent` = its call) says what it does now (its newest open call), its count and, once
  done, its time; its rows are one level deep. Claude Code's own Agent tool is turned off in wisp's tasks, so this
  path is pinned by the goldens and the named test, not by a real run.
- **Continuation.** A follow-up that joined the running turn (`tool: answer`, "You added: …") is your reply bubble
  where the harness took it, in every density. A queued follow-up stays in the dock above the reply box; Stop closes
  open items as `interrupted` (§1); the harness-switch divider (`shell.turn:head`) and compaction (`by: compact`)
  stay where they are, outside the feed.
- **Detailed** draws a group of one call as that call's own row (no "Used 1 tool · 1"); Quiet keeps its one line.
- A message with ```` ```wisp ```` blocks and nowhere to draw them (a delegate's answer inside its lead's) shows its
  words, never the fence as code.

### 5. Shipping

Behind **Settings → Chat → New feed** (`runtime.newFeed`), off by default, until the old path (`TurnTranscript`, `transcript-group`,
`chat-steps`, the quiet pills, `WorkingPanel`'s ticker) went in phase 6. Phases: (1) this ADR + the item
model; (2) streaming parsers + live frames; (3) the projection; (4) the client feed store + kit `Feed`; (5) subagents
inline + continuation; (6) TUI, phone, attach, MCP, QA, switch on, old path out.

As built (phase 4): `packages/client/src/feed.ts` ports the reducer, the projection and the live splice; its test runs
every golden above (`packages/client/test/feed.test.ts`). `createTurnFeed(turn, running)` holds one turn: `push` the
new steps, `end` it, `live` frames in, and `rows(prefs)` a computed that hands back the same row object when a row
didn't change, so a keyed list moves nothing. The kit draws it with `ChatFeed` (`packages/ui/src/transcript/Feed.tsx`,
Timeline's rows, keyed). The shell maps rows to entries (`FeedView.tsx`) and feeds the store from the task's events and
`live` notices (`turn-feed.ts`); what the reader opened is frozen when the turn ends. The working line reads the `now`
row (Quiet) or counts the calls (Detailed). The finished fold says the turn's whole time, as its footer does; the row's
`t`/`end` stay the work's. Density is a reader setting, `settings.chatFeed` (`quiet` | `detailed`), shown under the
switch. The feed code ships in the lazy task chunk, never on the first screen.

As built (phase 6): the switch is gone. Every harness run streams (`run.stream` is always on) and every task draws in
this feed; `runtime.newFeed` is no longer declared. The old path is out: `TurnTranscript` (only its `Step` row, its
output helpers and `MessageBody` stay, used by the feed), `transcript-group` and the *Tool calls in chat* modes.
`chat-steps` stays, flat, as the text Find and Copy as Markdown read. `settings.chatToolCalls` is no longer declared
either: on start, a saved `showAll` becomes `settings.chatFeed = detailed` once (owner, 2026-12-18), and the rest read
as Quiet, the default. The reducer and the projection moved from `wisp-runtime-core` to `wisp-runtime-api`
(`feed_reduce`, `feed_project`; core re-exports them) so other plugins' crates may use them (rust-layers). With them is
`feed_words`: the words a row says in plain text (`said`, `counts_line`, `plain_lines`) and the live-text splice
(`LiveText`). The three text frontends draw the same rows with it:

- **`wisp tui`** (`crates/wisp/src/tui/feed_draw.rs`): each turn's rows, then its live text, then the `now` line; the
  reader's Quiet/Detailed and Show thinking come from the same settings; a row opens as the web's does.
- **`wisp attach`** (`plugins/cli/core/src/attach_feed.rs`): prints a row once it can't change (every row but the
  last while the turn runs), a group as one line, then *Worked 12s · 5 actions* when the turn ends; an ended turn's
  last prose is its answer, printed whole below, never also as a row. The transient line is the live text, "thinking"
  or the `now` line.
- **`wisp_session`** (MCP): a "What it did:" section of at most 20 lines from the Quiet rows, read through the same
  `.env` mask as every read (fail closed).

Wait and background calls count as nothing (v1 R3-09), in Rust and TS alike: a group of them alone says its newest
line. In the web feed, an entry draws its body once per key (`ChatFeed`'s `Entry` reads it untracked), and FeedView
reads items under `version`, so a new batch never rebuilds a message or a call row. A Reveal or a Find hit inside a
closed group, the Worked line or a subagent opens every row that holds it.

## Consequences

- Old tasks draw in the new feed with no migration: their steps are the input.
- A tool call's state is a fact on one item, not a guess spread over three files.
- The web client keeps a TS port of the reducer and the projection; the goldens are what keep the two equal. Wasm was
  rejected: a new toolchain and bundle weight on the first screen for ~300 lines of logic.
- Streaming adds wire frames, not disk writes. A client that drops frames heals from the durable step.
- Ruled out: storing items as rows (double writes, a migration, and a second truth beside the log); per-token store
  writes; frontend-specific grouping rules.
