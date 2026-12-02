# User scenarios: one person, a team, automations (QA, 2026-12-02)

Run on a scratch wisp (`target/debug/wisp` from origin/main at 8eed7ebc, port 4855, `HOME=/tmp/wqa/uhome`,
`WISP_HOME=/tmp/wqa/home`, every `WISP_*_BIN` set to `wisp-fake-agent`, `gh` on `PATH` the `wisp-fake-gh`, every other
`WISP_*` variable unset). The repo is `/tmp/wqa/repo` (git, one `math.js`), with a bare `origin` added after the first
task started. Each scenario was driven from the CLI, as a person in a terminal or an agent over `wisp mcp` would.

| # | Scenario | Result |
|---|----------|--------|
| I1 | First run: `wisp accounts harnesses`, `wisp add .`, `wisp ls` | PASS |
| I2 | `wisp "fix add in math.js" -d`, `wisp wait`, `wisp show` | PASS (runs in its own worktree) |
| I3 | A follow-up while it runs, another `--queue`d, `wisp btw` on the side | PASS |
| I4 | `wisp stop`, `wisp rerun`, `wisp runtime search`, archive | **FAIL**: search listed a task twice (⌘K: two items under one key); `wisp archive <id>` said only "isn't a command" |
| I5 | `git remote add origin` after the task started, then `wisp ship <id>`, `wisp merge <id>` | **FAIL**: "no origin remote" for good; with wisp not running, "Ship it works on worktree sessions"; the PR's description empty; `merge` said the kept worktree twice |
| I6 | `wisp later plan task --prompt … --in 1m` from the repo; a reminder; a follow-up later; `wisp goal set … --kick` | **FAIL**: the planned task ran in a scratch folder (no project); goals PASS (an unjudgeable verdict asks instead of looping) |
| I7 | `wisp track`, `wisp log`, `wisp blame math.js:1`, `wisp hook install` | PASS |
| T1 | `wisp crew create` ×2, `wisp crew assign`, `wisp "@rev review math.js"`, `wisp reply <id> "@rev …"` | **FAIL**: the member's jobs ran in a scratch folder; `@rev` in a launch or a reply went to your own agent; `--help` said 1 parallel job (it's 2) |
| T2 | `wisp grid init acme`, `wisp grid plan` | PASS offline (plan asks to sign in; not run against a real grid) |
| T3 | `wisp share <id> --to file`, `wisp open <file> --run --yes` in another repo | PASS (cwd redacted, runs in the receiving repo) |
| A1 | `.wisp/` triggers: `on: schedule` every minute, `on: task.done`; `trigger test`, `trigger log`, mark a task done | **FAIL**: `task.done` never fired for a task in a worktree (the default); `wisp automations trigger test` printed "(none)" |
| A2 | A recipe in `.wisp/` (`tasks:`), `wisp recipes`, `wisp run release-notes 2.1.0` | **FAIL**: ran in a scratch folder (no project) |
| A3 | `wisp init`, `wisp plan`, `wisp apply --yes` | PASS |
| A4 | `wisp mcp` over stdio: `initialize`, `tools/list` (342 tools), `wisp_launch`, `wisp_list` | PASS |

## Status

| Finding | Branch | Status |
|---|---|---|
| search lists a task twice | fix/search-one-hit-per-task | fixed: one hit per task |
| ship refused after `git remote add origin` | fix/ship-remote-added-later | fixed: ship reads origin again |
| ship commands before ship's boot pass (CLI-started wisp) | fix/ship-before-boot | fixed: each command follows its task on demand |
| empty PR description from `wisp ship` / an agent's tool | fix/ship-cli-pr-body | fixed: the dialog's draft |
| `wisp merge` says the kept worktree twice | fix/cli-merge-kept-twice | fixed |
| `later plan` / `crew create` run in scratch | fix/later-plan-folder | fixed: where you typed it, as the app does |
| crew `--parallel` help said 1 | fix/crew-parallel-doc | fixed: 2 |
| `wisp "@ada …"`, `wisp reply <id> "@ada …"` | feat/cli-mention-job | fixed: the member's job / `crew.ask`, as the app |
| `automations trigger test` "(none)" | fix/cli-trigger-test-empty | fixed: says to pass `--event` |
| project trigger deaf to worktree tasks | fix/trigger-hears-worktree-tasks | fixed: `task.*` facts carry `project` |
| repo recipe runs in scratch | fix/repo-recipes-run-in-repo | fixed: the declaring repo, as its triggers |
| `wisp archive <id>` | fix/cli-archive-hint | fixed: names `wisp runtime archive <id>` |

Left as they are (noted, not changed): `wisp search long running` launches a task (two words or more are a prompt, by
the CLI's rule); `later … --in`'s help offers `30s` while the shortest wait is a minute; a reminder's title column is empty
in `wisp later plans`.
