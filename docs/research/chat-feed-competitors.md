# Chat feed: how the competitors build it

Research for the wisp chat-feed rewrite. 2026-12-18. Sources: shallow clones of each repo (HEAD of the default
branch on 2026-12-18), read only; nothing was built or run. Paths in each app section are relative to that app's
clone root. Apps: **Orca** (stablyai/orca), **opencode** (sst/opencode → anomalyco; both the terminal TUI and the
Rust "Rune" desktop/web app), **T3 Code** (pingdotgg/t3code), **Paseo** (getpaseo/paseo), **Multica**
(multica-ai/multica), **Zed** agent panel (crates/agent_ui + crates/acp_thread), **Cline** (VS Code webview), and
**Claude Code**'s TUI (closed source: from public docs and observed behaviour, not code).

> Layout surprises: opencode no longer has `packages/opencode` / `packages/app`. Its TUI is `packages/tui`
> (Solid on opentui), and its desktop **and** web app is now a Rust GPU app (`packages/desktop`, compiled to
> wasm for the browser) that ports the old Solid desktop. Zed's GPUI moved out of the repo, so `ListState`
> internals (SumTree of measured heights) are described from its call sites, not its source.

---

## Part 1. Synthesis

### (a) Comparison table

| | Orca | opencode TUI | opencode desktop (Rune) | T3 Code | Paseo | Multica | Zed | Cline | Claude Code TUI |
|---|---|---|---|---|---|---|---|---|---|
| Stack | React 19, Electron | Solid + opentui | Rust GPU UI, wasm on web | React 19 + Effect atoms | Expo RN + RN-web | React 19 + TanStack Query | Rust GPUI | React, VS Code webview | React + Ink |
| Item model | journal items `{itemId, revision, body}`; tool `running/completed/failed` (+`endedAs`) | message = one model step; parts text / reasoning / tool `streaming→running→completed/error`; `idle` message ends a turn | same schema, Rust mirror; `TextPhase::{Commentary, FinalAnswer}` | turn items with 8 statuses `idle…interrupted`; whole-item upserts | typed rows; tool `running/completed/failed/canceled`; normalised `ToolCallDetail` | one row per event (text/thinking/tool_use/tool_result/error), paired by `call_id` | `Vec<AgentThreadEntry>`; tool 8 states incl. `WaitingForConfirmation`, `Paused` | flat `ClineMessage` ask/say; status inferred | n/a |
| Wire for streaming text | `textAppend{from,text}` per item; store holds whole items | ephemeral `*.delta`, durable `*.ended` with full text; server 100 ms (first chunk now) | same + hub merges same-part deltas | `text-delta{offset,chunk}`; offset mismatch → resync (≤2 then off) | server coalesces 60 ms | daemon seals text frames ~150 ms (first at once); no deltas | ACP chunks appended to a Markdown entity | partial message replaces whole by `ts` | n/a |
| Client batching | 48 ms, text only; everything else at once | 10 ms Solid `batch()` | per frame | per received batch, contiguous offsets merged | rAF raced with 48 ms timer | leading edge, then 100 ms | 16 ms reveal ticks | none | Ink live region |
| Isolating the token | re-project only the changed row | rows hold refs; one `<markdown>` re-renders | per-part generation in memo keys | "quiet structure" selector + per-message text atom | head/tail split; tail identity unchanged | WeakMap per run; only tail run rebuilt | `EntryUpdated(ix)` | `memo(deepEqual)` row; whole pipeline reruns | `<Static>` for finished items |
| List | patched @tanstack/react-virtual, arithmetic height estimates | none: 40-row tail mount budget, backfill 60 | own virtual list, width-bucketed estimates | LegendList, per-long-message item type | web: TanStack for old history only (>100 rows); native: LegendList | react-virtuoso + content-based estimates | GPUI `list` + `ListState`, 2048 px overdraw | react-virtuoso, `increaseViewportBy` hacks | terminal scrollback |
| Streaming markdown | top-level blocks memoised, tail repaired with `remend` | opentui native markdown, `streaming` flag | prefix memo at last safe blank line | WASM parser, blocks cached, tail-only | sealed 2000-char parts + stabiliser | full re-parse per 100 ms; closed fences only for mermaid/html | own incremental Markdown entity | full re-parse | n/a |
| Paced reveal | shared scheduler, ≤¼ main thread, word fade | no | "drip", markdown-safe cursor, 60/120 Hz | fade-in only | backlog/150 ms per frame, grapheme-safe | no | backlog drains in 200 ms at 16 ms ticks | no | no |
| Follow rule | only an upward scroll with unchanged scrollHeight detaches; re-arm ≤4 px | opentui stickyScroll, exact | Following / Detached / Anchored | `following / released`; end band 40 px | detach only on real upward input in the last 100 ms; 64 px | input "claim" confirmed by scroll event; 120 px | `FollowMode::Tail` | wheel-up / keys flag; Virtuoso at-bottom 10 px | n/a |
| Jump button | glass ↓, hidden within 48 px, plus a "New" marker row | "Jump to latest ↓" bar | when > 1 screen up | pill with summary, 150 ms show debounce | ↓, no count | > 1 screen, hides < 0.5 screen; "new reply" label | none (tail follow) | yes | n/a |
| Group consecutive tools | "work run" with first-use-order sentence | path-per-part tree; "low" verbosity folds all non-text | Compact preset; "Edited 2 files · Ran 3 commands" | same run + attempt; top-2 buckets sentence | run of 2+ → one row with the first call's id | ≥ 3 same-tool calls; shell never | none | read/list/search only: "Cline read 3 files…" | "Read 3 files" |
| Finished turn folds | yes: "Worked for Ns", answer stays | no (only groups) | yes: commentary rule | yes: "Worked for 1m 12s"; server defers folded body | yes (default `collapseTurns`) | yes: one process fold | no | no (completion auto-collapses when not last) | no |
| Thinking | live in the tail line; collapsed 1-line row after | `show / hide`; hidden = "Thought: title · N steps" | grouped | one-line live thought; folded after | grouped as "Thought" | collapsed preview | `Auto / Preview / AlwaysExpanded / AlwaysCollapsed` | constrained box while streaming | hidden (transcript mode shows it) |
| Approvals | slot above composer; receipt replaces row | replaces composer; blocked tool stays below the group | dock replaces composer | inline card + composer actions | card in list footer | none (headless) | inline in card + mirrored above composer | buttons above composer | replaces input |
| Subagents | sheet with child transcript; roster row | navigate into child session | event rows + capsule | child threads; status rows | launch marker; own tab | none | card with last 8 entries, open full | status row | nested last few tools |
| Todos | docked under feed | block in feed | hidden in feed; pill | standalone row + side panel | card in feed | generic tool row | plan above composer | n/a | under spinner |
| Queued msgs | composer tray | dock above composer | inbox strip | list footer | composer | above composer | activity bar | n/a | dim lines under input |

### (b) What most of them converge on

1. **One flat ordered list of typed items with stable ids**, not nested messages. A turn is derived (between user
   prompts, or an explicit end marker: opencode `idle`, Zed's `entry_is_finalized_turn_end`). Tool status is a small
   **monotonic** state machine: running → completed | failed | canceled/interrupted. Merges never go backwards
   (Paseo `mergeAgentToolCallStatus`, opencode guards `success` only from `running`). A tool that never ended is
   closed as "interrupted", never left spinning (Orca `endedAs`).
2. **Deltas on the wire, whole values in the store, and a resync path.** The append carries an offset or sequence
   number (T3 `offset`, Cline `ts/seq/epoch`, Paseo `seq`, Multica `seq`). The end event carries the full final text
   so a client that joined mid-stream heals (opencode `*.ended`). A part whose start the client missed ignores
   deltas until its end event (opencode).
3. **Batch at every hop.** Server 60–150 ms with **the first chunk sent at once** (opencode, Multica). Client 10–100 ms
   or once per frame (Paseo races rAF with a 48 ms timer so hidden tabs still advance). Only streaming text is
   delayed; tool calls, removals and prompts apply at once (Orca's coalescer bypass).
4. **A token never touches the list.** Every fast app separates the streaming text from the row structure: Paseo's
   head/tail arrays, T3's "quiet structure" selector plus a per-message text atom, opencode TUI rows that hold only
   refs, Orca re-projecting only the changed row, Zed's `EntryUpdated(index)`. Derived arrays are cached in
   `WeakMap`s keyed on array identity (Paseo, Orca, Multica).
5. **Streaming markdown = settled blocks + one live tail.** Split at the last safe top-level blank line; memoise the
   settled prefix; re-parse only the tail; repair the tail's unclosed `**`, links and fences (`remend`, Paseo's
   stabiliser, opencode's drip cursor). Fall back to a full parse for document-wide syntax (reference links,
   footnotes, `$$`, HTML). Mermaid, HTML previews and "Run" buttons appear only after the fence closes. Keep the
   block split after the stream ends so the selection survives (T3, Orca).
6. **Paced reveal** turns bursty batches into steady typing. The step is proportional to the backlog over a short
   horizon: Zed 200 ms at 16 ms ticks, Paseo 150 ms per frame, Orca one shared scheduler capped at a quarter of
   main-thread time. Copy, find and geometry use the full text, not the revealed slice.
7. **Hand-rolled follow state machine.** Nobody trusts a library's stick-to-bottom alone. The rule they all reach:
   **only real upward user input detaches**: a wheel, touch, key or scrollbar input, confirmed by the scroller's
   own scroll event. Growth, collapse, programmatic scrolls and one-frame "left the end" blips never detach. The
   end band is 40–120 px; re-arm by coming back to the end. Re-pin inside the ResizeObserver callback, before
   paint. Text selection detaches (opencode desktop, Multica, Orca).
8. **Expanding never moves what you clicked.** Opening a disclosure while detached keeps the trigger edge fixed
   (Paseo `holdRow`, opencode `Anchored{key}`). While following, opened content grows upward and the end holds.
   Expanding something long while following pauses following so the user reads it from the top (Zed).
9. **Consecutive tool calls collapse into one sentence row.** Text breaks a run; questions and approvals stand
   alone; failures break or tint the group. The label is a sentence of counts in **first-use order**: "Read 3
   files, searched 2 times and ran a command" (Orca, T3 top-2 buckets, Paseo, opencode "Edited 2 files · Ran 3
   commands", Cline "read 3 files"). While live, the row shows **the current step's verb and target** with a
   shimmer ("Running command…", "Reading src/x.ts").
10. **A finished turn folds its work and leaves the answer.** Orca, T3, Paseo, opencode desktop and Multica (5 of
    the 7 GUI apps): when the turn settles, everything except the final assistant prose folds behind one row ("Worked
    for 1m 12s" / "Edited 3 files and ran 2 commands"). The running turn never folds. Errors, approvals, question
    answers, compaction markers and things that outlive the turn (subagent rosters, task lists) stay visible.
11. **Open prompts live by the composer, not in the scroll.** Approvals and questions replace or sit above the
    composer (Orca, both opencodes, Cline, Claude Code; Zed mirrors its inline card there). After they are answered, a
    compact receipt stays in the feed (Orca).
12. **Durable side state is docked, not streamed into the feed**: the todo/plan list (Orca, Zed, opencode desktop),
    queued messages (all of them), edited-files summary (Zed's activity bar).
13. **One live status line at the tail** with a priority ladder: stopping > retry countdown ("Rate limited ·
    retrying in 12s (2/5)") > compacting > current activity > Thinking > Working, plus an elapsed timer. When the
    turn ends it **turns into the footer at the same height** (opencode desktop, Paseo).
14. **Subagents are their own thread.** The parent shows a status row or roster (state, current operation, tokens,
    time) that opens the child in a sheet, tab or route. Only Zed (last 8 entries with a fade) and Claude Code (last
    few tools) preview child work inline.

### (c) The best individual ideas worth stealing

1. **Commentary rule for folding** (opencode desktop `turns/mod.rs`): within a run, text *before the run's last tool
   call* is commentary and folds into the activity group; the provider's `phase: commentary | final_answer`
   overrides it. It's a simple, explainable rule that works while streaming too.
2. **Server defers folded work** (T3): a settled turn arrives as "Worked for 2m" plus a cursor; the body loads on
   expand with a skeleton and a retry line. Long histories stay cheap to open.
3. **Head/tail split** (Paseo): streaming kinds live in a tiny `head` array; any other item flushes it into `tail`.
   Every history memo is a WeakMap hit during streaming.
4. **Group row takes its first call's id** (Paseo): a lone tool call grows into a group without remounting, so
   hover, shimmer and open state survive. Same idea: Multica keys the live run and the saved reply as `task:<id>` so
   settle is a prop change, not a remount.
5. **Lift the latest narration** (Multica): while tools run inside a collapsed fold, pull the agent's latest
   sentence out below it ("that is the line the user needs to act on").
6. **"Only an upward scroll with an unchanged scrollHeight detaches"** (Orca) and **input claims confirmed by the
   scroller's own scroll event, with accumulated displacement** (Multica): both are pure, testable functions.
7. **The tail seals into the footer at the same height** (opencode desktop, Paseo `TURN_FOOTER_CONTENT_HEIGHT`), and
   **each row carries its own top spacing** (opencode `rhythm.rs`), so a row that arrives never makes a settled row
   above it grow.
8. **Anchor the new prompt at the top** (T3): when a turn starts, the user's message pins near the top with empty
   end space below, and the answer streams downward under it (ChatGPT-style). Released by tool activity or by
   scrolling.
9. **A "New" marker on return** (Orca): when the reader comes back to the end, mark the first row that arrived or
   grew while they were away. Multica changes the jump label when a reply landed.
10. **Don't fold under the reader** (Paseo): if the reader had a tool call open when the turn ended, that turn stays
    unfolded. Zed: a thinking block the user toggled is never auto-collapsed.
11. **Honest truncation** (Multica tri-state `output_truncated`; Zed's tooltip "Output is X long, only Y was sent
    back to the agent"; Orca's "Show full output" fetches the full item on demand). Keep display clipping separate
    from source loss.
12. **Subscribe to heavy live output only while expanded** (T3 `CommandOutputPanel`: "collapsed rows and other
    threads receive nothing"). Multica's server slows the daemon's report rate from 150 ms to 10 s when nobody is
    watching.
13. **Timers write `textContent` from one shared 1 s clock** (T3 `tickTextContent`, Orca's leaf clock component);
    shimmer animations pause off-screen through an IntersectionObserver (T3).
14. **Size estimates without DOM reads**: arithmetic estimates (Orca), width-bucketed estimates (opencode),
    measured heights kept per row key across remounts (Orca, Paseo), per-long-message item type (T3). Paseo
    virtualizes only *old* history: the newest ~20–60 rows (aligned to a turn) and the live head are plain DOM, so
    streaming never fights the virtualizer.
15. **Detail presets instead of ad-hoc toggles** (opencode desktop: Shell / Edit / Thinking / Subagents / Notices /
    Tools / Commentary × `Separate | Grouped | Hidden` with presets Everything / Detailed / Compact / Quiet /
    Messages-only; T3: `showAll | hideSuccessful | hideAll | zen`). Failures are always forced visible.
16. **Category sentence in first-use order** reads like a narrative of the work; while live the row names the newest
    call even if it finished within one frame, so it never flickers to "done" between calls (Orca).
17. **Convergent replica reducer** (Cline `messageReducer.ts`): identity `ts`, freshness `seq`, fence `epoch`,
    property-tested for any arrival order. A good model for a delta channel plus snapshots.
18. **Normalised tool detail from the server** (Paseo `ToolCallDetail`: shell / read / edit / search / fetch /
    sub_agent / plan / unknown): the UI switches on `detail.type` and never on a harness's tool name.

### (d) Pitfalls seen

- **Size.** Every polished feed is enormous: Orca's native-chat about 215k lines with tests, opencode desktop's
  timeline crate 82k, T3's `ChatView` 5k + `MessagesTimeline.logic` 3.4k, Paseo `strategy-web` 1.8k + `view` 2k,
  Multica's dialog 2.2k + chat list 1.8k, Zed `thread_view.rs` 16.5k. Most of it is scroll edge cases and special
  rows. Budget for a small core and push special rows to plugins.
- **Two of everything.** T3 derives web and mobile rows in separate 3k+ line pipelines; Paseo has two scroll engines
  (web TanStack, native LegendList); Multica renders one run three different ways with different limits. Rules
  drift. Keep one pure projection shared by every frontend.
- **Fighting a third-party virtualizer.** T3 works around LegendList quirks (commits a frame late, double-subtracts
  insets); Orca patches TanStack options; Cline uses `increaseViewportBy={{bottom: MAX_SAFE_INTEGER}}` and
  re-scrolls at 40/70/500 ms. Owning the follow logic and keeping the live tail out of the virtualizer avoids this.
- **Inferred status.** Cline infers tool state from `partial`, ask kinds and the presence of `cost`; Multica derives
  "pending" from an unpaired `tool_use`. Explicit status with a monotonic merge is simpler.
- **Whole-transcript work per token**: Cline's filter/group pipeline with `JSON.parse` in hot filters, and
  Multica's full markdown re-parse each 100 ms, both survive only because of coalescing.
- **Answer swap at settle**: Multica replaces the streamed text with the persisted answer, so the text can visibly
  change. Make the streamed text *be* the final text (opencode's `ended` carries the same value).
- **Too many caches.** opencode desktop warns in comments about invalidation keys across span stamps, turn caches,
  group hashes and estimate versions. Orca's row-height estimates mirror Tailwind classes by hand.
- **Smooth scroll while following** drops the follow (Multica #6697: an in-flight smooth scroll reads as "not at the
  bottom"). Pin instantly.
- **Inline JSX components in a virtual list's Header/Footer** remounted the whole live timeline on every event and
  froze the UI for seconds (Multica MUL-3960). Keep them module-level.
- **Unrecoverable output**: Multica's 8 KB tool-output cap at the daemon cannot be fetched later.
- **Subagent work invisible in the parent** (Paseo, Multica): only a marker. Users lose the "what is it doing"
  signal; a live status line per child (Orca roster, Zed preview) is the minimum.

### What this suggests for wisp (recommendation)

Solid's fine-grained signals give wisp the opencode-TUI shape for free: **rows hold ids; each part's text is its own
signal**, so a token repaints one markdown tail. Concretely: (1) one Rust-side projection
`items → rows` (turn, run group, answer, tail line) shared by GUI, TUI and phone, with the commentary rule and the
fold rule as pure functions with property tests; (2) wire = append deltas with offset + a full value on `ended`,
first chunk immediate then ~60–100 ms batches; (3) the UI keeps the live turn out of `VirtualList` (Paseo), uses a
pure follow machine with the input-evidence detach rule, trigger-edge hold on disclosure, and the tail line that
seals into the footer; (4) approvals, questions, todos and queue docked by the composer; (5) finished turns fold to
"Worked for Ns · Edited 2 files, ran 3 commands" + the answer, never under a reader who opened something, with the
folded body loaded on demand.

---

## Part 2. Per-app notes


---

## Orca: how the chat feed is built

Clone: /tmp/feed-research/orca (Electron + React 19.3, zustand, Tailwind). The feed is "native chat"
(`src/renderer/src/components/native-chat/`, ~215k lines with tests). It is very heavily engineered: almost
every rule is a small pure function in `src/shared/native-chat/**` or `src/shared/agent-session/**` (shared
with their mobile app), and the React layer is thin hooks over them. The comments are short "why" sentences
on almost every line. That density is a strength (each rule is testable) and a smell (see section 5).

---

### 1. Data model

**Storage: an append-only "journal" of items, revised in place by revision number.**
- `src/shared/agent-session/journal/agent-session-journal-types.ts:356` `AgentJournalRenderItem =
  { itemId, revision, body, sequence, sequenceIndex?, observedAt, turnScope?, recovered?, shortened? }`.
  The item is ordered by `(sequence, sequenceIndex)`, not by provider time ("observedAt can precede earlier
  sequences after crash recovery").
- `body` is a tagged union by `kind`: `message` (role user/assistant/tool/reasoning/system + `blocks[]`),
  `tool-call`, `diff`, `approval`, `question`, status rows, `turn` (turn lifecycle), plus many Orca-specific
  kinds (bots, automations, mail). See `kind: '...'` at lines 71, 109, 124, 228, 247, 294, 313.
- The tool-call state machine is small: `AgentJournalToolCallState = 'running' | 'completed' | 'failed'`
  (line 100), plus `endedAs: 'interrupted' | 'unverifiable'` for calls that did not end on their own (a
  session's end closes them; later proof can revise `unverifiable` to `interrupted`). There is no "pending"
  state. Reasoning messages have `state: 'running' | 'completed'`, and "absence means unknown, never live".
- Submissions (user sends) are a separate write-ahead list: `AgentJournalSubmission { clientMessageId,
  dispatchState: pending|accepted|rejected|unknown, reason, ... }` (about line 395). `unknown` is shown as
  "delivery unconfirmed", never as sent or failed. Optimistic user rows are merged in projection.

**View model: `NativeChatMessage` rows made of blocks** (`src/shared/native-chat/native-chat-types.ts`).
- `NativeChatBlock = text | tool-call | tool-result | image-ref | subagent-group | subagent |
  background-task` (line 244). A tool-result pairs with its call by `callId`, else by position.
- `NativeChatToolResultBlock.output` is only a head when `fullOutputItemId` is set: the full output is
  fetched on demand (`agentSession.item`). Edit results carry provider-resolved hunks (`editPatch`).
- `NativeChatMessage` has ~60 optional flags (queued, pendingSend, steers, awaitsRetry, mergedInto,
  journalPosition, ...). Rows carry `source: transcript|hook|scrape` with a priority used to dedupe the same
  turn seen from several sources (line 50).
- The subagent roster is a block that is revised in place (`NativeChatSubagentGroupBlock { groupId,
  agents[] }`). Each entry holds state (working/idle/completed/failed/stopped/unverifiable), tokens ("latest
  total, never a running sum"), startedAt/settledAt, the current `operation` and `lastMessage`.

**Wire and streaming:**
- The client subscribes (`agentSession.subscribe`) and receives `snapshot`/`reset`/`batch` events. A batch
  holds whole items at a new revision. The reducer is `structured-agent-session-reducer.ts:148`
  (`reduceStructuredAgentSession`, pure, `receivedAt` injected). It admits a batch only if its cursor
  follows (`admitsAgentSessionBatch`) and merges items by `itemId`, keeping the higher revision.
- **Text append on the wire** (`live-read/agent-session-text-append.ts`): with the `textAppend` capability,
  a growing reply (and, with `toolOutputAppend`, a running tool's output head) is sent as
  `textAppend: { from, text }`. The reader rebuilds the full text from the text it holds for that item. At
  most 8 to 16 "bases" are kept (only unfinished replies and running tools). So the wire carries deltas, but
  the store holds whole items. Each delta produces a new item object with the full text.
- A WeakMap `knownGrowth` (line 28) records "this new item's text extends the previous one's", so later
  checks are a reference compare, not a `startsWith` scan of the reply.
- **Client coalescer** (`live-read/structured-agent-session-coalescer.ts:8`): 48 ms. Only batches that touch
  nothing but assistant/reasoning message rows are held. Anything else applies at once: tool calls,
  removals, queue changes, requests.
  ```ts
  function bypassCoalescing(event) {
    return event.type !== 'batch' || event.queuedMessages !== undefined ||
      event.currentRequests !== undefined || event.batch.removedItemIds.length > 0 ||
      // Replies and reasoning are what stream; every other row applies at once.
      event.batch.items.some((item) => item.body.kind !== 'message' ||
        (item.body.role !== 'assistant' && item.body.role !== 'reasoning'))
  }
  ```
  Held batches are merged into Maps keyed by itemId, keeping the newer revision.
- **Incremental projection** (`view/structured-agent-session-message-stream.ts`,
  `structured-agent-session-streamed-text-rows.ts`). `onlyStreamedTextChanged(prior, next)` checks that
  only the text of reply/reasoning blocks changed. If so, only that row is re-projected (`rowAt` map from row
  id to index). Then `reuseUnits` (`conversation/projection/native-chat-message-list-reuse.ts`) re-folds
  only the changed "fold unit", and an append re-folds only from the last unit onward.
- History is windowed. The client keeps the newest `MAX_RETAINED_ITEMS` and pages older items by cursor
  (`older-page` action). It trims when the reader is back at the end (`viewport/history/
  use-native-chat-history-retention`).

### 2. Rendering

- React 19 with a **patched-option `@tanstack/react-virtual` 3.14 / virtual-core 3.20**
  (`viewport/virtualization/use-native-chat-transcript-window.ts:103`). The options in use:
  `overscan: 6` rows ("chat rows vary widely"), `anchorTo: swapping ? 'start' : 'end'`,
  `followOnAppend: false`, `scrollEndThreshold: -1` (the library's own end-pinning is turned off; Orca's
  scroll hook owns it), and a custom `rangeExtractor` that always keeps some rows mounted
  (`native-chat-pinned-rows.ts`: the last row, for aria-live and accurate streaming height; reveal targets;
  the "New" marker row). `scrollToFn` wraps `elementScroll` and records each landing offset in
  `programmaticScrollMarks`, so a later scroll event can be told apart from a reader's scroll.
- **Height estimates are arithmetic, not DOM.** `native-chat-row-height-estimate.ts` estimates each row
  from cached content metrics (text lines = chars / charsPerLine with line height 22 px and 96 chars per
  line by default, tool count, image strip 88 px, collapsed reasoning 24 px, one-line row 28 px, turn bar
  24 px, subagent row 32 px, ...). Typography is measured once per pane (`use-native-chat-row-typography`).
  "Per-measurement block scans would traverse the whole transcript."
- Measured sizes are kept per row key outside React (`use-native-chat-kept-row-sizes.ts`), so a
  swap/remount seeds known heights before first paint. A hidden pane keeps its last measurements
  (`useCachedMeasurements: !isVisible`). Mermaid diagrams get special handling because they change height
  after render.
- **Nested virtualization:** an opened tool run with many members has its own virtualizer
  (`tools/runs/use-native-chat-tool-run-window.ts`, member min-height 26 px). Clicked or focused members
  are pinned so they stay drawn (`use-native-chat-tool-run-pins.ts`).
- **Lazy detail.** The member list of a tool run mounts only while expanded ("collapsed runs avoid member
  pairing and diff work", `NativeChatToolRunMemberList.tsx:14`). Tool-line detail is a separate component,
  so collapsed rows do no diff work (`NativeChatToolLine.tsx`). `NativeChatExpandable` has `deferMount`.
- Rows: `MessageRow = memo(...)` (`messages/rows/NativeChatMessageRow.tsx:130`). Slots are rebuilt
  incrementally as described in section 1. Disclosure state (open/closed) lives in a store outside the
  windowed rows (`messages/disclosure/native-chat-disclosure-store.ts`, LRU capped at 512 keys per tab), so
  scrolling a row out and back keeps the reader's choices.
- **Markdown:** `react-markdown` + remark-gfm/math + rehype-katex/sanitize. The pipeline is shared with
  their comment renderer (`components/comment-markdown/comment-markdown-block-pipeline.tsx`).
  - While text grows it is split into top-level blocks (`splitMarkdownTopLevelBlocks`, which reuses the
    previous split and re-splits only the tail). Each block renders through `MemoizedMarkdown =
    React.memo(..., sameBlockRender)`, a shallow compare that allocates nothing.
  - The mdast of an already-parsed block is reused: a remark plugin swaps `this.parser` to return
    `structuredClone(tree)` when the source matches.
  - Only the last block is "repaired" with **`remend`** (closes unterminated `**`, links and fences while
    streaming, `linkMode: 'text-only'`).
  - "Cut into blocks from the first time it is growing, and from then on, so the stream ending does not
    redraw what is already there."
  - Mermaid is not rendered while streaming (`renderMermaid={!streaming}`). A pending visual directive
    tail is stripped.
- **Paced reveal** (`markdown/use-native-chat-paced-text.ts`): text arrives about every 60 ms, and every
  streaming reply in the window steps on one shared scheduler. The scheduler is capped at 1/4 of main-thread
  busy time and backs off when input is pending (`documentInputPending`). New words fade in over 300 ms via
  the `rehypeWordFade` plugin, but only the last 1500 characters of a step fade. Reduced motion shows each
  step plainly.
- Diffs: `@pierre/diffs` (Shiki-based), rendered in a worker pool (`tools/diffs/native-chat-diff-worker-
  pool.ts`), with no word-level marks on changed lines over 300 characters.

### 3. Scroll

- All in `viewport/scroll/`. There is no stick-to-bottom library; the logic is hand-rolled.
- `native-chat-autoscroll.ts`: `NATIVE_CHAT_BOTTOM_THRESHOLD_PX = 48` hides the jump button.
  `NATIVE_CHAT_FOLLOW_REARM_PX = 4` re-arms following. Detach rule:
  ```ts
  export function nextFollowingEnd(intent) {
    if (intent.programmatic || intent.settling) return intent.following
    if (intent.following) {
      const { previous, geometry } = intent
      // only an UPWARD scroll with UNCHANGED extent detaches (growth never detaches)
      if (previous && previous.scrollHeight === geometry.scrollHeight &&
          previous.clientHeight === geometry.clientHeight &&
          geometry.scrollTop < previous.scrollTop && !isNearBottom(geometry, 4)) return false
      return true
    }
    if (distanceFromBottom(intent.geometry) > intent.previousDistanceFromEnd) return false
    return isNearBottom(intent.geometry, 4)   // re-arm only by scrolling back to within 4px
  }
  ```
- Reader gestures are classified before any scroll event arrives (`ReaderGesture`: wheel deltaY, touch
  drag, scrollbar press, content press, keys PageUp/Home/ArrowUp versus PageDown/End/ArrowDown,
  `native-chat-reader-scroll-input.ts`). An upward wheel tick detaches at once, even if the view cannot
  move yet. A content press or text selection also leaves the end (`onReaderAct: releaseEndPin`).
- Following: a `ResizeObserver` watches the scroller, the content and the padded frame
  (`use-native-chat-transcript-resize.ts`). On any growth, if `followingRef.current`, it calls
  `scrollToEndWhenMeasurable()`. While working, item-count-driven pinning is turned off, because "Pinning
  each estimate can block on the compositor", and the ResizeObserver follows measured growth before paint
  instead (`NativeChatMessageList.tsx`, `itemCount: working && ResizeObserver ? undefined : slots.length`).
- **Jump button:** `NativeChatJumpToLatest.tsx` is a small round glass button centred at the bottom. It
  stays mounted and fades in and out. `onMouseDown` calls preventDefault, so the composer keeps focus. It
  also shows when the reader is viewing an older history window (`session.returnToLive`).
- **"New" marker** (`viewport/new-rows/native-chat-new-rows-marker.ts`). On leaving the end, Orca records
  the newest journal position and the size of the reply being written. On return, the first row that arrived
  or grew while away is marked. The marker is also announced through aria-live.
- **Anchoring:** the virtualizer uses `anchorTo: 'end'` normally and `'start'` during a slot swap. Prepends
  (older page) keep position through the virtualizer's prepend anchoring. When a row above the view inside
  an opened tool run changes height, the view is held still (`use-native-chat-tool-run-window.ts:53`).
  `use-native-chat-viewport-align` aligns a navigated-to message to the top. Opening a run from the header
  calls `readerLeavesEnd()` first, so expanding content does not yank the view (`NativeChatToolRun.tsx`).
- Scrolling up during streaming detaches as above. The live tail keeps growing below, the jump button
  appears, and following re-arms only when the reader is within 4 px of the end again.
- Extras: an outline rail of the user's prompts (`viewport/rail/NativeChatMessageRail`), find-in-chat with
  folded content unfolded for matches, and older history auto-loaded by a sentinel near the top.

### 4. Behaviour rules

**Slots.** `conversation/slots/native-chat-transcript-slots.ts` turns messages into
`NativeChatMessageSlot`s. Each slot holds the message plus `turnKey`, `folded`, `drawsMessage`, `workRun?`,
`status` (turn timing bar), `receipt` (a resolved approval/question standing in for the message it
answered), `turnDiff`, `estimatedHeight`, and spacing flags (`continuesTurn`, `followsActivity`,
`barJoinsBelow`).

**Grouping consecutive work into "work runs"** (`src/shared/native-chat/transcript/folding/native-chat-
work-run.ts`):
- A member is `lead`, `tool` or `thought`. Only assistant rows with tool calls (and no subagent groups,
  background tasks, ask-calls or provider frames) qualify. A reasoning row joins as `thought` once ended;
  **live thinking stays separate**.
- `lead` = an assistant row with prose and tools: it may head a run but never join one. A run needs at
  least 2 members and at least 1 call, and never crosses a scope (turn or subagent section).
  ```ts
  for (const [index, row] of rows.entries()) {
    if (open.length > 0 && row.scope !== scope) close()
    if (!row.draws) continue                         // invisible rows neither join nor break
    if (row.member === null || row.member === 'lead') close()
    if (row.member === null) continue
    if (open.length === 0) scope = row.scope
    open.push(index); hasCall ||= row.member !== 'thought'
  }   // close(): keep if open.length > 1 && hasCall
  ```
- Inside a run, the thoughts are drawn just before the tool block that followed them (`thoughtsBefore`
  map), "so thinking before each call must not double the visible rows".

**Run header** (`tools/runs/NativeChatToolRun.tsx`, `shared/native-chat/tools/native-chat-tool-run-
header.ts`, `native-chat-tool-run-sentence.ts`):
- One clickable header line holds a category sentence in **first-use order**, not ranked by count:
  "Read 3 files, searched 2 times and ran a command". Categories: read, search, listFiles, command,
  fileChange, webSearch, browser, MCP integration, agents, plan, other. Only the first clause is
  capitalised. A single command shows its own label rather than the category.
- Live: the sentence has a slight `animate-pulse` and uses "live" verbs. `latestCallLabel` names the newest
  call next to it ("Keep the latest call named between calls, even if it finished within one frame"). The
  whole trailing run of a working turn stays live between calls, so it does not flicker to done.
- Settled: faint text that brightens on hover, a check mark only on stated success, and red counts for
  failed and interrupted calls (`NativeChatToolRunCallCounts`).
- **Collapsed by default.** The header toggles a disclosure. Exceptions that show without opening: an image
  the agent viewed (a Read of an image) and MCP app frames. Subagent rosters and background tasks render as
  their own rows above the header ("carry durable state beyond the turn").
- Expanded: one `NativeChatToolLine` per call (icon, label, file target). Each line has **its own**
  remembered disclosure for its detail: the command (syntax highlighted, `max-h-64` scroll), an inline diff
  for edit calls, search results, and output. Output is capped to 4000 characters
  (`MAX_TOOL_DETAIL_LENGTH`) with "Show full output", which fetches the full item from the host. Edit calls
  in the member list render `NativeChatDiffCard` per file.

**Turn fold**, the key rule (`shared/native-chat/transcript/folding/native-chat-turn-fold.ts:294`):
- "Fold settled, unexpanded turns when they gain a duration/status row. Running turns stay open; newly
  settled turns start collapsed."
- The answer of a settled turn is the last assistant prose or system failure. Prose right before a steer, a
  Stop-hook send-back, a question or another reply also counts. Everything else in the turn (work runs,
  thoughts, earlier prose, recovered errors) folds behind the **"Worked for Xs" bar** (`TURN_BAR_PX` 24,
  `conversation/turns/NativeChatWorkingStatus.tsx`: "Run the clock beneath the prompt; after settlement its
  duration toggles turn details").
- These never fold: user rows, rows that outlive the turn (task lists, subagent rosters), rows that explain
  the turn (failed hooks after the last work, stop notes). A failed turn ends visibly on its error.
- A turn with no prose folds wholly behind the bar.
- Turn diff rollup: after the turn, a "changed files" card lists 5 files, then "Show N more". Each file
  opens to its per-edit diff cards (`tools/diffs/NativeChatTurnDiffRollup.tsx`). This is a setting
  (`nativeChatShowsTurnDiffSummary`). Opened PRs are drawn after the turn.

**Running turn:**
- A live tail line, `NativeChatTurnActivityLine`, sits after the items. Its label comes from
  `describeNativeChatActiveTurnLabel` (`shared/.../turns/native-chat-turn-status.ts:98`), in priority
  order: stopping, then retry ("Rate limited · retrying in 12s (2/5)" with a countdown), then compacting,
  then the host activity text, then "Thinking", then waiting for another agent, then "Working".
- Live reasoning is owned by that live line (expandable, `max-h-80` scroll). Once it ends, it becomes a
  collapsed one-line reasoning row (24 px), which joins work runs as a thought.
- An elapsed clock shows under the prompt. Subagent rows use a shared 1 s clock, isolated in a leaf
  component "so the shared 1s clock re-renders only the digits, never the roster".

**Errors and retries:** every retry stays in the journal. Root retries already shown on the live line are
hidden from the transcript, and the rest are collapsed per agent run
(`transcript/notices/native-chat-provider-retry-runs.ts`). Usage-limit rows have a Continue action.
Rejected sends show the typed rejection reason.

**Approvals and questions** are **not in the feed while open.** They render in a slot above the composer
(`prompts/NativeChatStructuredPromptCard.tsx`: "The chat's own open prompt in the slot above the message
box"). Once resolved, a **receipt** replaces the row it answered in the transcript. An ask-tool call inside
a run renders as an "awaiting input" row, and the tail shows `NativeChatAwaitingInputRow` while waiting.

**Subagents:**
- A spawn group is one summary row; opened, it shows one row per child (status icon, label, current
  operation or final result, tokens, duration). A lone subagent is its own row.
- Clicking a child opens **its own transcript in a sheet** (`subagents/NativeChatSubagentSheet`), with a
  subagent view bar. Nested work is not inlined in the parent feed. A worker dock/pill floats over the
  bottom of the transcript.

**Todos/plan:** the latest TodoWrite/update_plan is **docked** under the transcript
(`tools/tasks/NativeChatDockedTaskList`, portaled into the composer tray). Inside runs, a task list shows a
diff against the previous todo (`previousTodoWrite`, `use-native-chat-task-list-predecessors`).

**Queued messages:** these stay **outside** the transcript, as cards in the composer tray strip
(`queue/NativeChatQueuedMessageList`, from `NativeChatStructuredComposerTabStrips.tsx:41`). Cards support
reorder, edit, Send now (steer) and Send all. Rows that are waiting behind the live turn are split off and
drawn after the live line (`splitNativeChatSlotsWaitingBehindLiveTurn`, `NativeChatWaitingTranscriptItems`).

**User messages:** a message over 600 characters or 8 lines folds to `max-h-44` (176 px) with "Show full
message". The decision is made from the text alone, "so the row's first layout is already its folded
one" (`transcript/folding/native-chat-user-message-fold.ts`).

### 5. Clever bits and pitfalls

**Clever / fast:**
- Pure rule functions live in `src/shared` (also used by mobile). Each has a test, and many have
  `*.performance.test.ts` (for example, the message stream and restart display). There is even a renderer
  "quadratic scan" benchmark script (`bench:renderer-quadratic-scans`).
- Wire deltas (`textAppend`), plus a 48 ms coalescer only for streaming text, plus a re-projection of only
  the changed row, plus a block-split markdown re-parse of only the tail. The per-token cost is bounded at
  every layer.
- WeakMap memo caches keyed by immutable row objects (`memberFacts`, `knownGrowth`, `textOnlyBases`)
  replace re-scans.
- One shared reveal scheduler for all streaming replies, with a main-thread budget (1/4 busy share) and a
  yield to pending input. Word fade is capped to the newest 1500 characters.
- Row heights are estimated from metrics with no DOM reads; measured heights are kept per key across
  remounts; the last row is pinned mounted; a hidden pane keeps its measurements.
- The detach rule "only an upward scroll with unchanged scrollHeight detaches" means content growth or a
  collapse can never be mistaken for the reader scrolling. Programmatic scroll landings are marked.
- The turn-fold rule is simple and good: a running turn stays open, and when it settles, everything except
  the answer folds behind "Worked for N s". The reader's expand choice is remembered per turn key.
- Category sentences in first-use order ("Read 3 files, searched twice") read like a narrative of the work.

**Pitfalls / complexity smells:**
- Enormous surface: about 215k lines in `native-chat/` (much of it tests and fixtures) and about 60
  optional flags on `NativeChatMessage`. Many rules are special cases for their bots, automations, Slack
  mirror, mail and goal checks, all mixed into the core projection. The fold, work-run and slot code must
  thread all of them.
- The virtualizer depends on options outside the stock tanstack API (`anchorTo`, `followOnAppend`,
  `scrollEndThreshold`), on top of a custom range extractor, kept-sizes, retired measurements, fallback
  anchor, scroll margin and programmatic marks. The scroll code is many interacting hooks
  (`useNativeChatTranscriptScroll` takes about 15 callbacks). It is hard to reason about and full of
  "settling" or "pending align" states.
- There are three sources (transcript, hook, scrape) with priority-based dedupe, plus legacy or peer paths
  everywhere (`callId?` absent means positional pairing, "older hosts omit it").
- A row-height estimate has to mirror the Tailwind classes by hand (for example "`gap-0.5` + `mt-0.5` (4px)
  above `h-6`"). It is fragile when styles change.

---

## opencode: how the chat feed is built

Clone: `/tmp/feed-research/opencode` @ `a402cfc1` (2026-12-18). All paths are relative to the clone root.

**Layout check (differs from the brief's guess).** This snapshot has **no `packages/opencode` and no `packages/app`**.
- (A) The **terminal TUI** is `packages/tui`: SolidJS on `@opentui/solid` 0.9.18 (root `package.json:54`).
- (B) The **desktop/web app is no longer SolidJS.** `packages/desktop` is a **Rust app ("OpenCode Rune")** on anomalyco's own GPU UI framework `rune` (git dep, `packages/desktop/Cargo.toml:128`). The same crate is compiled to wasm32/WebGPU for the browser (`packages/desktop/apps/web/Cargo.toml`: "OpenCode (Rune) in a browser: thin wasm32/WebGPU entry over opencode-desktop").
  - The feed is `packages/desktop/crates/session-view` (82k lines of Rust).
  - Its doc comments keep citing the old Solid desktop (`session-ui/src/timeline-next/*.ts`, `app/src/session/timeline/virtualizer.tsx`, `machine.ts`). It is a line-by-line port of that app, and those TS files are not in this clone.
  - `packages/ui` is now only a generic Solid kit (scroll-view, collapsible, …) with no session/turn components.
- Shared: the schema is `packages/schema/src/session-{message,event}.ts`, the server reducer is `packages/core/src/session/message-updater.ts`, and the Solid client store is `packages/client/src/solid/data.ts` (the TUI uses it through `packages/tui/src/context/data.tsx:1`). Desktop has its own Rust store: `packages/desktop/crates/opencode-kit/src/model/transcript*.rs`.

---

### 0. Shared data model and delta application

### Message and part schema (v2: "content", not the old v1 "parts" table)
`packages/schema/src/session-message.ts`
- `Session.Message.Info` is a union of `user | synthetic | system | skill | shell | assistant | compaction | idle | agent-selected | model-selected | location-switched` (l.318).
  - Notices (agent/model switch, move, instructions loaded) are **messages of their own**, not parts.
  - `idle{outcome: succeeded|failed|interrupted, error?}` is an explicit **turn boundary marker**: "every step since the previous marker belongs to one turn, including prompts steered in while it was busy" (l.305-316).
- `Assistant` = one **step** (one model call), not one turn (l.226):
  - fields: `content: AssistantContent[]`, `finish`, `error`, `retry{attempt, at, error}`, `tokens`, `cost`, `snapshot{start, end, files}`
  - `time{created, firstToken, streamed, completed}`.
  - A turn = all steps between a user prompt / `idle` markers.
- `AssistantContent` = `text{text, native?}` | `reasoning{text, time{created, completed?}}` | `tool{id, name, state, executed?, time{created, ran?, completed?}}` (l.175-211).
  - There are **no step-start / step-finish / patch parts**. Step boundaries are separate assistant messages. File changes live in `snapshot.files` plus tool `metadata.files`.
- `ToolState` is a tagged union on `status` (l.138-172):
  - `streaming{input: string}`: raw partial JSON of the arguments
  - → `running{input: object, metadata, data?}`
  - → `completed{input, content: NonEmpty<Content>, metadata?}` | `error{input, error, content?, metadata?}`.
  - Desktop's Rust mirror collapses this to `ToolStatus::{Pending, Running, Completed, Error}` (`packages/desktop/crates/opencode-kit/src/model/mod.rs:240`).
- `compaction` is its own message with `status: running|completed|failed`, and it streams its summary (`session.compaction.delta`).

### Events (`packages/schema/src/session-event.ts`)
- **Durable** (replayable, projected into stored messages):
  - `session.step.{started, first-token, streamed, ended, failed}`
  - `text.{started, ended}`, `reasoning.{started, ended}`
  - `tool.input.{started, ended}`, `tool.{called, durable, success, failed}`
  - `retry.scheduled`, `compaction.*`, `inbox.*` (queue), `execution.{started, succeeded, failed, interrupted}`.
- **Ephemeral** (live only): `session.text.delta`, `session.reasoning.delta`, `session.tool.input.delta`, `session.tool.progress`, `session.usage.updated`.
  - Comment at l.419: "Stream fragments are live-only; Text.Ended is the replayable full-value boundary." Every `*.ended` carries the **full final text**, so a client that missed deltas self-heals on end.
- Parts are addressed by `assistantMessageID` plus **`ordinal`** (nth text / nth reasoning in that message), or by the tool call `id`. There are no part IDs for text.
- The server persists only durable events (`message-updater.ts` handles only `DurableEvent`, using immer `produce`).
  - Mid-stream text is overlaid on reads from an in-memory map (`packages/core/src/session/runner/live-text.ts`: "keeps clients that load a session mid-stream from seeing an empty part").

### Server-side delta batching
`packages/core/src/session/runner/publish-stream-event.ts:112`, `deltaBatchInterval = 100` ms.
- The first chunk publishes immediately ("Publish the leading chunk now, then batch the chunks that follow", l.213). After that, pending text flushes every 100 ms.
- Block starts are never batched. Held deltas flush before a new block starts (l.306) so ordering stays correct.

### Client store (Solid, used by the TUI)
`packages/client/src/solid/data.ts`
- One `createStore`. Messages are kept as `store.session.message[sessionID]: Info[]` (a plain array) plus a side `messageIndex: Map<sessionID, Map<msgID, idx>>` for O(1) lookup (l.403-429).
- **Event coalescing in transport:** `connection.ts:66-75` pushes events into `pending` and flushes all of them in one Solid `batch()` after **10 ms** (`flushInterval`).
- **Delta reducer**: `produce` on the message, then `findLast` on the part of that kind, then `+=` (l.1234-1340):
  ```ts
  case "session.text.delta":
    message.editText(sid, mid, (text) => {
      if (!streaming.has(streamKey("text", event.data)) && text.text === "") return
      text.text += event.data.delta
    })
  case "session.text.ended":   // replace with authoritative full text
    streaming.delete(streamKey("text", event.data)); message.editText(..., t => { t.text = event.data.text })
  ```
- **Mid-stream join guard** (l.616-618): a `streaming` Set of `msgID:kind:ordinal` records parts whose `started` this client saw.
  - A part loaded empty from a page read (it missed its prefix) ignores deltas and waits for `ended`, so it never shows a garbled suffix-only text.
  - A part that arrived with text already has its prefix, so deltas extend it.
- Tool transitions (l.1252-1313):
  - `tool.input.started` pushes `{status: "streaming", input: ""}`; `tool.input.delta` appends to the string.
  - `tool.called` sets `running`, with parsed input and `time.ran`; `tool.progress` replaces `metadata` while running.
  - `success` / `failed` set the terminal state.
  - Guards: `success` applies only if `running`, and `failed` only from `streaming|running`, so the state machine is monotonic.
- Events for unloaded or evicted messages are **dropped** (`editAssistant` checks `messageIndex` first, l.644-646).

### Desktop's Rust store (`packages/desktop/crates/opencode-kit/src/model/`)
- `Transcript { messages: Vec<Message>, cold: Packing, append_proofs, structural_rev, index }` (`transcript.rs:38-52`).
  - Older off-screen messages get **packed into cold chunks**.
  - Settled prose ≥512 B is **zstd-compressed** with precomputed flags and hash (`prose.rs:1-10`).
  - Each `Parts` slot carries a **generation number** bumped on every mutation (`parts.rs`), which feeds the row memo keys.
- SSE coalescing at the hub (`client/hub/coalesce.rs`): consecutive `text.delta` / `reasoning.delta` for the same `(session, message, ordinal, part)` are concatenated in the queue. The scan is limited to the newest 64 entries, and any non-delta event is a **barrier**.
- `apply_delta_direct` (`transcript/delta_events.rs:15`) is the "zero-DOM fast path". It unpacks a cold chunk if needed, then appends. `TextAppendProof` tracks verified append-only lineage so the renderer knows it may treat new bytes as a suffix (used by drip and the prefix memo).
- Stream-gap barrier: after an SSE drop, messages that were not seen are put in `gapped` and their deltas are ignored until a page read lands (`UNSEEN`, `apply_caught_delta_direct`).

---

### PART A: terminal TUI (`packages/tui`, Solid + opentui)

### A1. Data model → rows
- The feed is **not** a list of messages. It is a derived list of **rows** in a second store: `createSessionRows` in `packages/tui/src/routes/session/rows.ts`.
- `SessionRow` (`grouping/session.ts:14-34`) is one of:
  - `{message}`, `{part: {messageID, partID}}`, `{assistant-footer}`, `{turn-usage}`, `{compaction-queued}`
  - or `group{kind: activity|reasoning|exploration|instructions, children (tree), size, completed, pending[]}`.
- `partID` is the tool id, or `text:N` / `reasoning:N` (ordinal); resolved by `resolvePart` (`rows.ts:494-501`).
- **Rows hold refs, never content.** Each row component reads the live part from the data store through `props.message(id)`. A token delta re-renders only the one `<markdown>` whose `content` changed. The row list is untouched.
- Rows change in two ways:
  - **Full rebuild** (`reduce()` then `reconcile(..., {key: "key"})`), on session open, page load, revert boundary, queue changes, user/compaction message lists, or a verbosity change (rows.ts:120-200).
    - Rows get a synthetic `key` because "matching by position… would move every row into another store object whenever older history is prepended, remounting the whole transcript".
  - **Incremental append** from event subscriptions (`rows.ts:283-330`):
    - `text.delta` with non-whitespace and `reasoning.delta` call `appendPart`. A text row only appears once it has visible chars, so there are no empty rows.
    - `tool.input.started` calls `appendPart`.
    - `step.ended` with a finish other than `tool-calls` calls `appendFooter`. `step.started` removes the footer, so footers only sit under the **last** step.
- Pending/queued user prompts are kept **below** a `queuedStart` index. New parts are spliced in above queued prompts (`rows.ts:255-262`).

### A2. Rendering
- opentui `<scrollbox>` with `contentOptions={{layoutMode: "list"}}`. The comment says: "Rows never grow or shrink, so a change to one row lays out only that row" (`index.tsx:1885`).
- **No real virtualization. It uses a mount budget instead** (`mount-budget.ts`, `index.tsx:169-172, 490-506`):
  - Only the tail mounts: `TRANSCRIPT_TAIL_ROWS = 40` weighted rows.
  - Older rows mount in `TRANSCRIPT_BACKFILL_CHUNK = 60` chunks when the reader scrolls near the top (`revealOlderRows`), or `revealNewerRows` going down after a jump.
  - Weight = rendered entries. A collapsed group costs 1, an expanded one costs 1 + children (`rowWeight`).
  - While at the bottom, the hidden prefix follows appends. Once you leave the bottom it is pinned.
  - History paging prepends and pins the first visible node with `scroll.anchor(node)` (`pinAbove`, l.483-488).
- **Markdown**: the native opentui `<markdown streaming={message.time.completed === undefined} content=… conceal>` renderable (`message-parts.tsx:228-242`), tree-sitter based in opentui core.
  - Incremental parsing lives inside opentui (node_modules are not present, so not verified). The TUI passes the whole string each time.
  - Raw "source" mode uses `<code filetype="markdown" streaming>`.
- Tool renderers are a big `Switch` in `ToolPart` (`index.tsx:3012-3092`) with two primitives:
  - `InlineTool`: one line, icon + verb + target, spinner while running, red when failed, click to expand the error.
  - `BlockTool`: bordered panel with header/path, body, and error line (`index.tsx:3253, 3347`).

### A3. Scroll
- opentui native `stickyScroll` + `stickyStart="bottom"` (`index.tsx:1883`). Following is disabled while message navigation or "navigation slack" (temporary bottom padding so a jumped-to message can sit at the top) is active.
- `isAwayFromBottom()` (`index.tsx:614-626`) is exact: `scrollTop < scrollHeight - viewport.height` (no threshold), or not all rows mounted, or a reveal/jump is in progress.
  - It is evaluated in a `setTimeout` debounce. Returning to the bottom unpins the hidden rows and sets `stickyScroll = true`.
- A **"Jump to latest ↓"** text button sits in a 1-line bar under the scrollbox (`index.tsx:1921-1934`).
- `contentResized` re-checks away-ness, because a group collapsing under a reader at the top scrolls nothing and emits no event (l.627-631).
- Expanding a group keeps the pressed header anchored (`scroll.anchor`). If the group is the last row and you are following, it does not anchor, so the opened content grows upward (l.1121-1127).
- Saved scroll anchor per session tab, restored on re-open.

### A4. Behaviour rules
- **Grouping rule** (`grouping/session.ts:77-98`): each part gets a *path* of group kinds, and adjacent entries with the same path prefix merge (a tree; `grouping/tree.ts` `appendEntry`, `mergeGroups`, `splitGroups`).
  ```ts
  const explorationTools = new Set(["read", "glob", "grep", "webfetch", "websearch"])
  export function partPath(part, verbosity) {
    if (part.type === "tool" && part.name.toLowerCase() === "question") return []   // always alone
    const activity = verbosity === "low" && part.type !== "text" ? ["activity"] : []
    if (part.type === "reasoning") return [...activity, "reasoning"]
    if (part.type === "tool" && explorationTools.has(part.name.toLowerCase())) return [...activity, "exploration"]
    return activity
  }
  ```
  - With the **default verbosity "low"**, every run of non-text parts (tools + thoughts + instruction loads) folds into **one "activity" summary row**. Text breaks the run.
  - Inside it there are nested `exploration` and `reasoning` subgroups. "medium" / "high" drop the outer activity layer. "high" defaults exploration/instructions to expanded (`index.tsx:304-307`).
- **Activity label** (`activity-summary.ts`) counts only finished work: "3 commands, 1 edit, 2 thoughts, 4 reads".
  - While nothing has finished, the label is the first running item's `busyLabel`: "Thinking…", "Preparing edit…" (tool input streaming), "Running command…".
  - The label is chosen "independent of its details, so it doesn't flicker as they arrive". Code-mode `execute` counts its nested calls.
- **Exploration** label: "Exploring: 2 reads, 1 search" becomes "Explored: …" once every tool has completed or the group is closed by a later row (`group-view.tsx:105-121`).
- **Reasoning**: `thinkingMode` is `show | hide`, toggled by a slash command.
  - In hide mode thoughts group into one line: "Thinking: <latest summary title>" with a spinner, then "Thought: <title> · N steps · 12s". Click to expand (`group-view.tsx:165-185`).
  - OpenAI's `**Bold title**\n\n` reasoning summaries are parsed out as the header (`context/thinking.ts:9-14`).
  - Show mode renders the muted markdown body inline.
- **Group "completed"** = followed by any other row (`completePrevious`), or for reasoning, every thought has `time.completed`.
- **Permission-blocked tools** stay visible **below** a collapsed group: the group's `pending[]` is partitioned out (`partitionPending`; `PendingEntries` in `group-view.tsx:306`). The tool row turns warning-coloured (`useToolPermission`).
- The **permission prompt itself replaces the composer** at the bottom, keyed by request (`index.tsx:1958-1966`). Forms/questions do the same (`FormPrompt`).
- **Results**:
  - Read is one line ("→ Read path:10-50", plus "↳ Loaded X" for extra instruction files it pulled in).
  - Edit / Write / ApplyPatch are a `BlockTool` with a **full inline diff** (opentui `PatchDiff`, split when width > 120 cols, else unified) and LSP diagnostics underneath (`index.tsx:3946-4008`).
  - Shell shows the command + output **clipped to 10 lines / 10×width chars**, and the block is click-to-expand (`index.tsx:3556-3563`). Background shells stream their output by cursor and keep only the last 1 MB tail (`SHELL_DISPLAY_LIMIT`).
- **Subagent**: one inline line "General Subagent — desc · model · $cost", with a spinner while the child session runs. Click to **navigate into the child session** (`index.tsx:3758-3799`). There is no nesting.
- **TodoWrite**: `BlockTool "# Todos"` with a checklist when completed. Otherwise "Updating todos…" / "Cleared todos".
- **Footer under the last step of a turn** (`AssistantFooter`, `index.tsx:2397-2456`):
  - "Agent · model · 12s · 45 tok/s · interrupted".
  - The error line appears above it, but not for user interrupts or while a retry is pending.
  - `AssistantRetry` shows the retry countdown.
- **Queued prompts**: user messages with `delivery === "queue"` are hidden from the transcript and shown in a `QueuedPromptDock` strip above the composer (`index.tsx:1939, 2936`).
  - Steered prompts and compactions land below a `queuedStart` index. A compaction gets a `compaction-queued` placeholder row.
- A finished turn does **not** fold away. Only groups collapse. The text answer always stays visible because text breaks activity runs.
- `BackgroundToolHint` appears after 3 s if a tool is still running (`BACKGROUND_TOOL_HINT_DELAY`), suggesting moving it to the background.

### A5. Clever / smells
- Clever:
  - Refs-only rows plus per-part reactive reads keep each token's cost to one renderable.
  - Rows appear only once there is non-whitespace text.
  - The mount budget is weighted by what is actually rendered.
  - `completeGroupBoundary` keeps paging older history while the oldest row is a group, so a page cut never shows a half-summary or an unstable group ID (`rows.ts:31-45`).
  - Group IDs persist expansion per session tab.
- Smells:
  - `routes/session/index.tsx` is **4.4k lines**.
  - Two parallel row-update paths (full reduce vs incremental append) must agree.
  - The `denied` check string-matches error text (`"rejected permission"`, `"user dismissed"`; `index.tsx:3279-3285`).

---

### PART B: desktop and web app (`packages/desktop`, Rust + Rune, also wasm/WebGPU)

### B1. Data model → projection
- Model: `opencode_kit::model::Transcript` (section 0).
  - `Message::{User, Assistant(step), Note (composer "!" shell), Compaction, Notice}`.
  - `Part::{Text{ProseText}, Reasoning, Tool(Box<ToolPart>)}`, with size asserts (`Part ≤ 40 B`, `ToolPart == 56 B`).
  - `TextPhase::{Commentary, FinalAnswer}` comes from the provider's `native.phase` (`model/mod.rs:449-455`).
- The timeline is a **projection** of the transcript into `RowSpec`s (`crates/session-view/src/timeline/projection.rs`, `span.rs`, `turns/mod.rs`). It is made incremental:
  - The transcript splits into **spans** at prompts a turn can't run past. Only spans whose messages changed (stamps) are re-projected; older spans project once.
  - Inside a long turn, **frozen 64-step prefix chunks** are shared as `Rc<[RowSpec]>` (`turn_cache`).
  - Per-message memo hashes keyed on transcript version (`group_hash.rs`) keep unchanged rows O(1) even with hundreds of `execute` calls.
  - Tools re-render via `rune::memo` "only when the call, its open parts or its appearance changes" (`tools/mod.rs:6`).

### B2. Rendering
- Rune's virtual list: `.virtualize(80.0)`, `.whole_rows()` (rows snap to whole points), `virtual_row_estimates(...)` plus `virtual_row_estimates_version` (`timeline/mod.rs:409-424, 559-580`).
  - `BOTTOM_OVERSCAN = 0.75` viewport each side, with a 0.25 viewport refill edge (`timeline/mod.rs:249-252`).
  - `TAIL = 92pt` bottom padding reserves the Working lane + pills + composer gap, so the live status never pushes rows (l.245-248).
  - With assistive tech on, up to 200 rows stay mounted.
- **Row heights** (`timeline/row_height.rs`): resting-height *seeds* only for prose and settled user prompts, which "dominate remount cost". Tool, footer and Working rows use Rune's estimate until laid out.
  - Estimates are bucketed by column width (`timeline-estimate-width`), with a conservative upper bucket edge. Warning in the code: never key a historical row on the transcript revision.
- **Incremental markdown** (`timeline/stream_prefix.rs`):
  - While streaming, the source is split at the **last safe top-level CommonMark blank-line boundary**. The settled prefix sits in one `rune::memo("{row_key}-md-prefix")`, and only the trailing block re-parses per delta.
  - It falls back to a full parse for constructs that cross blank lines: indented code, link reference definitions, display math, HTML blocks, active Find hits, multi-block images, RTL mixed with fences.
  - The markdown lib is anomalyco's `rune-markdown` (external git dep).
- **Streaming smoothing, "Causal Adaptive Drip"** (`line_reveal.rs`, `line_reveal/drip.rs`): turns the 32/100 ms server batches into a steady per-frame byte flow at 120 Hz on ProMotion, 60 otherwise. A leaky bucket keeps it:
  - strictly causal (`cursor ≤ arrived`) and monotonic;
  - **Markdown-safe**: it never reveals an unclosed `*`, `` ` ``, `[label](url`, or a dangling block marker, and it holds a partial table row up to 180 ms;
  - drained over 90 ms when the turn ends, and snapped if the main thread stalls for more than 250 ms.
  - Only a verified append chain (`TextAppendProof`) gets drip; a replacement shows at once.
- **Vertical rhythm by who did what** (`timeline/rhythm.rs`):
  - L = 32pt between different blocks or user rows.
  - M = 20pt between the agent's words and its activity.
  - S = 16pt between two items of the same kind.
  - "A row holds the room over what it shows, so a row that arrives brings its own room and the settled row above it never grows after the fact."
- Disclosures animate height on a 0.20 s spring and clip their body. The body stays mounted while shutting (`disclosure.rs`).
- Activity labels animate like an **odometer** (`turns/labels.rs`): rolling digits, plural suffix dissolves ("file → files"), new "train cars" ("Edited … · Ran … · Read …") slide in at the front without re-laying out the others.

### B3. Scroll
- `follow.rs` is a 3-state machine: `Following | Detached{far} | Anchored{key, far}`.
  - Rune's `stick_bottom` holds the end while Following.
  - Viewport events are `AtEnd(bool)` and `Far(bool)`. "Far" means more than one viewport up, and that is when **Jump to latest** shows (`jump.rs`). Pressing it glides to the end, then follows again.
  ```rust
  (_, Event::AtEnd(true)) => (Follow::Following, None),
  (Follow::Following, Event::AtEnd(false)) => (Follow::Detached { far: false }, None),
  (Follow::Following, Event::Disclosure { .. }) => (Follow::Following, None),   // end holds; opened content grows upward
  (state, Event::Disclosure { opening, row, header }) => { let key = if opening { row } else { header }.to_owned();
      (Follow::Anchored { key: key.clone(), far: state.far() }, Some(Effect::Keep(key))) }
  ```
  - Detached: opening keeps the opened row's top fixed, and closing keeps the pressed header fixed (`Tx::keep_on_screen`).
- **Selecting text stops following** (`release_stick_bottom`) so new rows don't scroll your selection or the quote toolbar away (`timeline/mod.rs:628-641`).
- Arrivals (`arrivals.rs`): rows already present at open, and history loaded above, appear in place. A prompt landing below what was seen gets a glow-in.
- Long user prompts fold after 12 lines (show 8 + fade + "Read more"). Opening grows downward with the top held (`fold.rs`).

### B4. Behaviour rules
- **Timeline detail settings** (`crates/opencode-runtime/src/detail.rs`). There are 7 categories: Shell, Edit, Thinking, Subagents, Notices, Tools, Commentary.
  - Each category has a placement `Separate | Grouped | Hidden`, plus `expanded` for Shell/Edit/Thinking.
  - Five presets; the **default is Compact**:
    - shell: grouped
    - edit: grouped
    - thinking: grouped
    - subagents: separate
    - notices: grouped
    - tools: grouped
    - commentary: separate
    - nothing expanded.
  - Other presets: Everything, Detailed, Quiet, Messages-only.
- **Tool rules** (`activity/rules.rs:47-86`): each tool has a category, a mode, and a layout.
  - Modes: Explore = read/list/glob/grep/webfetch/websearch/skill. Edit = edit/write/patch with File layout. Run = shell/execute. Tool = the rest.
  - Background shell and subagent use the **Event** layout.
  - `question` and `request_secret` are `alone` (shown only once settled, never grouped; while unanswered "the dock is the question").
  - **`todowrite` is hidden** from the timeline. Todos live in a pill/list in `features/timeline-extras`.
- **Turn projection** (`turns/mod.rs` docs l.1-16):
  - Grouped activity gathers across a turn's steps until the next standalone row.
  - Each subagent launch, follow-up, or report is its own **event row**, never counted in a group.
  - Background shells collapse to "Started 2 shells".
  - Consecutive thoughts merge into one. While running, the trailing thought reads "Thinking" at the turn's end.
- **The work folds and leaves the answer**: the commentary rule (`turns/mod.rs:686-708`).
  - Per run (prompt- or idle-bounded), text **before the run's last tool call is commentary** and folds into the activity group.
  - Provider `native.phase` overrides this: `commentary` always groups, `final_answer` never does.
  - If a settled run would be all commentary, its last text is kept as the answer.
  - So a finished turn reads: [activity group "Edited 2 files · Ran 3 commands · Read 4 files"] + final answer + footer.
- **Group label** (`activity/label.rs`): the main mode's verb first, then the other counts. Examples: "Edited 2 files · 3 reads, 1 command", "Explored 4 files, 2 searches". Counts come from parts, never from drawn rows.
- **Tool display** (`tools/mod.rs:203-237`): 5 phases. Only shell and execute can open while running.
  - Default-open: a shell if detail says expanded, a failed script, or a failure whose category is hidden (failures are forced visible).
  - Expansion is keyed `tool:{id}` or `tool:{id}/{sub}`. Busy titles **shimmer**.
- **Output**:
  - Shell is a console card with output virtualized in 120-line windows (`tools/console.rs:280`).
  - Diffs are one column, Pierre-style: a 2pt colored bar, word-level tint, no +/- column, a quiet separator between hunks (`tools/diff.rs`).
  - Consecutive edit/write/patch calls merge into one **file accordion card**, one row per path ("+N -M", "Created", "Deleted"). Rows start shut, and consecutive changes to one path become one net diff (`tools/files.rs`).
- **Running turn**:
  - A per-turn **tail row** (`timeline/tail.rs`) is the status line while running: "Working" with a light sweep, "Thinking", "Waiting for shell" + "Move to background", or a retry countdown.
  - When the turn finishes, the tail **seals in place at the same height** into the footer (Copy + meta, or "Interrupted"). Nothing jumps.
  - Words morph in one slot once steady, so back-to-back calls don't flap (`working.rs`).
  - One `SessionRunState` feeds all of these so they can't disagree (`run_state.rs`).
- **Errors** (`turn_errors.rs`): a warning mark + message.
  - A spent quota or budget is one muted line saying when it comes back, plus "Switch model".
  - Retries count down in the tail.
- **Permissions** (`dock/permission.rs`): the dock **replaces the composer**. Requests are FIFO, with a queue counter and an origin label when a subagent asks. Auto-accept shows only `required` requests.
- **Queued prompts**: `features/inbox`, a prompt-queue strip with drag/edit/rewrite and a durable outbox.
- **Subagents**: event rows in the timeline, plus a running-work "activity capsule" and background panel above the composer (`features/subagents`, `subagent_card.rs`).

### B5. Clever / smells
- Clever:
  - Every piece of the "nothing jumps" design: drip with markdown-safe cursors, prefix-memo markdown, the tail that seals into the footer at the same height, rows that carry their own top spacing, and follow/anchor on disclosure.
  - The commentary/answer split is a simple, explainable rule for folding finished work.
  - Cold-chunk zstd packing and per-part generations make 10k-message transcripts cheap.
- Smells:
  - Enormous surface (82k lines for the timeline crate alone, plus many `features/*`) and heavy use of doc comments citing a TS app that no longer exists.
  - Many interacting caches (span stamps, turn_cache, group_hash, estimates_version, stamp_cache, lru), with comments warning about invalidation keys. Correctness depends on all of them agreeing.

---

### Takeaways for wisp
1. **Ephemeral deltas + durable `*.ended` with the full value.** Clients join mid-stream safely: a part not seen starting ignores deltas until `ended`.
2. **Batch on every hop**:
   - server: first chunk immediately, then every 100 ms
   - SSE hub: merge same-part deltas, with non-delta events as barriers
   - client: 10 ms `batch()`
   - render: drip per frame.
3. **Rows reference parts by (messageID, ordinal | toolID).** The row list changes only on structure, and token updates touch one leaf.
4. **Grouping = path per part, then merge adjacent equal prefixes.** Text breaks runs. Questions are alone. Exploration tools nest.
   - Label rule: count finished work only, and show the running item's verb ("Running command…") until something finishes.
5. **The finished turn folds into a group plus the final answer** via "text before the run's last tool call is commentary" (with a provider phase override).
6. **Permission and question UI replaces the composer**. The blocked tool stays visible, warning-coloured, below its collapsed group.
7. **Follow machine**:
   - Following / Detached / Anchored; "Jump to latest" only when more than one screen up.
   - A disclosure keeps the end while following, else anchors the pressed row.
   - Selecting text detaches.

---

## t3code: how the chat feed is built

Clone: `/tmp/feed-research/t3code` (pnpm monorepo, React 19 + Effect + `@effect/atom-react`, TanStack Router).
Main files:
- `apps/web/src/components/chat/MessagesTimeline.tsx` (2463 lines): list component, LegendList, scroll.
- `apps/web/src/components/chat/MessagesTimeline.logic.ts` (~3400 lines): entries → rows. Grouping, folds, live rows.
- `apps/web/src/session-logic.ts`: projection turn items → `TimelineEntry` / `WorkLogEntry`.
- `apps/web/src/components/chat/{TimelineWorkGroupRows,TimelineWorkEntryRow,TimelineAssistantRows,TimelineV2EventRow,V2ItemInspector}.tsx`: row UIs.
- `apps/web/src/components/ChatMarkdown.tsx` + `chat/markdownStreamBlocks.ts` + `chat/markdownRenderer.ts`: markdown.
- `apps/web/src/components/chat/{useTimelineFollow.ts,timelineViewport.ts}`: follow and scroll.
- `packages/contracts/src/orchestrationV2.ts`: wire schema. `packages/client-runtime/src/state/*`: reducer and atoms. `packages/client-runtime/src/work-log/presentation.ts`: tool labels and group summaries, shared with mobile.
- Mobile: `apps/mobile/src/features/threads/ThreadFeed.tsx` (5.6k lines) + `packages/client-runtime/src/work-log/threadFeed.ts` (3.7k lines). This is a separate, parallel row-derivation pipeline.

### 1. Data model

**Server-side items, not message parts.** A thread projection (`OrchestrationV2ThreadProjection`) holds `messages`, `plans`, `turnItems`, and `visibleTurnItems: ProjectedTurnItem[]`, plus runs, attempts and checkpoints. Each turn item is a tagged union on `type` (`orchestrationV2.ts:2186-2440`): `user_message`, `assistant_message` (`streaming: bool`, `phase`), `reasoning` (`streaming`), `proposed_plan`, `todo_list` (steps), `user_input_request`, `file_change` (fileName, additions/deletions, diffStr/oldStr/newStr, operation, changes[]), `command_execution` (input, output, `outputOmitted`, exitCode, `monitor`), `file_search`, `web_search`, `approval_request`, `checkpoint`, `run_interrupt_request/result`, `system_notice`, `error` (failure.class e.g. `usage_limit`, resetAt), `compaction`, `handoff`, `fork`, `thread_created`, `subagent`, `dynamic_tool` (MCP and other tools), `notification`, plus cards (`secret_request`, `link_request`, `handoff_request`, `feedback_request`).
- Common base fields (`:2021-2051`): `id, threadId, runId, nodeId, parentItemId, ordinal, status, title, startedAt, completedAt, updatedAt`, `toolSurface/toolIcon/toolSource`, and the wire-only `deferredWork {cursor,itemCount,lastOrdinal,deferredTurn}`.
- **Status state machine** (`:1929`): `idle | pending | running | waiting | completed | failed | cancelled | interrupted`. On the web this maps to `WorkLogToolLifecycleStatus` = `idle|inProgress|completed|failed|declined|stopped` (`session-logic.ts:63`).
- `ProjectedTurnItem = {position, visibility: local|inherited|synthetic, sourceThreadId, sourceItemId, item}` (`:2470`). Forks and handoffs show items inherited from a parent thread without copying them.
- Domain events (`:2496+`) are coarse upserts: `turn-item.updated`, `message.updated`, `run.updated`, `plan.updated`, `checkpoint.captured`, … Each carries the **whole** item.

**Streaming deltas.** The server persists full items. A per-subscriber encoder `withLiveTextDeltas` (`apps/server/src/orchestration-v2/ThreadStream.ts:663`) rewrites append-only updates to text, reasoning or plans as compact `text-delta` frames: `{target: message|turn-item|plan, id, offset, chunk, done?, mirrorItemId?}` (`orchestrationV2.ts:4874`). It also fuses a message update and its mirrored turn-item update into one frame. Clients opt in with `acceptTextDeltas` in `SubscribeThreadInput` (`:4743`, which has many `accept*` capability flags).
- **Client reducer** (`client-runtime/src/state/orchestrationV2Projection.ts:647`, `applyTurnItemTextDelta` around `:560`):
  - The delta applies only if the record is still `streaming && status==="running"` **and** `text.length === offset`. Otherwise it returns `null`, which makes the caller **resync** from a snapshot.
  - After `MAX_TEXT_DELTA_RESYNCS = 2` (`threadStream.ts:35`) the client stops taking deltas and uses full events.
  - The reducer appends `${prev}${chunk}` and replaces only that array slot (`replaceProjectionArrayItem`), both in `turnItems` and in the matching `visibleTurnItems` row. It scans from the end.
- **Batch coalescing** (`client-runtime/src/state/environmentThreads.ts:775-830`): consecutive deltas in one received batch for the same target/id with contiguous offsets merge into one chunk before reducing. A batch that changes nothing keeps the same state object, so nothing re-renders (`:964`).
- Store: Effect `SubscriptionRef` per thread, exposed through **Effect Atom families** keyed by `environmentId:threadId` (`client-runtime/src/state/threadDetail.ts:730-990`, `Atom.family(...)`, `setIdleTTL(0)`).

**The key re-render trick: "quiet" structure vs streamed text.**
- `ThreadStructure` (`state/models.ts:62-79`) is the projection without the fields that move while a reply streams.
- `makeTimelineVisibleTurnItemsSelector` (`threadDetail.ts:452`) **holds the previous array** while only streamed assistant text changed (`sameApartFromStreamedAssistantText`).
- The timeline's rows therefore do not re-derive per token. Each streaming assistant row reads its text from its own atom: `useAssistantMessageText(threadRef, itemId)` → `assistantMessageTextAtom` (`apps/web/src/state/entities.ts:322`; used in `TimelineAssistantRows.tsx:41`: "The timeline holds a streaming message's row while only its text grows").

**Projection → TimelineEntry → Row (3 stages).**
1. `session-logic.ts` turns projected items into `TimelineEntry` (`:109`): `message | proposed-plan | html-render | home-widget | sent-message | mcp-app | work | event`. `work` wraps a flat `WorkLogEntry` (`:71`) with label, tone `thinking|tool|info|error`, command, changedFiles, toolLifecycleStatus and the raw item.
2. `deriveMessagesTimelineRows` (`MessagesTimeline.logic.ts:1945`, ~1000 lines) makes `MessagesTimelineRow` (`:598`). Kinds: `message`, `assistant-meta`, `work`, `work-live`, `work-toggle`, `thinking`, `working`, `turn-fold`, `attempt-fold`, `context-compaction`, `event`, `proposed-plan`, `viewed-images`, `worktree-setup`, plus embeds.
3. Incremental and stable row identity, in `useTimelineRows.ts`:
   - `useIncrementalTimelineRows` → `deriveMessagesTimelineRowsWithState(input, previous)`. Its fast path is `replaceStreamingMessageRows` (`logic.ts:3083`): if the entry count and every shallow-compared context are unchanged and the only differences are streaming text, thought or plan updates, it **patches** the affected rows and skips the full derivation. Otherwise it returns null and does a full derive.
   - `useStableRows` → `computeStableMessagesTimelineRows` (`:3273`) keeps the old row object when `isRowUnchanged` (a per-kind field compare), so memoized row components bail out.
   - Derived rows are cached in a WeakMap keyed by the `timelineEntries` array, so switching back to a thread is free.

### 2. Rendering

**Framework.** React 19 with React Compiler (oxlint rules such as `no-unreasoned-state-sync` force a reason comment on every effect).

**Virtualization.** `@legendapp/list/react` `LegendList` (`MessagesTimeline.tsx:1932`). Settings:
- `estimatedItemSize={90}`, `keyExtractor=row.id`, `recycleItems` is not used.
- `maintainVisibleContentPosition={data:true,size:true}`, `maintainScrollAtEnd` (see section 3), `initialScrollAtEnd`, `anchoredEndSpace`, `alwaysRender` for pinned rows.
- **Height estimation trick** (`:2138-2146`): LegendList estimates unmeasured rows from the average for their `getItemType`. Messages are bucketed by `log2(text.length/1000)`. A long message (bucket ≥ 2) gets a **type of its own (`message:<id>`)**. Long messages of similar length can differ in height by orders of magnitude, and a shared estimate caused nested-update loops.
  ```ts
  function getItemType(item) {
    if (item.kind !== "message") return item.kind;
    const b = Math.max(0, Math.floor(Math.log2(item.message.text.length / 1000)));
    return b < 2 ? `message:${item.message.role}:${b}` : `message:${item.message.id}`;
  }
  ```
- A fresh list hides its rows (`invisible`) until a restore lands, so no partial frame is painted while it scrolls to an unmeasured row (`:1966-1972`).
- Row content is `memo(TimelineRowContent)`, a switch on `row.kind` (`:2148`). Per-row context providers prevent thread-context leaks, because "LegendList moves rows one commit late" (`:1776`).
- An expanded tool group is **its own nested LegendList** with fades and follow-on-append (`TimelineWorkGroupRows.tsx:180`, `ExpandedWorkGroupEntries`, 28 px per entry). Its scroll position is remembered per group.
- Mobile uses `KeyboardAwareLegendList` from `@legendapp/list/keyboard` (`ThreadFeed.tsx:5344`).

**Markdown.**
- Parser: `@pierre/words` (a **WASM** markdown parser) → hast → `hast-util-to-jsx-runtime` (`markdown/wordsHast.ts`, `chat/markdownRenderer.ts`). It is not react-markdown or remark.
- A module-level parse cache, capped at 500k chars, holds **immutable React elements** keyed by text, so a remount after a virtualized scroll or a thread switch does not re-parse (`markdownRenderer.ts:17-40`). One huge message is never cached (it would evict everything else).
- **Block splitting while streaming** (`markdownStreamBlocks.ts:321` `splitMarkdownStreamBlocks`):
  - Text is cut at blank lines that close every open block.
  - Fences, list continuation, `★ Insight` callouts, raw HTML and setext headings are respected.
  - The split bails out (returns null, so the whole text renders) on document-wide syntax: footnotes, `$$`, `:::`, reference definitions, and duplicate heading slugs.
  - Checkpoints for up to 8 streams are cached, so each chunk rescans only from the last block start.
- `ChatMarkdown` (`ChatMarkdown.tsx:2580-2670`):
  - Finished blocks render as `<MarkdownSource key={index} cache>`. Their element array is cached in a WeakMap keyed by the `finished` array identity. Only the tail block `<MarkdownSource key={finished.length}>` re-parses per chunk.
  - Blocks are **kept after completion** for the same `streamingId`. Merging them would clear the reader's selection and reset code wrapping.
  - `data-streaming` drives a fade-in. A `shownStreamingIds` set stops the fade from replaying on remount.
- Code blocks: the shell "Run" button shows only once the fence is closed and streaming has stopped (`:2301`). Mermaid and HTML previews render only when not streaming (`:2328`).

**Avoiding per-token whole-list work.** Four layers, summed up:
1. Server deltas are coalesced per batch.
2. The quiet structure selector holds the row inputs stable.
3. A per-row text atom feeds the streaming message.
4. Markdown re-parses only the tail block.

Timers ("Working for 12s") write `textContent` from a shared 1 s clock via a ref callback, with no React state (`lib/tickTextContent.ts:18`). Shimmer and spin animations pause off-screen via an IntersectionObserver that sets `--visible-animation-state` (`lib/visibleAnimation.ts`). The content lane width is observed only on viewport or setting changes, "never with streamed content; measuring per content frame would force a layout on every chunk" (`MessagesTimeline.tsx:1462`).

### 3. Scroll

- Built on LegendList's `maintainScrollAtEnd` (`MessagesTimeline.tsx:241-256, 1392-1405`): `{on:{dataChange, itemLayout, layout}, animated}`.
  - It is animated (smooth) only while working, not syncing, not reduced-motion, and the list has settled. Otherwise it is instant.
  - It is disabled when follow is released, during a citation jump or a position restore, and while the anchored end space is active.
  - `maintainScrollAtEndThreshold={1}`.
- **At-end check** (`MessagesTimeline.logic.ts:375-388`): `contentLength - scroll - scrollLength <= 40px`. LegendList's own `isAtEnd` is only a fallback, because it double-subtracts the composer inset.
- **Follow is an explicit state machine** (`timelineViewport.ts:285-325`):
  - States: `following | released{atEnd}`. Events: `navigated | followEnd | reachedEnd | leftEnd`.
  - `leftEnd` while following is ignored. Streaming makes the list leave the end band for one frame per chunk.
  - `reachedEnd` re-arms follow only if the user had actually left the end.
- **What counts as the user scrolling away** (`navigationReleasesFollow`, `:262`). All input comes from one `attachTimelineViewport` listener (`:89`) that turns input into navigation signals:
  - wheel up, only if the content can scroll up;
  - key up/PageUp;
  - pointer on the scrollbar;
  - touch, only once outside the end band;
  - a text-selection drag past the edge.
  - Programmatic scrolls are wrapped in `holdProgrammaticScroll()` so they are not read as the user's.
  - Downward input never releases follow inside the end band.
- Follow lives in a store outside React, so a scroll gesture does not re-render ChatView unless the mode flips (`useTimelineFollow.ts:203`).
- **Anchored new turn (ChatGPT-style)**:
  - When a run starts while following, the user's just-sent message is anchored near the top (`CHAT_TIMELINE_ANCHOR_OFFSET`). LegendList `anchoredEndSpace` (`@t3tools/shared/chatList.ts`) adds blank space below it, so the answer streams downward under the prompt instead of pushing it up (`useTimelineFollow.ts:296-323`).
  - The anchor is released by a scroll-to-end, by user navigation, or by tool activity (`shouldReleaseTimelineAnchorForToolActivity`).
  - Mobile does the same and notes an RN inset hit-test workaround (`ThreadFeed.tsx:5348`).
- **Scroll-to-end pill**: `<ScrollToEndButton summary=…>` (`ChatView.tsx:4380`).
  - Showing it is **debounced 150 ms**, so it does not flash during thread switches. Hiding it is immediate (`useTimelineFollow.ts:66`).
  - The pill carries a summary such as "2 queued · waiting on X" (`ChatView.tsx:3918`).
- **Expanding content above**: `maintainVisibleContentPosition` handles it, plus `preserveReadingPosition` (`lib/preserveReadingPosition.ts`). Native anchoring keeps a paragraph's start fixed, which loses the visible line in a long paragraph. This helper anchors on a caret Range at the visible line instead, and re-pins on width resize.
  - Viewport resize while at the end re-pins via `flushSync(scrollToEnd)` in a microtask (`MessagesTimeline.tsx:1436-1450`).
  - The footer growing (status lines, queued runs) calls `onGrow` (`TimelineListFooter`, `:203`).
- **Per-thread position memory**:
  - `rememberTimelinePosition` stores, per thread, the anchor row, the offset within it, atEnd, and **disclosure state**: expanded runs, work groups, attempts, and per-group scroll offsets (`:1140-1172`).
  - A thread reopens where you left it. If you were at the end, it follows.
- History paging: `transitionThreadHistoryAutoLoad` is a state machine that auto-loads earlier pages near the top and fills `history gaps` (seams) left by bounded snapshots and jumps.
- `TimelineMinimap` gives turn navigation (a strip of ticks per turn and a step up/down command).

### 4. Behaviour rules

**Tool-call visibility setting** (`contracts/src/settings.ts:382`): `showAll | hideSuccessful | hideAll | zen`.
- The hideable types are command, file_change, file_search, web_search and dynamic_tool (`presentation.ts:443-458`).
- `zen` keeps only user messages, the terminal answer of each turn, pending approvals, question answers, errors and compactions (`MessagesTimeline.logic.ts:1774, 1854-1905`).

**Grouping consecutive tools** (`logic.ts`, inside `deriveMessagesTimelineRows`, `work` branch around line 2520):
- Consecutive `work` entries with the same `runId` **and** attempt merge into one group.
- These always break a group and render standalone:
  - a pending approval;
  - a failed `error` item, `tone==="error"`, or `runtime.error`;
  - a `system_notice` or standalone notification;
  - a `todo_list`;
  - a question answer;
  - a compaction;
  - a fold anchor.
- The group then renders as one of these rows:
  - **any entry still in progress in the active run** → `work-live`: one row showing the **latest active entry**, expandable to the full group;
  - **exactly one settled tool** → a plain `work` row with a single-call label ("Edited foo.ts", "Ran `pnpm test`");
  - **several settled tools** → a `work-toggle` collapsed summary row, plus an `expanded` group row when opened.
- **Summary sentence** (`summarizeToolGroup`, `presentation.ts:908`):
  - Entries are bucketed by action (`read | edit | command | code-search | search | file-search | browser | …`).
  - The **2 highest-priority buckets** are kept, in original order.
  - Sources (MCP/integrations) get a "Used X integration" prefix.
  - Anything left over becomes "performed N other actions".
  - Clauses are joined locale-aware, with lowercase after the first (German exception).
  - A reasoning-only group reads "Thought" or "Thought (×3)".
  - `hasFailure` reflects the latest tool entry. A failure tints the toggle.
- Images viewed in a group stay visible as a `viewed-images` thumbnail row even when the group is collapsed.

**Finished turn collapses: "Worked for 1m 12s"** (`deriveTurnFolds`, `logic.ts:1411-1600`). Once a run is no longer streaming, everything in the turn **except** the following folds under a `turn-fold` row:
- the terminal assistant message;
- trailing non-foldable activity (in-progress or failed);
- the latest compaction divider;
- persistent resource cards;
- live subagent cards;
- retained replies;
- failed items;
- question answers;
- run notifications.

The label is `Worked for {duration}` or `You stopped after {duration}`. The duration sums run spans, steers included, and excludes wake-wait gaps. A stopped run stays itemized until a newer run starts. Steers split a turn into segments, and each segment has its own fold below the steer.
- **The server does not even send folded work by default**: `deferredWork.cursor` on the anchor. Expanding a fold calls `loadEarlierHistory({workAnchorId})` and shows a 3-line skeleton. A failure reads "Couldn't load work. Click to retry." (`MessagesTimeline.tsx:2344-2426`).
- Settled reasoning, subagents and checkpoints can also arrive preview-only (`acceptCompactItemBodies`). The full body is fetched with `getTurnItem` on expand (`turnItemNeedsDetailFetch`).
- The assistant's meta footer (copy, timestamp, fork, reply) moves **below** the trailing tool groups of the run via an `assistant-meta` row (`attachTrailingToolGroupsToAssistant`, `:1620`).

**Running turn progress**:
- A `working` row at the **top of the active turn**, right after the user prompt (`activeTurnHeaderIndex = lastResponseBoundaryIndex+1`). It reads `Working for <live timer>`, or "Setting up worktree…" or "Compacting…" with shimmer. It has a bottom border and can disclose the running subagents (`TimelineWorkGroupRows.tsx:397`).
- At the **bottom**, a `thinking` live-activity row with a brain icon and a shimmer overlay. It appears when nothing else is active and no reply is streaming. Its label is chosen in this order:
  1. the provider-starting label;
  2. "Waiting on N agents";
  3. `liveAnswerPreview`: the **first bold heading or first sentence of the latest reasoning or answer text** (`liveThoughtLine`, `presentation.ts:1132`);
  4. "Thinking".
- If the latest tool failed, the thinking row becomes the disclosure for that failed group.
- Running tool rows show `Editing foo.ts` / `Creating …`, and change to `Edited` / `Failed to edit` / `Declined · path` / `Stopped · path` when done (`presentation.ts:476-497`).

**Results**:
- A tool row is a one-line, truncated label with a chevron. Clicking expands it **inline** into `V2ItemInspector`: arguments with JSON wrap points, output, a file-read excerpt, search results, and todo steps.
- When the label alone is cut off, expanding wraps it instead (the label is measured via ResizeObserver).
- Command output is a `CommandOutputPanel`. It **subscribes to the live output stream only while it is mounted and expanded** ("collapsed rows and other threads receive nothing"), is resizable, and caps at min(640 px, 60% of the viewport) with stick-to-bottom inside (`CommandOutputPanel.tsx:37,128`).
- **Edits have no inline diff.** The row shows `+N -M` and an "Open diff" button that opens the side diff panel (`V2ItemInspector.tsx:443-490`). Raw `diffStr` shows only for failed edits. Turn-level diff summaries come from checkpoints (revert per user message).

**Thinking/reasoning**:
- Reasoning is a work entry (tone `thinking`) that sits inside tool groups and folds away.
- While running, it appears only as the one-line live thought on the `thinking` row.
- Expanded, it is `ReasoningTraceContent` (full markdown).
- `settleSupersededReasoning` marks older reasoning as settled once newer reasoning arrives.

**Errors and retries**:
- An `error` item renders as a standalone row with a red (or, for usage limits, yellow) icon, the message, and an always-visible timestamp. A usage limit adds the reset time **with an explicit time zone**. There is also a retry button for workspace-preparation failures and a "Verify Google account" link (`TimelineWorkEntryRow.tsx:500-560`).
- Retried attempts fold into an `attempt-fold` "Superseded attempt" row.
- Thread-level errors go to `ThreadErrorBanner`.
- A blank settled reply is dropped when a later one supersedes it. Otherwise it shows "(empty response)".

**Approvals**:
- Shown **inline at the item's position** as a card (`TimelinePendingApprovalRow.tsx`: "what is asked, the request itself, then the answers"). The kinds are command, file-change, file-read, permission and mcp-elicitation.
- A pending approval breaks tool grouping and suppresses the "thinking" row.
- The composer also has `ComposerPendingApprovalActions` and a `ComposerPendingUserInputPanel` for questions, so the answer UI sits in the composer slot.
- Child-thread approvals bubble up (`ChildThreadApprovals.tsx`).

**Subagents**:
- Subagents are **separate child threads**, not nested transcripts.
- In the parent, a `subagent` item renders as `V2LifecycleRow` lines (status dot, elapsed time, open-thread link), with "Show N more / Show less" past a limit (`TimelineV2EventRow.tsx:23-50`).
- While running, they also appear as a disclosure on the `working` row. There is a `ThreadSubagentsPanel` side panel.

**Todos and plans**:
- A `todo_list` item is a standalone row (never grouped) whose inspector lists the steps. Tasks also appear in the thread details panel (`ThreadDetailsTasks.tsx`).
- `proposed_plan` is its own card (`ProposedPlanCard`), streamed via plan deltas.

**Queued and steer messages**:
- The list **footer** (inside the virtualized list, after the last row) holds, in order: `ThreadNow` (attention, work, goal), the status line, guest messages, `QueuedRunsControl` (queued turns), and a missing-workspace warning (`ChatView.tsx:3935`).
- Optimistic queued user messages count until the server has them.
- A steer (a message sent mid-turn) shows inline with a "steer" label and splits the turn's work into segments.
- Consecutive user messages are visually joined (`groupedWithNext/Previous`, tighter corners).

### 5. Clever bits and smells

**Clever / fast**
- **Offset-checked append deltas with automatic resync**, coalesced per batch. The server encodes deltas per subscriber, so the DB and events stay whole-item.
- **"Quiet structure" selector + per-message text atom**: row derivation ignores streamed text completely, and only the streaming message component re-renders.
- **Incremental row patching** (`replaceStreamingMessageRows`) plus stable row identity (`isRowUnchanged`), on top of memoized rows.
- **WASM markdown + an immutable element cache + block split with a tail-only re-parse.** Blocks are kept after completion so the selection survives.
- **getItemType size buckets, with a type of its own per long message**, to tame virtualized height estimates.
- **The server defers folded work**: completed turns arrive as "Worked for 2m" plus a cursor, and the body loads on expand. Bounded snapshots are paged by a byte budget (`apps/server/src/orchestration-v2/threadHistoryPaging.ts`).
- The follow state machine with the "end band" rule (the one-frame `leftEnd` flicker while streaming never releases follow; downward input never releases inside the band). Programmatic-scroll holds. The pill debounced on show only.
- Anchoring a new turn's prompt at the top with end space below.
- Timers via `textContent` and animations paused off-screen. Command output subscribed only while expanded.
- The fold label is a sentence ("Read 3 files, ran 2 commands, and performed 1 other action"), using the top 2 action buckets.

**Smells / pitfalls**
- Huge files: `ChatView.tsx` 5k lines, `MessagesTimeline.tsx` 2.5k, `MessagesTimeline.logic.ts` 3.4k. `deriveMessagesTimelineRows` alone is about 1000 lines of special cases (compaction-on-return, wake runs, steers, zen, worktree setup).
- **Web and mobile derive rows separately**: `MessagesTimeline.logic.ts` vs `client-runtime/work-log/threadFeed.ts` (3.7k lines). Rules drift unless they are kept in step by hand. Only `presentation.ts` is shared.
- Many workarounds for LegendList quirks (commits one frame late, double-subtracts insets, recycles containers, hides rows until measured, needs `dataVersion` bumps). Scroll correctness depends on a third-party list's internals.
- Many effects carry `oxlint-disable … no-unreasoned-state-sync` comments. The scroll and restore logic is effect-heavy and order-sensitive (it must land "after LegendList's own layout effects").
- The capability-flag explosion on subscribe (`accept*` ×10) means protocol versioning lives in flags.

---

## Paseo: how the chat feed is built

Clone: `/tmp/feed-research/paseo`. Monorepo: `packages/app` (Expo / React Native + react-native-web, one codebase for
iOS/Android/web/desktop), `packages/server` (the daemon), `packages/protocol` (zod wire schemas + types), `packages/client`.
The feed code is in `packages/app/src/agent-stream/` (view + scroll strategies), `src/types/stream.ts` (item model +
reducer, 2.4k lines), `src/timeline/` (sync + reducer queue), `src/tool-calls/` (grouping/expansion),
`src/components/message.tsx` (row components), `src/components/markdown/` (streaming markdown).
Paths below are relative to `packages/app/src` unless they start with `packages/`.

Overall: a heavily engineered, flat list of typed rows. A head/tail split separates streaming rows from committed rows.
On web they use TanStack Virtual for old history only, on native LegendList. Text is revealed at a paced rate. Markdown is
split into sealed blocks plus a live tail. Long comments explain every scroll edge case. It is very polished, but it is
also very complex (`strategy-web.tsx` is 1841 lines and `view.tsx` is 2062 lines).

### 1. Data model

**Wire (server → client)**: `packages/protocol/src/agent-types.ts:455` `AgentTimelineItem` is a discriminated union:
`user_message | assistant_message{text,messageId} | reasoning{text} | tool_call | todo{items} | error{message} |
notification{level} | compaction{loading|completed} | plugin | provider_switch`. Stream events (`:477`) are
`thread_started, turn_started, turn_completed{usage,metrics}, turn_failed, turn_canceled, usage_updated, mode_changed,
permission_requested/resolved, rewind, timeline{item}...`.
- Tool calls: `ToolCallBase {callId, name, mcp?, detail: ToolCallDetail, metadata?}` plus a status union
  `running|completed|failed|canceled`. `error` is non-null only on failed (`:364-399`).
- `ToolCallDetail` (`:265`) is a **normalised, provider-agnostic shape**: `shell{command,cwd,output,exitCode}`,
  `read{filePath,content,offset,limit}`, `edit{filePath,oldString,newString,unifiedDiff}`, `write`,
  `search{query,toolName,filePaths,webResults,numFiles,numMatches}`, `fetch`, `worktree_setup`,
  `sub_agent{subAgentType,description,childSessionId,log,actions[]}`, `plain_text`, `plan{text}`,
  `unknown{input,output}`. The server maps each harness's tools into these shapes, so the UI renders on `detail.type`
  and never checks the tool name.
- Each row carries a `TimelinePosition {epoch, seq, anchorSeq}` (`types/stream.ts:899`). `seq` is the last change to
  the row and `anchorSeq` is where the row started. A rewind retires rows by anchorSeq.
- **Server storage**: canonical append-only rows, one per delta, each with a seq. `packages/server/src/server/agent/timeline-projection.ts`
  makes a "projected" view that merges rows (`assistant_merge`, `reasoning_merge`, `tool_lifecycle`, `identity`).
  Each projected entry keeps `seqStart/seqEnd/sourceSeqRanges`. Fetch is paged: `fetch_agent_timeline_request
  {direction: tail|before|after, cursor{epoch,seq}, limit, projection, wholeTurns}` (`protocol/src/messages.ts:2358`).
  `wholeTurns` keeps pages from splitting a turn.
- The server coalesces assistant deltas into **60 ms windows** (`agent-stream-coalescer.ts:4`
  `AGENT_STREAM_COALESCE_DEFAULT_WINDOW_MS = 60`).

**Client item model** (`types/stream.ts:87`): `StreamItem = user_message | assistant_message | thought{status:
loading|ready} | tool_call{payload:{source:"agent"|"orchestrator", data}} | todo_list | notification | compaction |
provider_switch | plugin | turn_summary` (turn_summary is synthetic, made by turn collapse). `turnMetrics` is optional on
any item.

**Head/tail split** (the key structural trick, `types/stream.ts:2329` `applyStreamEvent`):
- `tail` holds committed history. `head` holds only the streaming kinds (`STREAMABLE_KINDS = assistant_message,
  thought`, `:2038`).
- A delta for a streamable kind is reduced into the head only. Any other kind (a tool call, a todo, an error) flushes the
  head into the tail first and then goes into the tail. `turn_completed/failed/canceled` flushes everything and marks
  thoughts `ready`.
- `shouldFlushHead` (`:2162`) flushes when the kind switches (thought→text), when the messageId changes, when the turnId
  changes, or on a permission event that ends reasoning.
- The effect: while text streams, the tail array keeps its identity, so all history memos and rows stay put.
- Delta reducer for text (`appendAssistantMessage`, `:1183`): if the last row is an assistant_message with the same
  messageId, it does `text: prev.text + chunk` with an immutable splice (`[...slice, updated, ...slice]`). Otherwise it
  appends a new row. `findContinuedAssistantIndex` lets a reply continue after notices or plugins that came in
  mid-stream, but never across a user message.
- Tool-call status merge is monotonic (`mergeAgentToolCallStatus`, `:1411`): failed always wins, canceled sticks
  unless the call already completed, and completed beats running. Detail fields merge (`mergeToolCallDetail`) so a
  later partial update doesn't wipe earlier fields.
- User messages are optimistic and keyed by `clientMessageId`. They reconcile against the canonical row
  (`upsertUserMessageAcrossStream`, `replaceWithCanonicalStream` `:810`).

**Store**: zustand (`stores/session-store.ts`). Per server session: `agentStreamTail: Map<agentId, StreamItem[]>`,
`agentStreamHead: Map<agentId, StreamItem[]>`, plus a timeline cursor map.
- Events are queued and **applied in one batch per frame** (`timeline/session-stream-reducers.ts:2197-2218`). The flush
  is scheduled with both `requestAnimationFrame` and a 48 ms `setTimeout` (`AGENT_STREAM_REDUCER_FLUSH_DELAY_MS = 16*3`,
  `:29`); whichever fires first wins. The timer keeps hidden tabs advancing:
  ```ts
  const timerId = setTimeout(run, AGENT_STREAM_REDUCER_FLUSH_DELAY_MS);
  const frameId = typeof requestAnimationFrame === "function" ? requestAnimationFrame(run) : null;
  ```
- Gap detection: `catch_up` side effects call `recoverTimelineGap(agentId, cursor)` to refetch the missing range
  (`timeline/viewed-timeline-sync.ts`, 1.4k lines).

### 2. Rendering

- **Framework**: React + React Native (Expo), with react-native-web on web/desktop. Styling uses react-native-unistyles.
- **Render model** (`agent-stream/model.ts`): `buildAgentStreamRenderModel` gives `segments = {historyVirtualized,
  historyMounted, liveHead}`. Every derived array is cached in `WeakMap`s keyed on the source array's identity, so a text
  delta, which leaves the tail unchanged, recomputes nothing (comment at `model.ts:59`).
- **Web virtualization** (`agent-stream/strategy-web.tsx`, `web-virtualization.ts`, `history-window.ts`):
  - Under 100 rows (`DEFAULT_WEB_PARTIAL_VIRTUALIZATION_THRESHOLD`) there is no virtualization: everything is mounted.
  - Above that, only *older* history goes through `@tanstack/react-virtual` `useVirtualizer` (`strategy-web.tsx:666`).
    The newest 20 rows (`DEFAULT_MOUNTED_RECENT_STREAM_ITEMS`), extended back to a turn boundary and capped at 60
    (`MAX_MOUNTED_WEB_WINDOW_ITEMS`), plus the live head are always real DOM. So streaming never touches the virtualizer.
  - `estimateSize` uses a per-row measured-height cache keyed by row id and content width, falling back to a heuristic
    (`estimateStreamItemHeight`: user msg 96 / 220 with images, collapsed tool row about 40, assistant text from a
    char-count height cache). `overscan: 8`, `getItemKey = row.id`.
  - They turn off TanStack's own scroll correction (`shouldAdjustScrollPositionOnItemSizeChange = () => false`) and do
    it themselves in a layout pass. Mobile web doesn't split history.
- **Native** (`strategy-native.tsx`): `@legendapp/list` **LegendList** (v3.7.1), **not inverted**:
  `alignItemsAtEnd`, `initialScrollAtEnd`, `recycleItems={false}` (rows hold local state such as PlanCard, TodoListCard,
  Markdown and shimmer, so they are not recycled), `drawDistance` grows after the first paint
  (`InitialDrawDistanceExpansion`), and `getEstimatedItemSize` comes from `initial-row-estimate.ts` (assistant text
  length / 4 dp, clamped 80–480; tool/thought/summary rows 32). The comment there says LegendList's default of 100 dp
  over-mounts tall turns. FlashList and FlatList are not used for the feed. `@tanstack/react-virtual` is used on web only.
- **Row memoisation**: `StreamRow` is `memo`, and **item identity is the render signal**. `history-row-revision.ts`
  (`useRevisedHistoryRows`) clones only the rows whose display state changed (a group toggled, a breakpoint switch) so
  those rerender, and every other row keeps its identity. `ToolCall` and `ExpandableBadge` have custom `arePropsEqual`.
  Expansion state lives outside React in `createToolCallExpansion()` (`tool-calls/expansion.ts`), with a listener set per
  call id. Toggling one call notifies only that row, and toggling a group publishes a new `expandedGroups` object.
  `NearBottom` (`near-bottom.ts`) is a tiny external store, so detaching from the bottom rerenders only the
  jump button.
- **Streaming markdown** (`components/markdown/streaming.ts`, `renderer.tsx:132`):
  - Parser: `mdast-util-from-markdown` + GFM tables. Native renders with their own fork,
    `react-native-enriched-markdown` (`EnrichedMarkdownText`). Web has its own renderers (`renderers.web.tsx`).
  - `createStreamingMarkdownSplitter` keeps a **boundary**. Only complete lines can close a block. Blocks before the
    boundary become sealed **head parts** of up to 2000 chars (`HEAD_PART_LENGTH`). A sealed part never changes again and
    is memoised, keyed by its start offset. Only the source after the boundary is re-parsed per line, so the work per
    frame is bounded by the last block.
  - Fallbacks: an HTML node keeps everything from there on in the tail (it needs document context), and a link
    definition anywhere renders the message as one document.
  - `streaming-stabilize.ts` "stabilises" the tail: it closes unclosed fences and math, and gives a half-typed link the
    sentinel href `paseo-pending-link:`, styled as a link but inert.
- **Paced text reveal** (`agent-stream/text-reveal.ts`): the store keeps the full text and only the *rendered slice* is
  paced. The reveal step is proportional to the backlog over a 150 ms horizon, at most once per 60 Hz frame, with
  elapsed time clamped to 250 ms and a 1-char floor. Cuts are snapped to grapheme boundaries with `Intl.Segmenter`. If
  there is no segmenter, each arrival is painted whole.
  ```ts
  const step = Math.ceil((backlog * elapsedMs) / horizonMs);
  return Math.min(backlog, Math.max(1, step));
  ```
- **Huge messages**: the render is capped at 32k chars (`components/assistant-message-render-limit.web.ts`), cut at a
  grapheme boundary.

### 3. Scroll

- There is no off-the-shelf stick-to-bottom lib. All of it is hand-written: `strategy-web.tsx`,
  `bottom-anchor-controller.ts` (794 lines), `native-end-pin.tsx`, `reading-anchor.ts`, `native-disclosure-hold.ts`.
- **Web follow logic** (`strategy-web.tsx:52-62, 1189-1210`):
  - `followOutput` state plus a ref. Near-bottom threshold is 64 px (`AUTO_SCROLL_BOTTOM_THRESHOLD_PX`). Re-attaching
    needs ≤1 px (`AUTO_SCROLL_RESUME_THRESHOLD_PX`) and a downward scroll.
  - **Following stops only on an upward scroll *with input evidence***: a wheel, touchmove, keydown or scrollbar drag
    within the last 100 ms (`UPWARD_INPUT_EVIDENCE_TIMEOUT_MS`). A programmatic or layout scrollTop change never
    detaches. Nested scrollers that can take the upward input (a tool detail box) don't count
    (`canNestedScrollerConsumeUpwardInput`).
    ```ts
    const userScrolledUp = scrolledUp && hasUpwardInputEvidence();
    if (!followOutputRef.current && isAtBottom && scrolledDown && !isJumpSettling()) setFollowOutput(true);
    else if (followOutputRef.current && userScrolledUp) stopFollowingOutputFromUserIntent();
    ```
  - The scroll listener is registered in the **capture phase**, so it reads user movement before the virtualizer's
    listener applies a layout correction.
  - Sticking to the end: a `ResizeObserver` on both the container and the content calls `forceStickToBottom()` **in the
    same callback** (before paint, so the grown row never shows at the old offset for a frame). A `MutationObserver`
    (childList/characterData/subtree) catches paced-reveal commits that happen without a React rerender of the viewport
    (`:1355-1405`).
  - CSS `overflow-anchor: auto` only while following (for late image growth). While detached it is `none`, and
    `reconcileReadingPosition` alone owns anchoring (`:1652`).
- **Reading anchor** (`reading-anchor.ts`): it records the row at the reading line (8 px offset) and its top. After a
  layout change it restores scrollTop so that row stays put. If the row was hidden (folded into a turn summary), it
  falls back to the next surviving row (`findHiddenAnchorReplacement`).
- **Disclosure hold** (`StreamViewportHandle.holdRow(rowId, apply, triggerEdge)`, `strategy.ts`): when a tool call,
  group or "show more" is expanded, the row's **trigger edge** (top for headers, bottom for "show more") stays fixed.
  Following stops, and it resumes if the expand leaves the list at its end. Every toggle goes through `hold(toggle)`.
- **Native**: following uses an "end pin". A zero-height absolutely positioned view (`nativeID "paseo-end-pin"`) is the
  first native child, so RN's `maintainVisibleContentPosition` keeps the end on the **UI thread** in the same frame a row
  mounts. LegendList's `maintainScrollAtEnd` is not used because it scrolls from JS after the mount and lands short.
  Custom ScrollView subclasses (`modules/paseo-scroll`) skip the pin correction while a finger drags. User scroll-away
  is a 24 px delta (`bottom-anchor-controller.ts:110`).
- **Jump to bottom**: `ScrollToBottomButton` (`view.tsx:390`) is a round chevron-down button that fades in and out over
  200 ms. It shows when not near the bottom, or when the timeline is "detached" (newer pages not loaded). It has **no
  unread / new-messages count**.
- **History paging up**: `history-start-pagination.ts`, `use-history-start-pagination`, with a 32 px loader slot at the
  top. Prepend is settled over several frames (`HISTORY_START_SETTLE_*`), and the container is opacity 0 until the
  first placement (`historyStartPaginationState.visible`).
- Extras: chat-find (in-feed search), a chat-outline rail (jump to prompts, `chat-outline/rail.web.tsx`), and
  `prompt-jump-settle.ts`.

### 4. Behaviour rules

- **Display modes** (setting `chatDisplay`, `hooks/use-settings/storage.ts:291`): `full | collapseToolCalls |
  collapseTurns`, **default `collapseTurns`**.
- **Grouping consecutive tool calls** (`tool-calls/detail-level/grouping.ts`):
  - A *run* is a maximal sequence of groupable items (tool calls, plus **thoughts unless `autoExpandReasoning`**) that
    doesn't cross a turn boundary. `plan` details, the `speak` tool and turn triggers are not grouped.
  - A run of 1 renders as the lone call. A run of 2+ renders as one host row whose **id is the first call's id**, so a
    lone call becomes a group without remounting (`ToolCallRunRow`, `overview/view.tsx:153`: "Keeps a single
    `<ExpandableBadge>` mounted as a lone tool call grows into a multi-call group").
  - The group label is one sentence from `summarizeToolCalls` (`overview/model.ts`): distinct edited files, commands,
    distinct read files, searches, other tools, and paseo actions, joined as "Edited 2 files, ran 3 commands, and read 5
    files" (`overview/label.ts`). Reasoning is not counted; a reasoning-only group says "Thought".
  - `isLoading` = any call in the run is running or any thought is still loading. The row header shows a shimmer
    (`LabelShimmer`).
  - Live grouping (`groupLiveToolCalls`): the trailing run stays unsealed while the turn is active **or** any call
    reports running ("the lifecycle snapshot can still be idle while a new call is already running", `grouping.ts:224`).
  - `ExitPlanMode` and a running `plan_approval` are hidden from the feed while the approval UI owns them
    (`projection.ts:27`).
- **Turn collapse** (`agent-stream/turn-collapse/model.ts:160` `collapseTurns`), the "work folds away" behaviour:
  - A completed turn folds everything between the user message and the **last assistant reply** into one
    `turn_summary` row placed under the user message ("Edited 3 files and ran 2 commands"). The final reply stays
    visible. A reply split into several cards stays whole.
  - It folds only if the turn is closed, its host (user message / trigger) is loaded, and there was work or an earlier
    message before the reply. **The running turn is never folded**: it renders flat and folds when it ends.
  - If the reader had a tool call or group **open** when the turn ended, the turn stays unfolded (`unfoldedHostIds`).
    "They stay as they ran."
  - Compaction and provider-switch markers stay visible inside a folded turn. When a summary is expanded, its rows render
    in an indent rail (`nestedItemIds`), and grouped calls are flattened back into single calls.
  - Unchanged summary rows are reused by identity (`summaryRow` checks `previous`), so a fold doesn't rerender them.
- **Tool call rows** (`components/message.tsx:1977` `ToolCall`, `ExpandableBadge`):
  - **Every tool call is collapsed by default.** A thought is expanded by default only with `autoExpandReasoning`.
  - Desktop: clicking expands inline under the header, `maxDetailHeight = 400`, and the detail scrolls inside (a wheel
    propagation blocker stops the feed scrolling). Phones: clicking opens a **bottom sheet** (`tool-call-sheet.tsx`)
    instead of expanding inline.
  - Details by type (`components/tool-call-details.tsx`): edit → `DiffViewer` with syntax-highlighted lines (from
    `unifiedDiff`, or a line diff of old/new), full-bleed; shell → command plus output, full-bleed; read/write →
    highlighted lines with the start line number; search → content, file list, web results; unknown → input/output JSON
    sections. While running with no detail yet, a loading skeleton shows (`isPendingToolCallDetail`).
  - `plan` detail renders as a `PlanCard` (not collapsible), with an approval outcome.
  - Header: icon per detail type (`utils/tool-call-icon-name.ts`), display name plus summary (file path, command),
    open-file affordance, and status (shimmer while running, error text on failure).
- **Thinking**: a `thought` row (`status loading|ready`) is grouped into the tool run by default, and its label is
  "Thought". With the setting on, it is a standalone, auto-expanded row.
- **Running progress** (`agent-stream/turn-footer.tsx`): a footer row after the live content shows `WorkingIndicator`
  (a synced loader spinner), `LiveElapsed` (a timer from `activeTurnStartedAt`) and an in-flight **Fork** button. When
  the turn completes, the same 24 px-tall footer (`TURN_FOOTER_CONTENT_HEIGHT`) swaps in Copy, duration and metrics
  ("so a turn ending swaps the footer's controls without moving the rows above it").
- **Permission prompts**: they are not rows in the timeline. They render as `PermissionRequestCard`s in the list's
  auxiliary/footer slot at the bottom, after the live head (`view.tsx:135-175`, `1095`), with action buttons. A
  permission event also flushes a streaming thought.
- **Errors**: the `error` timeline item becomes a `notification` row (`Notification` component). Failed tool calls show
  their error text in the row and the detail. `turn_failed` and `turn_canceled` end the turn like a completion.
- **Subagents**: a `sub_agent` detail row is just a **launch marker**. It has no inline detail ("the child's activity
  lives in the sub-agent panel", `utils/tool-call-detail-state.ts:72`). The child opens as its own agent tab
  (`subagents/track.tsx`, `provider-store.ts`). There is no nesting in the feed.
- **Todos**: a `todo_list` row is shown as a `TodoListCard` (`message.tsx:1528`). Task activities (added, started,
  completed) are worked out by diffing snapshots (`deriveTaskActivities`, `types/stream.ts:1651`).
- **Queued messages**: not in the feed. The queue is a host-synced collection rendered in the composer area
  (`composer/queue/track.tsx`, `agent-queue/model.ts`): admission order, `held` state, "Send now"/promote/withdraw, and
  optimistic overlays. A steer sent mid-reply is moved with the reply so the reply stays above it while it streams
  (`applyStreamEvent` resume index, `types/stream.ts:2400`).
- Other markers: compaction (spinner while loading, then a divider), provider switch (from → to model), plugin
  timeline rows that can *replace* a source row (`getAssistantReply` unwraps them).

### 5. Clever / fast bits, and pitfalls

Clever:
- **Head/tail split plus WeakMap caches keyed on array identity**: a token delta changes one small `head` array, and
  every history derivation (ordering, grouping, turn collapse, split windows) is a cache hit.
- **Frame-aligned batch commit** (rAF raced with a 48 ms timeout) followed by a **paced reveal** proportional to the
  backlog. The server's 60 ms lumps read as smooth typing, and copy, selection and geometry use the real text.
- **Sealed markdown head parts** (2000-char chunks, keyed by start offset) with incremental parsing from a boundary, and
  a stabiliser that closes open syntax and makes half-typed links inert.
- **Partial virtualization**: only old history is virtual. The recent window, aligned to a turn, and the live head are
  plain DOM, so streaming never fights a virtualizer's measurements.
- **Stable host ids**: a group takes its first call's id, and a turn summary takes `turn-summary:<hostId>`. Rows never
  remount as they change shape, so hover, shimmer and expanded state survive.
- **"Input evidence" detach rule**: only a real wheel, touch, key or scrollbar input moving upward detaches. Layout
  shifts never do.
- **Stick inside ResizeObserver (pre-paint)**, a MutationObserver for paced text, and on native a **UI-thread end pin**
  through `maintainVisibleContentPosition`.
- **Disclosure hold by trigger edge**: expanding never moves the thing you clicked.
- Collapse respects reader intent: a turn the reader had open doesn't fold under them.
- Normalised `ToolCallDetail` from the server keeps the UI provider-agnostic.

Pitfalls / smells:
- Huge surface: `strategy-web.tsx` 1841, `view.tsx` 2062, `types/stream.ts` 2436, `viewed-timeline-sync.ts` 1462,
  `session-stream-reducers.ts` 2311 lines. The scroll code is a pile of refs and timers (settle frames, max passes,
  `flushSync` inside a ResizeObserver, e2e globals that override thresholds). There are many tests, but it is hard to
  reason about.
- Two completely different scroll engines (web TanStack plus hand-written anchoring, native LegendList plus native
  end pin), and every behaviour is implemented twice.
- The immutable array splice per text delta (`[...slice, updated, ...slice]`) is cheap only because the head is tiny.
  Everything depends on the flush rules staying correct.
- `findContinuedAssistantIndex` and the many user-message reconciliation paths (optimistic, canonical, legacy match)
  are a likely source of duplicate or misordered bubbles.
- No unread count on the jump button. Subagent work is invisible in the parent feed (only a marker).

Takeaways for us: copy the head/tail plus identity caching, a frame-batched commit, a backlog-paced reveal, sealed
markdown blocks, first-id group hosts, the turn fold to the last reply (default on, never folding the running turn or a
turn the reader opened), the input-evidence detach rule and the trigger-edge hold. Avoid splitting into two scroll
engines.

---

## Multica: how the agent feed is built

Clone: `/tmp/feed-research/multica`. Go server + daemon (`server/`), React 19 + TanStack Query + Zustand UI
(`packages/core` = data, `packages/views` = components, shared by `apps/web` (Next) and `apps/desktop` (Electron)).

**What the "feed" is.** Multica is a managed-agents / issue tracker. It has no single Claude-Code-style
transcript. It has **three surfaces built over one event stream** (the `task_message` rows of one run, a "task"):

1. **Chat** (`packages/views/chat/components/chat-message-list.tsx`, 1790 lines): an IM-style list of
   `ChatMessage` bubbles. Each assistant turn shows its run's process **folded into one collapsible line**,
   with the answer under it.
2. **Issue timeline** (`packages/views/issues/components/issue-detail.tsx`, ~5k lines): comments, activity
   rows and **run blocks** (`inline-comment-run.tsx`). A run block is a one-line live status that you can
   expand into its last 12 steps.
3. **Full run log / "transcript" dialog** (`packages/views/common/task-transcript/agent-transcript-dialog.tsx`,
   2237 lines): a virtualized step table (offset | rail | icon | tool | arg summary | duration), a
   Gantt-like two-lane timeline (`run-timeline.tsx`), filter facets, search, a step inspector drawer, and
   **newest-first by default** (persisted sort in `core/agents/stores/transcript-view-store.ts`).

There are **no permission prompts**: agents run headless on the user's daemon. The closest thing is
"agent questions" (`issues/components/agent-question-card.tsx`): a comment with a structured `question` that
members answer with a reply, and that reply starts the next run.

---

### 1. Data model

**Wire event (one row = one event, no parts, no deltas)**: `TaskMessagePayload`
(`packages/core/types/events.ts:378`):
`{task_id, issue_id, chat_session_id?, seq, type: "text"|"thinking"|"tool_use"|"tool_result"|"error",
tool?, call_id?, content?, input?, output?, output_truncated?: boolean|undefined, details_hidden?, created_at}`.
- `seq` is a per-run monotonic int assigned **by the daemon** (`msgSeq.Add(1)`). It is the only ordering and
  dedup key.
- A tool call is **two independent rows** (`tool_use`, then `tool_result`), paired later by `call_id`
  (an opaque UUID that the daemon mints per provider call id: `transcriptCallID`, `server/internal/daemon/daemon.go:~11515`).
- There is no tool state machine on the wire. "Pending" is derived on the client as "a `tool_use` with no paired
  result while the run is live".
- Run status comes separately on `AgentTask.status` (`queued|dispatched|waiting_local_directory|running|deferred|completed|failed|cancelled`)
  through `task:*` events.

**How live output reaches the UI (daemon → server → WS → cache)**:
- The daemon drain loop (`server/internal/daemon/daemon.go:11535-11800`) reads the agent backend's messages.
  - Text and thinking are **accumulated into a "pending frame"** (`appendPending`). Switching type, any tool or
    error event, every flush, or 32 KiB (`taskMessageFrameMaxBytes`) **seals** the frame into one sequenced row.
    So streamed text arrives as **flush-sized chunks** (one row per ~150 ms window), not as token deltas.
  - `tool_use`: input is **redacted on the daemon** (`redact.InputMap`) before upload, and again on the server.
  - `tool_result`: `toolOutputPreview(msg.Output)` (`server/internal/daemon/tool_output_preview.go`) sanitizes the
    output for Postgres and keeps the **longest complete-rune prefix ≤ 8192 bytes**. It returns
    `(preview, truncated)`, and the daemon always sends `OutputTruncated: &bool`.
    - `output_truncated` is deliberately tri-state: `undefined` means an old daemon or row, "unknown, never show
      as complete"; `true` means the bytes were never uploaded and are unrecoverable.
    - The **full output never leaves the machine**. The agent consumed it; the UI only ever sees the 8 KB preview.
  - Batching: a ticker flushes every `taskMessageFlushInterval` (150 ms default). The **first visible event flushes
    at once** (`flushFirstVisible`, `sync.Once`). Each message carries a UUIDv7 idempotency key, failed flushes
    are retried 3× with the same keys, and the run waits for the drain to finish (bounded 10 s + 12 s) before it
    reports a terminal state, so a "completed" run never shows a truncated transcript.
  - **Adaptive cadence**: the server answers each batch with `flush_interval_ms`
    (`server/internal/handler/task_transcript_watch.go:131`). It is fast (150 ms) for chat runs or runs somebody
    is watching (a Redis "watched" flag), and slow (up to 10 s, clamped on the daemon) for issue runs nobody has open.
- Server: it persists `task_message` rows, then emits `task:message` per row. The hub sends an issue run's
  frames **only to clients that subscribed to that task** (`useTaskMessageSubscription`,
  `packages/core/realtime/task-message-subscription.ts`; `server/internal/realtime/hub.go:581`).
  - Chat runs go only to the chat owner.
  - **`tool_details` = per-agent visibility** (`tool_details_visibility: "everyone"|"restricted"`, migration 761).
    For a restricted agent, `sendRestrictedToolMessage` (`server/cmd/server/tool_details_realtime.go`) fans out
    a **stripped copy** (`WithoutToolDetails()`: input, output and content removed, `details_hidden: true`) to
    the workspace and the **full copy** to allowed readers. Both copies have the same seq, and the client keeps
    the full one.
- Client store = **TanStack Query cache only**, key `["task-messages", taskId]` (`chatKeys.taskMessages`).
  There is no Zustand mirror, removed after a duplicate-render race (`core/realtime/use-realtime-sync.ts:2080`).
  - WS handler (`use-realtime-sync.ts:2142`): drop frames unless a timeline for that task is already "held" (an
    observer exists). **Leading-edge write, then coalesce per 100 ms** (`TASK_MESSAGE_FLUSH_MS`) into one
    `setQueryData` per task.
  - `mergeTaskMessagesBySeq` (`core/chat/queries.ts:428`): a `Map` by seq. Existing rows win, except that a full
    copy replaces a `details_hidden` one. It **returns the same array reference when nothing is new**, so
    observers don't re-render.
  - The REST backfill (`GET .../messages`, an eventually consistent read replica) is merged through
    `unionTaskMessagesBySeq` wired as the query's `structuralSharing`, so a fetch can't drop a seq that WS
    delivered while the fetch was in flight. `staleTime: Infinity`. On WS (re)subscribe confirmation they
    refetch, because frames sent before the subscribe were not delivered.
- Derivation pipeline (all pure, memoized on cache array identity):
  - `buildTimeline(msgs)` (`task-transcript/build-timeline.ts`): sorts by seq and **coalesces adjacent same-type
    text/thinking rows** back into one item ("split only by daemon flush timing"). Client-side
    `redactSecrets` is the expensive part (~20 ms for 3000 msgs), so a **WeakMap keyed on the first message
    object of each run, validated by member identity**, reuses built items. Only the growing tail run is rebuilt.
  - `buildSteps(items)` (`build-steps.ts`): folds `tool_use` and `tool_result` into one `TraceCallStep
    {call?, result?, startedAt, endedAt, durationMs}`. It pairs by `id:<call_id>`; for legacy rows without ids
    it falls back to a **separate** FIFO keyed by tool name, and never mixes the two.
    - An orphan result becomes its own step, so no output is dropped.
    - "A 75-call run rendered 150 rows" was the motivation.
  - `groupSteps(steps)`: consecutive same-tool calls collapse into a group row (see §4).
  - Chat does NOT use `buildSteps`. It renders the coalesced `TimelineItem[]` directly, with use and result as
    separate rows.

**Chat model**: `ChatMessage` (`core/types/chat.ts`) is a persisted bubble: `{role, content, task_id,
failure_reason?, elapsed_ms?, message_kind: message|no_response|wakeup|onboarding_*, quick_actions?}`.
- The assistant `ChatMessage` is **written only at task completion** (CompleteTask/FailTask). Until then the turn
  exists only as a pending task plus its task-messages.
- `content` of the persisted message is the authoritative "answer". The timeline is process.

### 2. Rendering

- React 19, Tailwind, `motion/react` for enter and exit. **react-virtuoso 4.18** everywhere:
  - chat list
  - transcript dialog
  - issue timeline (`issue-detail.tsx`: `TIMELINE_OVERSCAN 800/800`, `heightEstimates` from a content-based
    estimator `issues/utils/timeline-height-estimates.ts` that computes px from line, code, table and heading
    counts against column width; tuned to ±10%)
  - inbox and lists
- `VirtuosoSeed` (`common/virtuoso-seed.tsx`) renders the first ≤30 rows non-virtualized with a trailing spacer
  while `customScrollParent` is still null. This avoids an empty first frame.
- Long issue threads are one Virtuoso item, so **inner thread rows virtualize themselves**
  (`virtual-thread-row.tsx`) past 30 rows or 12k chars, with a placeholder of 320 px.
  `keep-thread-rows-anchored.ts` measures and corrects scroll after the inner rows mount.
- **Chat row identity trick** (`chat-message-list.tsx:167`): the live run and its later persisted assistant
  message share one key `task:<taskId>`, so live → settled is a **prop change, not a remount**. Mermaid diagrams
  and HTML iframes stay mounted. Header and Footer components are module-scope constants, with data passed via
  Virtuoso `context`. Inline components remounted the whole live timeline on every `task:message`, which froze
  the UI for seconds (MUL-3960).
- `AssistantMessage` reads the same `taskMessagesOptions(taskId)` cache entry that the realtime layer seeded, so
  there is **no refetch at handoff**.
- **Markdown**: one renderer, `RichContent` (`views/rich-content/rich-content.tsx`): `react-markdown` + remark-gfm,
  math, breaks, cjk + rehype-raw, sanitize, katex, hljs highlight. It is `memo`ized.
  - `phase: "streaming" | "settled"`. Settled uses `cachedRenderMarkdown` (a render cache keyed by content). Streaming
    **re-parses the whole string each update**: no block-level memoization, no last-block-only parsing.
  - The memoized element subtree stops sibling-stream re-renders from rewriting hljs `innerHTML`, which used to
    break text selection (MUL-3621).
  - `streaming-fence.ts`: a real mdast parse decides which fences are **closed**. Only closed fences upgrade to
    Mermaid or HTML-iframe blocks, so no half-typed diagram throws on every chunk.
  - Content over 200k chars renders as plain text (`markdown-limit.ts`): the gfm autolink-literal extension is
    superlinear, and they patched it too (`patches/micromark-extension-gfm-autolink-literal@2.1.0.patch`).
- Re-render containment: there are only ~10 cache writes per second per task, because the client coalesces to
  100 ms and the daemon to 150 ms. Unchanged arrays keep their reference. The WeakMap reuses timeline items.
  - `RunActivitySummary` updates one text node in place: "replacing it invalidates ancestor `:has()` styles across
    the entire issue page" (`inline-comment-run.tsx`, end).
- Transcript dialog rows fade in **only for rows that arrived live while open** (`enteringKeys` diffed against
  `knownRowsRef`). Historical rows mounted by Virtuoso scrolling never animate.
- Tool rows are plain `<pre>` with `max-h-32/40 overflow-auto` (chat). Transcript bodies go through
  `StepBody` (`agent-transcript-dialog.tsx:2168`), which picks a surface by `traceEventDetail(item)`
  (`trace-event-presenter.ts:550`):
  - `diff` (computed client-side from Edit `old_string`/`new_string` via `diffTraceLines` + `collapseDiffContext`
    with gap markers)
  - `patch` (Codex `changes` / unified diff parsed)
  - `file` (Write)
  - `command`
  - base64 image results rendered as `<img>`
  - otherwise a highlighted text box, with language from the file path
  - Tool input is clipped at 8000 chars for display. Results are not clipped again (already 8 KB).
  - A note "output truncated at source" sits **at the end of the output**, not as a header badge.

### 3. Scroll

- **Shared live-end latch** `createLiveEndFollow()` (`task-transcript/transcript-follow.ts`) is a pure, unit-tested
  state machine used by both the chat list (bottom-anchored) and the transcript dialog (newest-first, live end
  = scrollTop 0). Rules (header comment, lines 1-35):
  - Input (wheel, touch, keys) only opens a **claim for the current frame**. Only the scroller's own scroll event
    confirms it as reader motion. Unused claims are dropped after rAF, so wheel events from nested
    `overflow-auto` code blocks never release the follow.
  - Confirmed away-displacement **accumulates** until the reader returns, so repeated small scrolls against a
    fast stream eventually win.
  - Release threshold = `FOLLOW_EDGE_THRESHOLD = 120` px, also passed as Virtuoso `atBottomThreshold` so both
    judges agree.
  - While following, any displacement not attributed to the reader is pinned straight back, except during an
    active touch or mouse-held text selection.
  - Returning within the edge zone re-engages.
- Chat wiring (`chat/components/stick-to-bottom.ts` + list props):
  - `followOutput={(atBottom) => !isFetchingOlder && atBottom && isFollowing() ? "auto" : false}`: it is
    **instant, not smooth**, because an in-flight smooth scroll reads as "not at bottom" and drops the follow (#6697).
  - Virtuoso's `followOutput` only fires on count change, and a streaming reply is one growing row, so
    `totalListHeightChanged → onContentHeightChanged` re-pins via `scrollToIndex({index:"LAST", align:"end"})`.
    It is **never** a raw `scrollTop` write, because `scrollHeight` is an estimate over unmeasured rows.
  - `initialTopMostItemIndex={{index:"LAST", align:"end"}}`, `increaseViewportBy {top:400,bottom:600}`, and
    `startReached` loads older pages (`firstItemIndex` for prepends).
  - Reveal gating: the list stays hidden until the newest row (marked `data-chat-live-end`) is **measured** at
    the fold and stays still for a settle window (`isShowingLiveEndRow`). This avoids a session switch that
    lands mid-list.
- **Jump to latest** (`jump-to-live-end.tsx`): shown when more than 1 screen from the live end, hidden again
  within 0.5 screen (hysteresis). `hasNewReply` changes the label when the agent replied while the reader was away.
  The jump re-aims at the last row for up to 30 frames while Virtuoso measures.
- Transcript dialog (newest-first): live rows are **prepends**. Virtuoso `firstItemIndex = 1_000_000 - rows.length`
  anchors the viewport across prepends. A `listEpoch` key (task:sort:filters:query) remounts the list when it
  can shrink, because firstItemIndex must never increase.
  - While following, a layout effect `scrollToIndex(0)` runs on each count change, and the scroll handler pins
    `scrollTop = 0`.
  - Clicking a timeline segment calls `followCtl.disengage()`, then a smooth `scrollToIndex` centered.
- Issue timeline: deep-link landing holds overscan back (`LANDING_OVERSCAN_HOLD_MAX_MS`), height estimates put
  the jump near the target, and anchoring is corrected by measuring.

### 4. Behaviour rules (when to show what)

**Chat turn layout** (`TimelineView`, `chat-message-list.tsx:1347`; `splitTimeline` in `chat/lib/copy-text.ts`):
- The items split into `preface` (text before the first non-text item), `middle` (first non-text through last
  non-text, which may sandwich text) and `final` (trailing text).
- **Streaming**:
  - The preface renders as prose.
  - The middle goes into **one `OuterProcessFold`, collapsed by default**.
  - The final streams as the answer.
  - While a tool runs and there is no final text yet, `liftLatestNarration` **pulls the latest non-blank
    narration out of the fold** and renders it below as prose ("that is the line the user needs to act on").
- Fold header while streaming: a chevron, up to 3 overlapping kind badges (thinking, terminal, search, file, tool),
  "N steps", then the **latest step's label and one-line arg summary** (skipping tool_results and text). This is
  the "current step" line.
- **On settle**: an effect closes the fold (`wasStreaming && !isStreaming → setOpen(false)`). It has to be
  explicit because the row no longer remounts.
  - Preface and middle both go into the fold, and the answer is replaced by the persisted `message.content`
    (authoritative).
  - Net effect: **the work folds away into one line and the final answer stays**.
- Inside the fold, each item has its own collapsible row, all closed by default:
  - `ToolCallRow`: tool and arg summary; expands to the command or JSON input.
  - `ToolResultRow`: "Result: " plus the first 120 chars; expands to a `<pre>` max 4000 chars.
  - `ThinkingRow`: italic, brain icon, first 150 chars; expands to the full text.
  - `ErrorRow`: always shown in red.
  - Intermediate text renders as muted small markdown (`MiddleTextRow`).
- Running indicator: a **`TaskStatusPill` in the list Footer** (`task-status-pill.tsx`), not in the row.
  - `pickStageKeys` is a pure priority ladder: deferred → "retrying"; queued or dispatched + offline →
    "offline"; unstable → "reconnecting"; waiting_local_directory (with the named blocking task); queued;
    "starting up".
  - While running, the latest non-error, non-result message decides the label: thinking → "Thinking", text →
    "Typing", tool_use → tool slug map (bash → "Running command", read/glob → "Reading files", grep →
    "Searching code", edit/write → "Making edits", web_search → …).
  - An elapsed timer `· 12s` is anchored on server `created_at`. The pill animates in and out with motion.
- Finished: "Replied in 38s" / "Failed after 12s" (`ElapsedCaption`, from `elapsed_ms`).
  - `FailureBubble` is a destructive bubble with a human reason label for `failure_reason`, the raw error in a
    collapsible, and the same timeline, so you see where it broke.
  - `no_response` keeps the timeline and shows a "no text reply" notice.
- Quick-action chips (≤3 server-validated follow-ups) appear under the latest reply, with a skeleton while
  pending (a client-only marker with an absolute deadline that survives remounts).
- **Queued messages** (`chat-queue.tsx`): rows above the composer for queued turns, each with "send now"
  (steer), edit, remove and clear.
  - Sending while a run is active can be **steered** into the running turn (`SendChatMessageResponse.steered`).
  - Delivered steers show inline in run logs as `SteerRow` / `InlineSteer` (`transcript-steers.ts`).

**Issue run block** (`inline-comment-run.tsx`):
- Collapsed it is one line: a spinner (running or dispatched), pause (waiting for a directory) or clock (queued),
  then the agent name, then a **live activity summary**:
  - The current pending call's arg summary, else the latest step: text first line, thinking preview, or "Error".
  - Queued and dispatched states have their own wording.
  - Elapsed ticks every 1 s.
  - Stop button and a "full log" icon.
- The transcript is fetched only when running, expanded or the log is open; historical collapsed runs never fetch.
- Expanded shows the **last 12 grouped rows**, with "Show N earlier" adding 12 more. Each row is a `<details>`
  (spinner while pending) that expands to `StepBody` for call and result.
- Folding at the timeline level:
  - Repeated "quiet runs" (completed, no reply, no output, e.g. scheduled checks) fold together (`isQuietRun`).
  - Consecutive same-actor activities collapse into an activity-group row.
  - Resolved comment threads collapse to a bar.
  - The platform's failure comment for a run is replaced by the run block itself (no duplicate wording).

**Grouping rule** (`build-steps.ts:58-198`): **≥3 consecutive calls to the same tool** fold into
`TraceGroupRow` ("Read · 5 steps", expandable, with span duration computed only when every member has ended).
**Shell calls never fold**: "keyed on input carrying a `command` string rather than a tool-name allowlist":
```ts
export const MIN_GROUP_SIZE = 3; // two reads are two lines worth reading, five are one act
function isShellCall(step) { return typeof step.call?.input?.command === "string"; }
// groupSteps: run.push(step) while step.kind==="call" && !isShellCall(step) && same tool as run[0]
```

**Transcript dialog** (the full log):
- A header with run facts (agent, runtime, provider, workdir and branch copy, tokens), a run-outcome row, and a
  trigger row.
- A two-lane timeline: the model lane is the complement of the tool lane.
  - Segments get a minimum width of 3 px; colour encodes state (error > report > thinking), never tool kind.
  - A per-kind time split (command, write, read, other) sits in the tooltip.
  - Click to seek.
- Facet filters by tool or kind, persisted. In-run search clips outputs to 4 KB.
- Rows show an offset like `+01:23`, a duration (pending shows live), and click opens a side inspector drawer.
- Live elapsed timer. Admins can purge the log for finished runs.

**Subagents / todo lists**: **no special handling**. `Task`/`Agent` is just another tool label
(`trace-event-presenter.ts:29-61`), there is no nesting, and TodoWrite and plan tools render as generic tool rows.

**Thinking**: shown as collapsed one-line previews (chat), or as a "Thinking" step with its first line (transcript).
It is never expanded by default.

**Errors**: `error` rows are red everywhere. Retries are task-level: the `deferred` status shows "retrying",
the same task keeps its earlier stream, and a retry button sits on the failed run block.

### 5. Clever bits / pitfalls

Clever:
- The daemon **seals text into frames** instead of streaming deltas. The wire and DB hold immutable rows keyed by
  seq, the client re-coalesces adjacent text by type, and object identity is a proof of immutability, which
  enables cheap memoization (the WeakMap).
- **The server tells the daemon how fast to report**, based on whether anyone is watching. Unwatched issue runs
  cost about 1 request per 10 s. The first visible event always flushes immediately.
- **Truncation is honest and tri-state** (`output_truncated` undefined/true/false). Display clipping is kept
  separate from source loss.
- Per-reader tool-detail redaction sends two frames with the same seq, and the client merge prefers the full one.
  Secrets are redacted on the daemon, the server and the client.
- A stable row key across live → persisted keeps rich blocks mounted, with an explicit fold-close on settle.
- The **"lift latest narration"** rule: while tools run, the agent's last sentence floats out of the collapsed fold.
- The shared, pure, unit-tested follow latch (input claims confirmed by the scroller's own scroll, accumulated
  displacement, never fighting selection or touch) works for both bottom-anchored and newest-first lists.
- Content-based Virtuoso height estimates plus a seeded first frame plus inner-thread virtualization.

Pitfalls and smells:
- Enormous components: `agent-transcript-dialog.tsx` 2237 lines, `chat-message-list.tsx` 1790, `issue-detail.tsx`
  about 5k, `daemon.go` over 11k lines. The comments are mostly incident write-ups (MUL-xxxx), which tells you
  how many regressions this area had.
  - The scroll code alone is about 650 lines plus about 1000 lines of autoscroll tests.
- Three different renderings of the same run:
  - chat: raw items, use and result as separate rows
  - issue inline: grouped steps, `<details>`
  - dialog: grouped steps in Virtuoso, with an inspector
  - Grouping, summaries and clip limits differ per surface (chat result preview 120/4000 chars, thinking 150,
    transcript 8000).
- Streaming markdown re-parses the whole answer every 100 ms. It is acceptable only because updates are
  coalesced. There is no block memoization.
- The tool output the UI sees is capped at 8 KB on the daemon with no way to fetch more.
- The persisted chat answer replaces the streamed trailing text at settle. If they differ, the text visibly swaps.
- No subagent nesting, no todo or plan rendering, no inline approval UI: the headless model sidesteps them.

---

## Zed agent panel (crates/acp_thread + crates/agent_ui), Rust/GPUI

### Data model
- `AcpThread` (crates/acp_thread/src/acp_thread.rs) holds `entries: Vec<AgentThreadEntry>`; enum (l.608): `UserMessage | AssistantMessage | SessionMessage | ToolCall | Elicitation | ContextCompaction`. Flat list; a "turn" is implicit (entries between two UserMessages). `entry_is_finalized_turn_end` (thread_view.rs ~8464) derives it: an AssistantMessage is the turn end if no AssistantMessage/ToolCall follows before the next UserMessage.
- `AssistantMessage { chunks: Vec<AssistantMessageChunk>, indented, is_subagent_output }`; chunk = `Message{block}` | `Thought{block}` with `block: MessageContent` (Markdown entity + `MessageContentVersion` counter bumped on each append, l.2279).
- Consecutive assistant text/thought deltas merge into the LAST entry if it is an AssistantMessage with the same indent; a new chunk is pushed when kind flips thought↔message (push_assistant_content_block_with_message_id, l.6026).
- `ToolCall` (l.1254): id, label (Markdown), kind (`ToolKind`: Read/Edit/Execute/Think/Fetch/…), `structured_content: Vec<ToolCallContent>` (`ContentBlock | Diff(Entity<Diff>) | Terminal(Entity<Terminal>) | SessionReference`), raw_input/raw_output, `locations` (file+line → "follow agent"), authorization id, subagent_session_info.
- Tool status state machine `ToolCallStatus` (l.2126): `Pending → WaitingForConfirmation → InProgress ⇄ Paused → Completed | Failed | Rejected | Canceled`. `upsert_tool_call` (l.6680) inserts-or-updates by id; `update_tool_call` patches fields (title/status/content) in place.
- Diffs and terminals are live entities (a real Buffer diff, a real terminal emulator) inside the tool call — updated by `ToolCallUpdate::UpdateDiff/UpdateTerminal`, not re-sent.
- Plan (todo list) is NOT an entry: `thread.plan()` is a single replaceable object rendered above the composer.
- Events: `AcpThreadEvent::NewEntry | EntryUpdated(usize) | EntriesRemoved(Range)` (l.4093) — the view only remeasures/re-renders the touched index.

### Streaming
- Text deltas are buffered for smooth reveal (l.6036–6047, 6187): `append_deferred_text` stores the bytes, then a 16 ms timer task reveals `pending_bytes / 200 * 16` bytes per tick, i.e. any backlog drains in ~200 ms regardless of how bursty the network is. Any non-text chunk (tool call) first `flush_streaming_text` so ordering stays right.
```rust
buffer.bytes_to_reveal_per_tick = (buffer.cursor.pending_bytes as f32
    / StreamingTextBuffer::REVEAL_TARGET   // 200.0 ms
    * StreamingTextBuffer::TASK_UPDATE_MS as f32)  // 16 ms
    .ceil() as usize;
```
- Markdown: own `markdown` crate entity per chunk (`Markdown::new_deferred`) parses incrementally on a background executor; the element re-lays-out only that entity.

### Rendering / virtualization
- GPUI `list()` + `ListState::new(0, ListAlignment::Top, px(2048.0))` (conversation_view.rs:1718): variable-height virtual list, items measured lazily on render and kept in a SumTree of heights; 2048 px overdraw. `remeasure_items(ix..ix+1)` after an expand/collapse toggle. One row per entry; render closure `render_entry(index)`.
- The "generating" spinner row is a virtual extra item past the last entry (`generating_indicator_in_list`).
- Per-entry view state lives outside the data (`EntryViewState`, entry_view_state.rs): expanded tool-call ids, expanded thinking keys `(entry_ix, chunk_ix)`, user-toggled sets, editors for diffs, terminal views.

### Scroll
- `list_state.set_follow_mode(FollowMode::Tail)`: the list follows the tail while it's at the bottom; scrolling up pauses it; reaching the end resumes. `scroll_to_end()` on send.
- Anchoring rule: expanding an element (e.g. compaction summary) while following → `pause_following_tail()` first so the user reads it from the top instead of being yanked to its end (thread_view.rs ~5506).
- Separate "Follow agent" crosshair toggle (render_follow_toggle) = the EDITOR follows the agent's file locations, not the transcript.

### Behaviour rules
- Tool card layout: `use_card_layout = needs_confirmation || is_edit || is_terminal_tool`; everything else is a one-line label row (icon + markdown label), collapsed by default, chevron expands raw input/output. Content forced visible while an authorization is pending (`is_tool_call_content_visible`).
- Edits: inline diff editor (real multibuffer with syntax highlighting) inside the card. Plus an aggregate "Edits" summary in the activity bar above the composer: changed buffers with +/-, Keep/Reject all, per-file review.
- Terminal tool: embedded live terminal view in a card, header with command (copy button), cwd, elapsed time, truncation tooltip ("Output is X long, only Y was sent back to the agent"). Collapsed/expanded per id.
- Thinking: setting `thinking_display = Auto | Preview | AlwaysExpanded | AlwaysCollapsed`. Auto: the block currently streaming auto-expands and auto-scrolls internally; when the next non-thought chunk arrives it auto-collapses unless the user toggled it (entry_view_state.rs:150–190). Preview: auto-expanded but height-constrained (shows the tail).
- Running indicator: a row at the end: spinner + "Awaiting Confirmation" (sand spinner) when blocked on permission; hidden if a terminal tool is running (its own card shows progress); elapsed stopwatch only after 30 s (`STOPWATCH_THRESHOLD`) and token count only > 250 (conversation_view.rs:105).
- Permissions: inline in the tool card (buttons Allow once / Always for this tool / pattern dropdown / Reject) AND mirrored in the "activity bar" above the composer (`render_main_agent_awaiting_permission`, also aggregates subagents awaiting permission) so it's never scrolled off.
- Activity bar above composer (render_activity_bar l.4238): permission prompt, plan summary (collapsible, "N of M"), edited files, queued messages. Sticky state lives here, not in the transcript.
- Subagents: a `SubagentCard` inside the parent's tool call; expanded content shows a preview of the last 8 entries (`MAX_PREVIEW_ENTRIES`) with a gradient fade overlay; click opens the full child thread. `indented` / `is_subagent_output` flags render child output indented.
- Errors: callouts at the bottom (refusal, auth, payment, prompt too large, model unavailable) + `render_thread_retry_status_callout` for automatic retries ("Retrying in Ns, attempt k/n").
- Turn end: thread controls (feedback thumbs, copy, token usage) after the finalized turn-end assistant message.

---

## Cline (apps/vscode/webview-ui, React + react-virtuoso, VS Code webview)
Paths relative to apps/vscode/webview-ui/src/components/chat/.

### Data model
- Flat `ClineMessage[]` (`type: "ask"|"say"`, `ask`/`say` subtype, `text` often JSON (tool payload `ClineSayTool`), `partial: boolean`, `ts` = identity). Tools, reasoning, api_req_started (with cost/cancelReason inside JSON), command_output, completion_result are all separate messages. No turn object; no explicit tool status enum: status is inferred (`partial`, `ask` pending = needs approval, `commandCompleted`, api_req `cost` present = finished).
- Streaming: whole-message replacement keyed by `ts`. Partial messages arrive on a separate stream from full state snapshots; `chat-view/messageReducer.ts` is a *convergent replica* reducer: `ts` identity, `seq` freshness per ts, `epoch` fence per conversation, `stateVersion` for snapshots, so any arrival order/duplication converges. Property-tested pure function. Good idea for any two-channel (delta + snapshot) transport.
- Display pipeline (chat-view/utils/messageUtils.ts): `messages → combineApiRequests/combineCommandSequences → filterVisibleMessages (l.116) → groupMessages (browser sessions) → groupLowStakesTools (l.532)` re-run on every change (useMemo), O(n) over the whole transcript per update.

### Rendering
- react-virtuoso `<Virtuoso data={groupedMessages} itemContent=…>` (chat-view/components/layout/MessagesArea.tsx ~240). Heights measured by Virtuoso's ResizeObserver. `increaseViewportBy={{top: 3000, bottom: MAX_SAFE_INTEGER}}` — a hack that keeps the last rows always rendered for a perfect scroll-to-bottom, and 3000 px above to avoid jumps when collapsing. `key={task.ts}` remounts per task; `initialTopMostItemIndex=last`.
- `ChatRow = memo(..., deepEqual)` (ChatRow.tsx:103) — rows only re-render when their message deep-changes; the streaming row re-renders per partial.
- Markdown: react-markdown + remark-gfm, whole message re-parsed per partial update (no block memo).
- Empty-list fast path: paints the "waiting" row absolutely before Virtuoso's first measure, identical markup so no jump (MessagesArea.tsx ~210).

### Scroll (chat-view/hooks/useScrollBehavior.ts)
- `disableAutoScrollRef` flag. Set true on: wheel with deltaY<0 inside the list, ArrowUp/PageUp/Home keys, user-expanding a row, scroll-to-message. Cleared by Virtuoso `atBottomStateChange(true)` (threshold 10 px) or End key.
- On new grouped message: smooth scroll + two "auto" re-scrolls at 40 ms and 70 ms to catch late layout (smell). Row height changes of the LAST row → debounced (500 ms) re-pin.
- Expand never scrolls; collapse re-pins only if already at bottom. `overflowAnchor: none`.
- Sticky user message: the most recent user message scrolled above the viewport pins to the top as a header (click → scroll to it). Detection walks `[data-message-ts]` DOM nodes on scroll.
- Scroll-to-bottom button in ChatView when !isAtBottom.

### Behaviour rules
- Hidden: api_req_finished, deleted_api_reqs, checkpoint_created, mcp_server_request_started, empty text, api_req_started unless it carries an error/cancel (filterVisibleMessages).
- Grouping: LOW_STAKES_TOOLS = readFile, listFiles*, listCodeDefinitionNames, searchFiles. Consecutive low-stakes tools (and the api_req/reasoning between them) collapse into one ToolGroup row with summary "Cline read 3 files, 2 folders, performed 1 search:" and a list of paths (ToolGroupRenderer.tsx:358). Text breaks a group (post-tool summaries stay visible). Reasoning before a group stays as its own row. A low-stakes tool still awaiting approval and last → shown as the full old tool block.
- Active group item shows activity text: "Reading src/x.ts (lines 10-40)...", "Searching "foo" in src/...".
- Edits: `DiffEditRow` inline (collapsed accordion with path; diff shown on expand); `CodeAccordian` for file contents/command output.
- Thinking: `ThinkingRow` — while streaming shows a scrolled-to-bottom constrained box; collapsed after; title "Thinking"; separate `useThinkingLoaderRow` shows a shimmer "Thinking..." before any content.
- Completion result: auto-expands when it is the last row and auto-collapses once it's no longer last (ChatRow.tsx:183–208).
- Running: `RequestStartRow` per API request (spinner while no cost; then cost). Command output streams live in a CommandOutputRow with cancel button.
- Approvals: asks are the last message; buttons (Approve/Reject, labels from shared/buttonConfig.ts) live in the ActionButtons bar above the composer, not in the row. Auto-approve bar.
- Errors: ErrorRow for api_req_failed (retry button in action bar), credit/spend-limit special rows.
- Subagents: SubagentStatusRow (status list of subagents), `use_subagents` ask hidden once subagent rows exist.

### Pitfalls seen
- Whole-transcript recompute pipeline per partial; JSON.parse of `text` in hot filters; setTimeout(40/70/500) re-scroll chains; DOM querySelector scans on every scroll; status inferred from many message kinds.

---

## Claude Code TUI (closed source; behaviour from public docs + observed use, not source)
- Renderer: React + Ink in the terminal. Finished items go to Ink `<Static>` (written once into the terminal scrollback, never re-rendered); only the live tail (current message, spinner, prompts, todo list) re-renders. So "virtualization" is the terminal's own scrollback, and per-token cost is bounded by the live region.
- Item shapes: `⏺ Tool(arg)` header line, then a `⎿` result line with a ONE-LINE summary ("Read 120 lines", "Found 4 files", "Updated src/a.ts with 3 additions and 1 removal") + "(ctrl+o to expand)". Edits show an inline coloured diff snippet. Bash shows first few output lines then "… +N lines". Consecutive reads/searches are merged into one line ("Read 3 files", "Searched for 2 patterns") in recent versions.
- Thinking: hidden in the main view (a "✻ Thinking…" line); full text in transcript mode (ctrl+o) which shows everything expanded (detailed view).
- Running turn: one spinner line with a whimsical verb, elapsed seconds, token count ↓, and "esc to interrupt"; the TodoWrite list renders under it with ☐/☒ and the current item highlighted. Background tasks/shells listed in the footer.
- Permissions: a modal-ish prompt at the bottom (replaces the input box) with numbered options (Yes / Yes, and don't ask again for X / No, tell Claude what to do differently); the tool header is shown above it with the diff for edits.
- Subagents (Task tool): a nested block under the Task call showing the subagent's description and its last few tool uses live ("+N more tool uses"), collapsing to a summary line (tool uses · tokens · time) when done.
- Errors: red `⎿ Error: …` line under the tool; API retries shown as a dim "Retrying in Ns… (attempt k/10)" line.
- Queued messages: typed while running are shown dim below and injected at the next tool boundary.
