# ADR-0163: Cold start is judged per machine, scaled by the runner's steady calibration

- Status: accepted
- Date: 2026-12-03
- Source: owner, 2026-12-03 ("judge cold start per machine (ADR) and move slow plugin startup work out of the startup
  wait, each in its own PR"), after #1271's budgets job missed. Amends ADR-0089 (how cold start is judged). The
  budget itself (`tools/budgets.ts` `SERVER_BUDGETS`, ADR-0011: 150 ms) is unchanged; the list and patch p99 are
  judged as before.

## Context

#1271 measured cold start 96.9 ms on one push and 151.3 ms (over 150) on the next, and the only change between them
was a merge from main. Within one job the five rounds agree closely (138.4 · 135.5 · 136.0 · 136.1 · 139.2), so
ADR-0089's per-round calibration, which only leaves out rounds slower than the job's own fastest, never sees it: the
whole job is on a slower machine. GitHub's `ubuntu-latest` pool hands out several kinds (this PR's own job printed an
Intel Xeon 6975P-C).

43 budgets jobs (main and PRs, 2026-12-02/03), cold start against each job's calibration (ADR-0089's wisp-free
workload, timed before and after each round, 15+ brackets a job). How tightly each choice of the job's speed tracks
cold start (standard deviation of log(cold start ÷ speed); unscaled cold start alone is 0.14):

| the job's speed | sd | worst job off the median ratio | note |
|---|---:|---:|---|
| fastest bracket (ADR-0089's *usual*) | 0.160 | 0.90 | a fluke bracket (2.39 ms among ~7) breaks it |
| median bracket | 0.197 | 0.99 | slow spells (10.99, 18.71 ms) break it |
| lower quartile | 0.119 | 0.45 | |
| **second-fastest bracket** | **0.092** | **0.33** | |

Unscaled, 3 of the 43 jobs missed 150 ms on the same code.

## Decision

Cold start's budget is scaled to the job's runner: **150 ms × (the job's second-fastest calibration ÷ 5.5 ms)**
(`steady`, `cold_budget`). 5.5 ms is a fast runner's steady calibration, where 150 ms has always been the number. With
one bracket the fastest is used; with none (or only broken ones) the budget is the plain 150 ms. More rounds (ADR-0092)
are asked against the same scaled budget. Which rounds are disturbed (ADR-0089) is unchanged. The report prints the
measured value (raw, as before), the budget on this runner beside the reference one, and the CPU's model name
(`/proc/cpuinfo`), so a report says which kind of machine it ran on.

The list and patch p99 are not scaled.

## Consequences

- Scaled, the 43 jobs are at most 132.0 ms (median 111.8, p95 119.7): none misses, with about a third of headroom
  at the median, so a real slowdown of that size still misses whatever runner it lands on (it slows the measure, not
  the wisp-free calibration).
- A fast runner judges more strictly than before (its budget is under 150 ms), on purpose: the gate means the same
  wisp speed everywhere.
- The first version of this (scaling by the fastest bracket) failed its own PR's job: one 2.39 ms bracket among ~7 made
  the budget 65 ms. `the_steady_calibration_is_the_second_fastest` keeps that job's numbers.

## Edge cases

- One fluke-fast bracket: skipped (second-fastest). Two: the budget is strict for that job; the report's CPU line and
  calibration range show why.
- No calibration, or NaN brackets: those are left out; none left gives the plain 150 ms.
- A job whose rounds are disturbed (over 1.5× its fastest): judged as ADR-0089 and ADR-0092 say, against the scaled
  budget; never a pass on noise.
- Local runs (macOS) report a scaled budget too; the gate only runs in CI on Linux, where the reference was taken.
