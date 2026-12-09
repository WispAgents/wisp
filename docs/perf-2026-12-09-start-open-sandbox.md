# Performance: starting a task, opening a task, starting in a sandbox (2026-12-09)

Measured on the owner's Mac against real data: `~/.wisp/wisp.db` and `~/.claude/projects/*.jsonl`, both read-only.
Task opening was measured in a scratch home seeded with one real task (27 turns, 8,879 events, 84 subagents), with
the harness binaries disabled.

## 1. Starting a new task

### What a start costs today (871 Claude task starts, last 14 days)

| phase | p50 | p90 | what it is |
|---|---|---|---|
| press → turn started | 0 s (worktree tasks 1.6 s) | 0 s (worktree tasks 5.3 s) | worktree made and set up |
| spawn → Claude queued the prompt | 0.4 s | 1.1 s | CLI boot, SessionStart hooks |
| queued → Claude starts working | 1.4 s | 13.7 s | MCP servers connecting |
| … in a repo with `.wisp/` history | **30.0 s** | **30.1 s** | **bug, fixed in #1451** |
| working → first output | 2.8 s | 4.1 s | the model (not ours) |

**296 of 871 starts (34 %) lost 30 s** to the `wisp-history` MCP server. It sent the run's agent token to
`/api/health`, got a 403 back, decided wisp was down and polled for 15 s twice. That covers every task and subagent
in this repo; subagents had a p50 of 31.9 s to their first event. **Fixed in PR #1451**: `wisp mcp --repo` with a
run's env now answers `initialize` + `tools/list` in 0.02 s, down from 30.3 s.

### Built: the worktree made while you type (ADR-0198, owner's pick "A2")

The owner picked A2: warm after about 1.5 s of typing. The worktree part is built (this PR): with
`worktrees.makeAhead` on (Settings → General, off by default), New task asks for its project's worktree after 1.5 s of
typing. The server makes one spare per folder, and Send's `worktrees.create` takes it, renaming only its branch. That
removes the 1.6 s p50 / 5.3 s p90 for tasks in their own worktree. The process part (below) is left for a later ADR.
It needs the task's identity (agent token, MCP config, session id) before the task exists. Once #1451 landed, it
saves 0.4 s p50 / 1.1 s p90 of CLI boot plus the remaining MCP connect.

### Proposal A (as first written): warm start (the agent is already up when you press Enter)

ADR-0183 already parks a Claude process between turns, with `--input-format stream-json`, and writes the next prompt
to its stdin. A warm start uses that same mechanism for a task that doesn't exist yet:

1. While you type in New task (debounced, at most one draft at a time), the composer gives the task id it will
   create, and the server runs `runtime.prewarm {id, agent, model, effort, mode, project, worktree}`.
2. The server makes the worktree for that id (the step that is 1.6 s p50 and 5.3 s p90 today). It builds the first
   turn's run as `create` would, spawns the CLI and parks it under the id.
3. On Enter, `create` with that id takes the worktree. `spawn_run` finds the parked process, and
   `harness::same_process` decides: same run, so the prompt goes to its stdin; anything different (you changed the
   model, the folder or the mode), so it is let go and spawned as today. The fallback is the existing one, so a
   wrong guess costs nothing but the warm process.
4. A draft cleared, or idle for 2 min, or a send to another project lets the warm process and worktree go
   (the worktree is removed only if nothing was written in it).

Expected saving: everything before the model, about **3.4 s at p50 and about 20 s at p90** per new task (the MCP
connect tail included). Cost: one parked CLI (Claude Code takes 200–400 MB) and one worktree per open draft.
Behind `runtime.warmStart`, off by default (D-0023). Claude first, as ADR-0183's other harnesses come.

Open choices for the owner:
- **A1**: also pre-make the worktree (most of the p90 win, but an abandoned draft makes and removes a worktree), or
  warm only the process for tasks without a new worktree.
- **A2**: when to warm: on the first keystroke (the most saved time), or after ~1.5 s of typing / on focus with
  text (fewer wasted warms).

## 2. Opening a task (done: PR #1452)

The server was never slow: the `session:<id>` snapshot (2.7 MB, 3,517 event rows) is answered in 75–125 ms. The
client built the latest 8 turns' full transcripts in one frame (up to 3,785 nodes for a single turn), plus a closed
Delegate popover that held 3,314 nodes for 84 delegates.

| 4× CPU, warm open, 5 runs | main | PR #1452 |
|---|---|---|
| click → drawn | 528–612 ms | **140–309 ms** |
| biggest frozen frame | 398–472 ms | **54–87 ms** |
| DOM nodes, first frame | 15,884 | **1,116** |
| cold first open | 1,252 ms | **748 ms** |

Left for later: the snapshot's IndexedDB save (~40 ms at 4×, already debounced and chunked), and the one forced
layout of the whole page (scales with nodes; `content-visibility: auto` on turns cut only 594 → 447 ms, so it wasn't
worth it on its own).

## 3. Starting a task in a sandbox (done: PR #1453, ADR-0197)

Today it runs strictly in order: make → wait for boot (~25 s cold) → `git bundle --all` → upload → clone → start.

| this repo | today | proposed |
|---|---|---|
| pack | **51.5 s**, `--all` (5,721 refs) | 0.03 s: only commits not on origin (4.8 KB for a task branch) |
| upload | **258 MB**: over the 256 MB cap, so **refused** | KB |
| in the sandbox | `git clone` of the bundle | `git clone --filter=blob:none <origin>` (1.35 s here) + checkout (7.6 s on home internet; faster in the DC) + fetch of the thin bundle (0.02 s) |

### Proposal B: seed from origin, carry only what's local

1. `machines.send` packs `HEAD` + its branch **`--not --remotes=<origin>`** (the commits origin doesn't have)
   and the uncommitted patch, as today.
2. `sandbox.seed` clones the origin (partial clone) and fetches the thin bundle into it. If the origin can't be
   cloned (a private repo with no credentials in the sandbox, or no origin), the seed says so and the host sends the
   full bundle of `HEAD` + its branch. That is not `--all`: 205 MB instead of 258 MB here, under the cap.
3. Packing starts while the sandbox boots, not after. The full pack (the fallback) and the thin one are both
   local, so they overlap the ~25 s boot.

This changes ADR-0047 §3 (`--all`), so it needs a new ADR. It also needs the sandbox's own wisp (the grid image)
updated. Until then, an old sandbox refuses the thin seed and the host falls back to the full bundle, so mixed
versions keep working.
