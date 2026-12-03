# ADR-0163: Cold start is judged per machine, scaled by the runner's calibration

- Status: accepted
- Date: 2026-12-03
- Source: owner, 2026-12-03 ("judge cold start per machine (ADR) and move slow plugin startup work out of the startup
  wait, each in its own PR"), after #1271's budgets job missed. Amends ADR-0089 (how cold start is judged). The
  budget itself (`tools/budgets.ts` `SERVER_BUDGETS`, ADR-0011: 150 ms) is unchanged; the list and patch p99 are
  judged as before.

## Context

#1271 measured cold start 96.9 ms on one push and 151.3 ms (over 150) on the next, and the only change between them
was a merge from main. Other PRs on the same main that hour measured 94.9, 117.1, 144.0 and 148.2 ms. Within one
job the five rounds agree closely (138.4 · 135.5 · 136.0 · 136.1 · 139.2), so ADR-0089's per-round calibration,
which only leaves out rounds slower than the job's own fastest, never sees it: the whole job is on a slower machine.

27 budgets jobs (main and PRs, 2026-12-02/03), cold start against the job's usual calibration (the fixed wisp-free
workload ADR-0089 times before and after each round):

| runners | jobs | calibration (ms) | cold start (ms) |
|---|---:|---|---|
| fast | 16 | 4.5–6.2 | 94.9–123.2 |
| slow | 11 | 6.5–7.4 | 130.8–161.4 |

The correlation is r = 0.86, and cold start is about 21× the calibration on both kinds (17.4–24.0). GitHub's
`ubuntu-latest` pool hands out two kinds of machine, so the gate's verdict on the same wisp depended on which one the
job landed on. On this Mac the same bench measures 55–58 ms.

## Decision

Cold start's budget is scaled to the job's runner: **150 ms × (this job's usual calibration ÷ 5.5 ms)**. 5.5 ms is
the middle of the fast runners, where 150 ms has always been the number. The usual calibration is ADR-0089's (the
job's fastest bracket); when it is unknown the budget is the plain 150 ms. More rounds (ADR-0092) are asked against
the same scaled budget. The report prints the measured value (raw, as before), the budget on this runner beside the
reference one, and the CPU's model name (`/proc/cpuinfo`), so a report says which kind of machine it ran on.

The list and patch p99 are not scaled: neither moved with the runner kind in these jobs.

## Consequences

- Scaled to a 5.5 ms runner, every one of the 27 jobs is 95.9–132.0 ms: the same wisp passes on either kind, with
  about 18 ms of room.
- A real slowdown still misses on either kind: it slows the measure and not the calibration (wisp-free). On the
  #1271 numbers, 20 % slower misses on the slow runner and 60 % slower on the fast one; the scaled budget is the
  same 150 ms whichever runner a regression is first seen on (`cold_start_is_judged_per_machine`).
- A fast runner judges more strictly than before (its budget is under 150 ms), on purpose: the gate means the same
  wisp speed everywhere.
- If GitHub's runner kinds change, the reference stays 5.5 ms; the ratio, not the runner, is what's judged. Should
  the ratio itself move (a calibration that stops tracking startup), the report's CPU line and calibration show it.

## Edge cases

- Calibration unknown, zero or infinite: the plain 150 ms budget.
- A job whose rounds are disturbed (over 1.5× its usual): judged as ADR-0089 and ADR-0092 say, against the scaled
  budget; never a pass on noise.
- Local runs (macOS) report a scaled budget too; the gate only runs in CI on Linux, where the reference was taken.
