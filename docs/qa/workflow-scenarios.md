# Agentic-workflow scenarios (QA, 2026-12-01)

Run on a scratch wisp (`target/debug/wisp` at commit 512a88c4, port 4970, `HOME=/tmp/wf1/home`, every `WISP_*_BIN` set to
`wisp-fake-agent`, `WISP_GH_BIN` set to `wisp-fake-gh`, `env -i`). The repo for each scenario is `/tmp/wf1/repo` (git, one
`math.js`). The fake agent's answer was driven with `FAKE_CREW_BLOCK_FILE` (an extra `output` block), `FAKE_GATE` (hold a step
running) and `FAKE_SAY` (`APPROVE` for reviews, `MET` for goal judges). `w` is the clean-env wrapper `/tmp/wf1/w`.

| # | Scenario | Result |
|---|----------|--------|
| 1 | Declare `fix → test → review` in `.wisp/wisp.yml`, `wisp plan`, `wisp apply`, `wisp run fix-and-review issue=123 --wait`, read each step | **FAIL**: steps ran in an empty scratch folder; results not shown |
| 2 | Fan-out: `list` (output schema) → `foreach` per file → `sum` | PASS (with `--project`) |
| 3 | Compare agents: `matrix: { agent: [claude, codex] }` then a judge; the `two-ways` starter | **GAP**: the judge only gets text; it can't see either try's code |
| 4 | `if:` on a failed count, `retries`, `optional`, `budget`, `concurrency` | **FAIL**: a budget-cut run ends `done`, exit 0 |
| 5 | Agent in its own task: `workflows_run` (spec) over the task's MCP, `workflows_status`, `workflows_edit` (skip, change, add), `workflows_stop` | PASS, with a race: status right after run is a 404 |
| 6 | Starter by name, `wisp export workflow`, change the YAML, `wisp plan` shows the diff | **GAP**: no per-workflow export, the plan diff is cut off |
| 7 | A trigger runs a workflow with the event's data; a workflow's own `on: { trigger }` | **GAP**: no input mapping; `on:` is accepted and does nothing |
| 8 | Factory: build → checks (fails once) → review (APPROVE), `loop: { max: 2 }` | PASS with `--factory itr` before the prompt; **FAIL** after it |
| 9 | Goal (judge) on a workflow step; a step that schedules a follow-up later | PASS (goal); **GAP** (no way to wait or schedule inside a workflow) |
| 10 | Errors: a cycle, an unknown step, a bad expression, an unknown agent, a step's harness missing, wisp restarted mid-run | **FAIL**: a run cut by a restart can't be retried; `wisp rerun` on it sends a bare prompt |

## Status (fix/wf-r1, fix/wf-r2)

| Finding | Status |
|---|---|
| 1 `wisp run` ignores the folder | fixed: steps run where `wisp run` is run (`-C` too), unless `--project` or the workflow names one |
| 2 a cut run can't be picked back up; `rerun` sends a bare prompt | fixed (fix/wf-r2): `workflows edit <run> --retry <step>` picks a cut run back up with its steps' outputs; `wisp rerun <run task>` runs the workflow again |
| 3 a budget-cut run ends `done` | fixed: a required step the budget left out fails the run; the budget shows as set |
| 4 status right after run is a 404 | fixed: `starting` |
| 5 `--factory NAME` after the prompt | fixed (in #1170: a regression of the QA stack) |
| 6 `${{ }}` in agent/model | fixed: filled in at start, checked at apply |
| 7 agent names unchecked for `--spec`/matrix | open (needs the same check `apply` runs) |
| 8 matrix results carry no task/branch | open |
| 9 steps edit the repo in place | open (design: shared tree vs a worktree per step) |
| 10 no step outputs in the CLI | fixed (fix/wf-r2): `run --wait` shows what each step said, `--json` prints the run, `status --json` has each step's `out` |
| 11 trigger event → inputs | fixed: `${{ inputs.event }}` needs no declaration; documented |
| 12 `on: { trigger }` accepted, never runs | open |
| 13 misspelled inputs, extra words dropped | fixed: refused |
| 14–18 | open (low) |

## Findings

1. **bug, high**: `wisp run <workflow>` and `workflows_run` from the user's MCP ignore the folder they are run from.
   `cd /tmp/wf1/repo && w run fix-and-review issue=123 --wait` → every step's cwd is
   `~/.wisp/scratch/<id>` (empty), the repo is untouched, exit 0 `done`. `-C /tmp/wf1/repo` is ignored silently too; only
   `--project /tmp/wf1/repo` works. Expected: the cwd's project, as `wisp "task"` uses it (`scripted::in_project`).
   Code: `crates/wisp/src/tasks_cli.rs:598` (`project = o.project.clone()`, no cwd fallback);
   `plugins/workflows/host/src/run.rs:784`.
2. **bug, high**: `wisp rerun <workflow-run-id>` reruns the held parent as an ordinary task: the agent gets the prompt
   `Run the workflow workflow: a, b` and does the work itself, with no workflow. Repro: start a run, restart wisp
   (`state stopped`, note "run it again"), then `w workflows edit <id> --retry a` → `no workflow run … here (it ended before
   wisp last started: run it again)` exit 1, and `w rerun <id>` → a new claude task with that prompt. Expected: rerun
   starts the workflow again (same spec, inputs, project), or refuses. A run from an ad-hoc `--spec` has no name to "run
   again" with. Code: `crates/wisp/src/tasks_cli.rs` rerun path; `plugins/workflows/host/src/edit.rs:115`.
3. **bug, med**: a budget that skips required steps still ends the run `done`, and `--wait` exits 0.
   `cond` (budget `{ usd: 0.025 }`) → `– late1 the run's budget ($0.03) is spent`, `– late2 …`, `done`, `exit=0`. A script
   can't tell that half the workflow never ran. Expected: a distinct end state (e.g. `stopped: budget`) and a non-zero
   exit. The reason also rounds `$0.025` to `$0.03`.
4. **bug, med**: `workflows status` right after `workflows run` says the run doesn't exist. 3/3 tries:
   `id=$(w workflows run --spec '{"tasks":{"a":{"prompt":"gate gz z"}}}' --json | …); w workflows status $id` →
   `✗ no workflow run <id>`, exit 1; a second later it answers. The agent path (`workflows_run` then
   `workflows_status`) hits this. Code: `plugins/workflows/host/src/run.rs:868` (the ext is written after `run` returns).
5. **bug, med**: `--factory NAME` after the prompt becomes words of the prompt.
   `w "REVIEWME make add correct" --factory itr --wait` → a plain task titled `REVIEWME make add correct --factory itr`,
   no factory. `w --factory itr "REVIEWME make add correct"` runs the factory (2 rounds, approved), and
   `w "…" --agent codex` works too. Code: the launch-flag parsing in `crates/wisp/src/args.rs` (optional-value flag).
6. **bug, med**: `${{ … }}` in a step's non-prompt fields isn't filled in or checked. `agent: "${{ matrix.a }}"` with
   `matrix: { a: [nosuch] }` validates, then makes 3 tasks (retries 2) whose agent is literally `${{ matrix.a }}`
   (`no harness ${{ matrix.a }}`). `model: "${{ inputs.m }}"` validates with no input `m`. Only a matrix key named `agent`,
   `model`, `effort`, `mode` or `on` sets the field. Expected: interpolate those fields, or refuse an expression there at
   apply. Code: `plugins/workflows/core/src/lib.rs:170-181` and the checks at `:60-82`.
7. **bug, low**: agent names are checked at `apply` but not at `workflows run --spec` / `workflows_run`, and never in
   `matrix: { agent: [...] }`. `w workflows run --spec '{"tasks":{"a":{"prompt":"x","agent":"nosuchagent"}}}'` starts.
   `validate -f mx.yml` with `matrix: { agent: [nosuch] }` passes. Each failed try is left as a task in Review.
8. **missing feature, med**: matrix results carry no task or folder. With `two-ways` (`worktree: true`), `pick` gets
   `[{"matrix":{…},"output":{status,summary,text…},"state":"done"}]`, with no task id, worktree path, branch or diff, so the
   judge can't compare code. A one-run step's output does carry `task`. Code: `plugins/workflows/core/src/lib.rs:247`.
9. **UX gap, med**: workflow steps edit the repo in place, unlike a task. `--project /tmp/wf1/repo` → `fix`, `each[1..3]` and
   both `try[agent=…]` ran in `/tmp/wf1/repo` itself, at the same time (no concurrency limit by default). A plain
   `w "task"` in the same repo gets its own worktree. Expected: the same default as a task (own worktree in a git
   repo), or a warning when steps that run in parallel share a folder. Code: `child_args` `worktree: n.worktree`
   (`run.rs:195`).
10. **UX gap, med**: the CLI never shows what a step returned. `run --wait` prints `✓ fix` and so on.
    `workflows status` (text) shows only id/state/agent. Its help says "each step's state and output", and `--json`
    has `said` (the hero title) but no `output`. `w run fix-and-review … --wait --json` ignores `--json` and prints text.
11. **UX gap, med**: a trigger can't map its event to a workflow's inputs. `trigger { on: manual, workflow:
    fix-and-review }` fired with `--payload '{"issue":"42"}'` runs `Fix issue 0`. The workflow has to read
    `${{ inputs.event.payload.issue }}` and declare `inputs: { event: {} }`, or apply refuses with ``inputs.event.payload.issue` names
    no input``. That makes it unusable by hand (`wisp run triaged issue=42`). Neither README says so. Expected: a `with:` /
    `inputs:` map on the trigger.
12. **UX gap, med**: a workflow's `on: { trigger: on-label }` is accepted. Apply even checks that the trigger exists. But
    firing the trigger never runs the workflow (README lists it under "Not yet"). Expected: refuse or warn at apply.
13. **UX gap, low**: unknown inputs and stray words are dropped silently.
    `w run fix-and-review isue=9 please be careful --wait` → exit 0, `issue` keeps its default `0`, and the words go
    nowhere. Expected: `unknown input isue (inputs: issue)`. Code: `tasks_cli.rs:588-596` (`rest` unused for a workflow).
14. **UX gap, low**: `.wisp/wisp.yml` without `wisp: 1` works with `wisp plan` and `wisp apply`. The same file with
    `wisp validate -f`, `wisp diff -f` or `wisp apply -f` → `not a wisp formula (a formula starts with wisp: 1)`.
15. **UX gap, low**: the `wisp plan` change line is cut before the change. The line
    `tasks/review/prompt: "REVIEWME the fix for ${{ inputs.issue }}" → "REVIEW…` hides the edit (`REVIEWME carefully`).
16. **missing feature, low**: you can't export one workflow (`wisp export workflow/compare` and `export workflow compare` →
    `no kind …`). You can't copy a starter into your own file either: `starters` has no `--export`/YAML, and its list
    doesn't show the inputs a starter needs (`two-ways needs change=…` shows only when it runs).
17. **missing feature, low**: a workflow can't wait or schedule (no `delay`/`at` step, no `later` step), and a step can't
    go to a crew member (StepSpec has no `crew`). A follow-up "in 1h" has to come from the agent calling `later_add`.
18. **UX gap, low**: assorted small issues.
    - A run from `--spec` without `--name` says `Started the workflow workflow`.
    - `foreach` ids are 1-based (`each[1]`) but `${{ index }}` is 0-based.
    - A step stopped by `workflows stop` shows `failed`.
    - The parent row lists agent `claude` though it never ran one.
    - `wisp factory list` says `(none)` while `factory names` lists `default`.
    - A step's `text` output holds the whole raw answer, wisp-block fence included.
    - A step whose goal judge stalls fails the run at once, while its task waits on the user.

## Passed

- Validation catches cycles, unknown `needs`, a truncated expression, reading a step you don't need, and an unknown
  declared trigger.
- `if:` with and without `${{ }}`.
- `retries` (3 attempts) and `optional`.
- `concurrency: 1`.
- `foreach` over an `output` list, and the output-schema ask.
- `workflows edit` (skip a running step, change a waiting one, add one).
- `workflows stop` kills the step.
- Restart marks the run `stopped` with a note.
- The agent path runs steps in the lead's worktree with its mode capped.
- Goal judges on a step: the next step waits for `MET`.
- Factory loop: checks fail → back to build → round 2 → APPROVE.
- `wisp wait <run>` waits for the run and exits 1 on a failed one.
- `wisp ls --workflow <name>` lists the steps with `step of … · started by trigger:…`.
