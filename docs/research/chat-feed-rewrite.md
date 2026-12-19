# Chat feed rewrite: proposal

2026-12-18. Phase 1 of the owner's ask: "a full rework of the chat feed, radical, full rewrite… how to handle
subagents and show them, how to call the harnesses, how to show responses and continuation". Research on 8 apps is
in `chat-feed-competitors.md` (Orca, opencode TUI + desktop, T3 Code, Paseo, Multica, Zed, Cline, Claude Code).
Mocks: `design/mockups/chat-feed.html` (`?opt=A|B|C&state=running|done&theme=light|dark&w=phone`) and the PNGs next to
it. Nothing is built yet (D-0056: the owner picks first).

## 1. What is wrong today (measured, not guessed)

| # | Where | Problem | Evidence |
|---|---|---|---|
| 1 | Harnesses | **No token streaming at all.** Claude runs `-p --output-format stream-json` without `--include-partial-messages`; Codex `app-server` deltas and ACP `agent_message_chunk`s are buffered into whole `Text` events. Text arrives in jumps of whole paragraphs, seconds apart. | `plugins/claude/host/src/launch.rs:181`, `plugins/runtime/api/src/harness/event.rs` (`Text { text }` only) |
| 2 | Event model | A tool call is two unrelated events (`tool`, later `tool_output`/`tool_error`) joined by `callId` on the client. No explicit status: running/done/failed is **inferred**. A call that never ended keeps looking live. | `chat-steps.ts` `turnSteps`, `errorsByCall` |
| 3 | Client, per event | Every streamed event re-groups **every event the client holds** (`eventsByTurn(allEvents())`, all tasks), then rebuilds the turn's whole step list, then re-groups it. O(everything held) per event. | Bench `/tmp/feedbench/bench.ts`: 0.042 ms/event with an empty store → 0.548 ms/event at 20k held (M-series, unthrottled; the budget is a 4×-throttled CPU), before any DOM work |
| 4 | Client, page | `allTurns().filter(...)` over every task's turns, `quietSteps` maps every event, `count()` filters steps per call; the 462-line `TaskTurn` owns 30+ memos. | `task-page.ts:109-136`, `TaskTurn.tsx` |
| 5 | Rendering | No virtualization inside a turn; a 600-step turn mounts 600 rows × 7 nodes. The Ledger only folds *older turns*. | live wisp: 68 `timeline-step` × 7 kit nodes for an 8-turn task, 2 100 nodes in the feed |
| 6 | Behaviour | Quiet Chat mode alternates every narration line with an opaque pill ("Used 7 tools", "Ran 2 commands"): what tools, which commands, did they pass? You have to open each one. A finished turn stays the same length as the running one. | screenshots of this task in wisp 4477 |
| 7 | Subagents | Two models: wisp's own delegates draw a `HandoffStep` card; a harness's own subagents (Claude's Task tool, `parent` on `Tool`, TRY-24) are flattened into the lead's steps and only shown in the crew side pane. | `HandoffStep.tsx`, `TeamPane.tsx:104`, nothing in `frame/` reads `parent` |
| 8 | Two of everything | Running and finished turns are drawn by different code paths (`WorkingPanel` ticker vs `TurnTranscript` timeline vs quiet pills), the TUI derives its own. Rules drift. | `TurnTranscript.tsx`, `WorkingPanel.tsx`, `plugins/tui` |

## 2. What every fast app converges on (from the research)

1. **One flat list of typed items with stable ids**; tool status is a monotonic machine `running → done | failed |
   interrupted`, never backwards; a call that never ended closes as *interrupted*.
2. **Deltas on the wire, whole values in the store**: append-with-offset frames, then an `ended` frame with the full
   value so a client that joined mid-stream heals. Batched (first chunk at once, then ~60–100 ms).
3. **A token never touches the list**: structure (which rows) and content (a row's growing text) are separate
   signals; a token repaints one markdown tail.
4. **Fold the finished turn** to "Worked 4m · edited 2 files, ran 3 commands" + the answer. The running turn never
   folds. Failures, approvals and questions are never folded.
5. **Group consecutive calls into a sentence of counts** in first-use order ("Read 5 files, searched 2 times").
6. **Own the scroll follow logic**; keep the live tail out of the virtualizer; pin instantly, never smooth-scroll
   while following.
7. **Docked, not inline, for what needs you**: approvals, questions, todo/plan and the queue sit by the composer.

Best single ideas to steal: opencode's *commentary rule* (text before a run's last tool call is commentary and folds
with the work; the final text after it is the answer), Paseo's *head/tail split* and *group takes its first call's
id* (no remount when one call becomes a group), Multica's *lift the latest narration* under a collapsed fold, T3's
*server defers folded work* (a settled turn arrives as one line, body loads on expand), Orca's *upward scroll with
unchanged scrollHeight is the only thing that detaches follow*, Zed/Orca *live status line per subagent*.

## 3. The rewrite, end to end

```
harness process ──► parser (Rust, sans-IO) ──► runtime: item reducer ──► store: turn_item rows (durable)
   stream deltas        HarnessEvent + deltas        id, kind, status,            + live frames (ephemeral,
                                                      parent, monotonic           never written per token)
                                                                │
                                          projection (Rust, pure): items → feed rows
                                          (groups, commentary/answer, fold) shared by GUI · TUI · phone · CLI
                                                                │ sync topic: row upserts + text deltas
                                                                ▼
                    client: per-task feed store (Map by id, no global scans) ──► Solid view: keyed rows,
                    one signal per row, one per streaming text tail          follow machine, VirtualList for history
```

### 3.1 Calling the harnesses (streaming in)

- **Claude Code**: add `--include-partial-messages`; parse `stream_event` `content_block_delta` (`text_delta`,
  `thinking_delta`, `input_json_delta`) into `TextDelta{item, offset, text}`; the closing `assistant` message is the
  `ended` value. Tool calls get their item at `content_block_start`, so a call shows *before* its input finishes.
- **Codex** (`app-server`): `item/agentMessage/delta`, `item/reasoning/*Delta`, `item/commandExecution/outputDelta`,
  `item/started` / `item/completed` map 1:1 to item open / delta / end. Live command output streams too.
- **ACP agents** (Gemini, Grok, Copilot, Cursor, any added from Settings): `agent_message_chunk`,
  `agent_thought_chunk`, `tool_call` / `tool_call_update` (ACP already has statuses) stop being buffered.
- **opencode**: its SSE `message.part.delta` / `message.part.updated` map to the same items.
- Every parser emits the **same** normalised items (Paseo's `ToolCallDetail` idea): `shell{command, exit, output}`,
  `read{file, lines}`, `edit{file, +, −}`, `search{query, hits}`, `fetch{url}`, `subagent{child}`, `plan{todos}`,
  `ask{…}`, `mcp{server, tool}`, `other{name}`. The UI switches on `detail.kind`, never on a harness's tool name.

### 3.2 The item model (replaces `event` → `turnSteps` inference)

`turn_item { id, turn_id, seq, parent?, kind, status, started_at, ended_at?, detail, text?, out? }`

- `kind`: `user | text | reasoning | tool | subagent | ask | notice | patch`.
- `status`: `streaming | running | done | failed | interrupted | waiting` (waiting = needs you). Monotonic merge in
  the reducer, property-tested for any arrival order. A turn that ends closes every open item as `interrupted`.
- `parent`: the subagent item it ran inside (harness subagents) — one model for nesting.
- `out`: head + tail of output (as today), whole output on demand (`runtime.fullOutput`, honest "clipped" marker).
- Written once when the item opens, once when it ends; deltas in between go as **live frames** on the topic, never
  to the store (keeps ADR-0085/0100 write amplification; today's `Text` is written once anyway).
- Migration: the reducer can rebuild items from today's stored events, so old tasks draw in the new feed.

### 3.3 One projection, every frontend

A pure Rust function `project(items, prefs) → rows`, compiled for the server (TUI, CLI `wisp attach`, MCP
`wisp_session`) and shipped to the web client either as rows on the topic or as a tiny TS port with the **same
golden tests** (`test/goldens/feed/*.json`). Rows: `user`, `prose`, `group`, `tool`, `subagent`, `ask`, `notice`,
`worked` (the fold line), `answer`, `now` (the live tail line). Each row keeps the id of its first item, so a lone call
that grows into a group never remounts.

### 3.4 Client and rendering

- Per-task feed store: `Map<itemId, Signal<Item>>` + `Signal<rowIds[]>`. An event touches one item and, only if the
  row structure changed, the id list. No `allEvents`, no `allTurns().filter` (topic-scoped stores).
- Streaming text: one signal per text tail; markdown is already block-incremental
  (`packages/ui/src/content/markdown`), so only the last block re-parses. Client batching: per animation frame,
  with a 48 ms fallback for hidden tabs.
- History virtualized with the kit's `VirtualList` (measured heights kept per row id across remounts); the latest
  turn and the live tail are plain DOM, outside the virtualizer.
- Follow machine (pure, tested): follows while at bottom; only an upward scroll with unchanged `scrollHeight`
  detaches; "↓ Latest · N new" pill when detached; opening a row holds position (anchor on the toggled row);
  instant pin, no smooth scroll while following.
- One shared 1 s clock writes timers' `textContent`; spinners pause off-screen.

## 4. When to show what (the behaviour rules)

These rules are the same for every look below; the looks only change density.

| Item | Running turn | Finished turn | Opens to |
|---|---|---|---|
| Agent prose | streams in place, token by token | **commentary** (before the last tool call) folds into the work; the **answer** (after it) stays | — |
| Reasoning | one line "Thinking…" with elapsed, text hidden | hidden (Settings → Chat → Show thinking keeps it) | its text |
| Reads, searches, lists, fetches | grouped into one sentence of counts, newest call named live | inside the fold | file chips, each opens the file |
| Commands | the command line, live spinner + elapsed; output streams only while opened | inside the fold; **failed → visible**, last 5 lines of output inline | full output (head/tail, Show all) |
| Tests / builds (command recognised) | as a command | "Tests 48 passed, 1 failed" summary stays visible | the failures |
| Edits | file + `+N −M`, always visible | collapsed to "Edited 3 files +120 −8" line, still visible | inline diff; Changes pane |
| Errors, tool failures | visible, never grouped away | visible | the error |
| Asks / approvals | inline at the point **and** docked above the composer | the answer you gave, one line | — |
| Subagents | a live card: who, what, its current action, count, time | one line each: done/failed, what it came back with | its feed inline, or its task |
| Notices (retry, rate limit, compaction, harness switch, resumed) | thin divider line | kept, thin | details |
| The live tail | one "now" line: current action + elapsed + action count | becomes the "Worked 21m · 58 actions" fold line (same height: no jump) | the whole work |

Never fold under the reader: a turn where you opened something stays open when it ends. Failures, asks and
edits are never hidden by any preset. Settings → Chat keeps one switch for density (see §6), not five toggles.

## 5. Subagents and continuation

**Subagents, one model.** wisp's own delegates (`delegate` / `runtime_delegate`, their own tasks) and a harness's
own subagents (Claude's Task tool, Codex's, ACP's) become one `subagent` item where they were started:
- live: avatar (harness logo), name, what it was asked, its current action (the child's newest item), N actions,
  elapsed; several at once stack as one card with a row each (today's HandoffStep roster, kept).
- opened: the child's feed **inline**, drawn by the same projection one level indented (depth capped at 2; deeper
  opens its task). wisp delegates subscribe to `session:<child>` only while opened (T3: heavy live output only while
  expanded); harness subagents are already in the lead's items via `parent`.
- finished: one line per child: done/failed, its first sentence of report, files it changed, link to its task.
- the crew side pane stays, reading the same items.

**Continuation.**
- *Follow-up while running* (ADR-0217, it joins the turn): your message is drawn **at the point in the run where the
  harness took it** ("joined · 19:58"), not at the end. Queued (not joinable): a pending bubble docked above the
  composer, editable, with *Send now*.
- *Follow-up after the end*: a new turn; the previous turn folds (unless you opened it).
- *Steer / Stop*: Stop closes open items as `interrupted` and keeps what was said; the fold line says "Stopped
  after 4m".
- *Harness switch* (ADR-0125), *compaction*, *resume after a crash or a reload*, *usage-limit wait*: a notice
  divider; a resumed run continues the same turn's items (no duplicate prompt card).
- *Reload / another device mid-stream*: the snapshot carries every item; live text resumes from the `ended` value
  or the delta offset (resync on mismatch).
- *Answer blocks* (wisp blocks: diff, tests, checklist, preview, question…) stay exactly as today, after the answer.

## 6. The looks (pick one; the rules above hold for all)

| | A · Quiet | B · Rail | C · Phases |
|---|---|---|---|
| Idea | answer first: prose streams, work between prose is one readable line, a live "now" line, finished turn folds to one "Worked…" line | every action on a thin rail, grouped, results inline when they matter (failed output, test summary, diffstat), subagent nested on its own rail | the turn as a stepper of phases (Explore → Delegate → Measure → …), each with counts; subagents as lanes |
| Running | `chat-feed-A-running-{dark,light}.png` | `chat-feed-B-running-…` | `chat-feed-C-running-…` |
| Finished | `chat-feed-A-done-dark.png` | `chat-feed-B-done-dark.png` | `chat-feed-C-done-dark.png` |
| Phone | `chat-feed-A-phone-dark.png` | `chat-feed-B-phone-dark.png` | `chat-feed-C-phone-dark.png` |
| Like | Claude.ai, Codex app, T3 Code | opencode, Zed, Orca | none (new) |
| Risk | hides how the agent worked unless you open it | busiest; long turns are tall (needs the fold) | phase names need a model call or heuristics that will mislabel; most new code |

**Recommendation: A as the default and B as the "Detailed" preset of the same projection** (Settings → Chat →
Feed: Quiet / Detailed; replaces today's Transcript on/off + tool-call visibility). Both are cheap once the
projection exists; C is the most novel but its phase naming is guesswork, so I'd not build it now.

## 7. Build plan (after the owner picks)

Each phase is its own PR, behind **Settings → Chat → New feed** (off by default, D-0023) until the last one.

1. **ADR + item model + reducer** (Rust, `plugins/runtime/core`): `turn_item`, monotonic merge, rebuild from old
   events, property tests, goldens. Live text frames on the topic (as built: the existing topic-scoped `live` notice, no new wire message; ADR-0221 §2).
2. **Streaming parsers**: Claude partial messages, Codex deltas, ACP chunks, opencode; one harness per commit, each
   with a recorded-transcript golden.
3. **Projection** (Rust + TS port, shared goldens) with the §4 rules and the commentary rule.
4. **Client feed store + new `Feed` kit component** (rows, follow machine, VirtualList history, now line) — bench
   before/after: per-event cost must be O(1) in events held, 0 long tasks streaming on a 4×-throttled CPU.
5. **Subagents inline** (one model for delegates and harness subagents) + **continuation** (joined message in
   place, queue dock, notices).
6. **TUI, phone, `wisp attach`, MCP `wisp_session`** read the same rows; QA every state (running, done, failed,
   stopped, joined, queued, subagents, reload mid-stream) in Chrome desktop + phone, light + dark; switch on; remove
   the old `TurnTranscript` / `transcript-group` / `chat-steps` / quiet pills path.

Budgets to hold: initial JS ≤ 120 KB br (the feed is on the first screen of a task: the old path goes when the new
one ships, so the net should be negative), p99 patch latency, write amplification (deltas are never written).

## 8. Open questions for the owner

1. Which look: A, B, C, or A + B as presets (recommended)?
2. Token streaming for every harness (more live frames on the wire, no extra disk writes) — yes?
3. Thinking text: hidden by default with a Settings switch (as today), or a one-line "Thinking 12s" you can open?
4. Subagent depth inline: 1 level (then open its task) or 2?
