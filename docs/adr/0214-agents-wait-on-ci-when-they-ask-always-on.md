# ADR-0214: An agent waits on CI when it asks, always on: `wisp_run` without a switch, `wisp_pr` with `wait`

- Status: accepted
- Date: 2026-12-12
- Source: owner, 2026-12-12, after an agent waited on CI with `resume_later` timers: "agents should be able to say
  'when something happens on CI, notify me'", then "it's important that the agent decide to wait on a PR or CI and not
  automatically, make it on always and remove it from settings". Supersedes ADR-0176 §8 (off by default, the
  *Follow GitHub Actions runs* switch).

## Context

ADR-0176 gave agents `wisp_run`: attach a GitHub Actions run and the task wakes when it ends. It shipped off by
default (D-0023) behind Settings → General → *Follow GitHub Actions runs* (`ship.runs`). While off, `wisp_run`
answered "Following GitHub Actions runs is off… use resume_later". Nobody switched it on, so in practice every agent
waited on CI by guessing a time for `resume_later`, as ADR-0176's context warned: too early (another resume), too
late (time lost), and the 10-resume cap.

Two more gaps:

1. **A PR's checks never woke anyone.** `wisp_pr` attaches a PR and keeps its checks current on the card, but only an
   attached *run* wakes the task. A PR's CI is several runs (one per workflow, a new set per push), so "tell me when
   this PR's CI is done" meant finding each run id by hand.
2. **wisp's own guidance sent agents to timers.** The system prompt listed CI as an example for `resume_later`.

The owner's rule for the fix: the *agent* decides to wait; attaching a PR or pasting a link never wakes a task on
its own.

## Decision

1. **`wisp_run` is always on.** The `ship.runs` setting, its Settings row (`wisp.ship.runsSetting`, `RunsRow.tsx`)
   and its strings are gone; the runs tick always reads due runs; a pasted run link always attaches its run, without
   waking (whoever pasted it is there, as before). The prompt line about `wisp_run` is in every system prompt. A
   stored `ship.runs` value is ignored.
2. **`wisp_pr` takes `wait: true`** (`AgentPrArgs.wait`, default false). After attaching, wisp waits on that PR's
   checks for the task: `ShipTask.waits: Vec<PrWait { url, number, since }>` (additive, skipped when empty, in the
   task row as `waits`). The answer says "wisp resumes you when its checks finish: end your turn now", or, when they
   already finished, "Its checks already finished (12 passed): nothing to wait for" and nothing is stored.
3. **When a wait is over** (`wisp_ship_core::pr_wait::over`): the PR merged or closed; or it lists checks and none is
   pending (and `waiting_checks` isn't set); or it lists none `CHECKS_GRACE_MS` (90 s) after the agent asked (a repo
   with no CI). It's read on the PR tick, which polls a task with waits every `PR_FAST_POLL_MS` (10 s).
4. **The wake** is one follow-up per tick for every wait that ended (`Out::Wake`, the same path as a run's: skipped
   when the task is Done or archived): "The checks you waited on failed on PR #9 (Docs): 11 passed, 1 failed. <url>
   / Failed: test. `gh pr checks 9` lists them…", failed checks named from `gh pr view --json` (`pr_detail`). Each
   wait wakes once, then it's dropped. Detaching the PR drops its wait.
5. **Nothing waits unasked.** `wisp_pr` without `wait`, Ship it, the Steward and pasted PR links never add a wait.
6. **Guidance.** The prompt's `resume_later` paragraph drops CI from its examples; the `wisp_pr` paragraph says to
   call it with `wait: true` and end the turn, `wisp_run` for a run outside a PR, and not to spend `resume_later` on
   CI.
7. **Where it shows.** The PR card's subtitle (desktop strip and the phone's dock, one `Strip`) ends with "agent waits
   on its checks" while an open PR is waited on. The TUI and the CLI don't show PR checks, so nothing changes there.

## Consequences

- Every harness gets it through MCP (`wisp_pr`, `wisp_run`), with no setting to find.
- More `gh` reads: a task with a wait polls its PRs every 10 s until the checks finish, as a just-pushed PR already
  does. Runs read as ADR-0176 says, now on every wisp.
- D-0023 (new integrations off by default) doesn't apply here by the owner's call: waiting only happens when an agent
  asks for it.

## Tests

- `wisp_ship_core::pr_wait` tests: when a wait is over, the 90 s grace, waiting twice waits once, finished checks wait
  for nothing, unfollowed PRs drop their wait, the wake text.
- `plugins/ship/host/src/tests/pr_wait.rs`: a waited PR wakes the task once when a check fails, an attached PR
  nobody waits on never wakes it, detaching drops the wait.
- `plugins/ship/host/src/tests/runs.rs`: runs attach and wake with no setting.
- `plugins/ship/ui/test/pr.test.ts`: the card's "agent waits on its checks".
- Goldens: the MCP tool lists (`wisp_pr.wait`), the system prompts.
