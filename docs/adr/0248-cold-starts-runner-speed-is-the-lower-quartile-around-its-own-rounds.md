# ADR-0248: Cold start's runner speed is the lower quartile of the calibrations around its own rounds

- Status: accepted
- Date: 2026-12-26
- Source: owner, 2026-12-26 ("Fix the cold start check in its own PR"), after main's budgets job on `4fc19cde` said "too
  noisy to judge" on a change that didn't touch the start. Amends ADR-0163 (which calibration scales the budget) and
  ADR-0089 (what a cold start round is held against). The 150 ms (`tools/budgets.ts`, ADR-0011) is unchanged; the list and
  patch p99 are judged as before.

## Context

ADR-0163 scales cold start's budget by the job's second-fastest calibration, and ADR-0089 marks a round as slowed when
its calibration is over 1.5× the job's fastest. ADR-0163 named the risk: "Two fluke-fast brackets: the budget is strict
for that job". On GitHub's Intel Xeon 6975P-C runners that is common: about one calibration in ten reads 2.5–3.4 ms among
~7. `4fc19cde` measured 99.9 ms, as usual for that machine, and failed twice over:

- its second-fastest calibration was 3.02 ms, so the budget was 82.4 ms. That bracket was taken after the stream, when
  cold start had been done for 40 s; around cold start's rounds the calibrations were 5.31–6.80, and one 2.52;
- its fastest was that 2.52, so all five rounds counted as slowed and more rounds could never have helped (another job
  took all 15).

213 budgets jobs (main and PRs, 2026-12), cold start against each choice of the job's speed: the standard deviation of
log(cold start ÷ speed), and the worst job's distance from the median.

| the job's speed | sd | worst job |
|---|---:|---:|
| second-fastest of all (ADR-0163) | 0.143 | 0.63 |
| second-fastest around cold start's rounds | 0.123 | 0.57 |
| **lower quartile around cold start's rounds** | **0.119** | **0.37** |
| lower quartile of all | 0.119 | 0.36 |
| median around cold start's rounds | 0.129 | 0.42 |
| none (the plain 150 ms) | 0.158 | 0.30 |

## Decision

The runner's speed for cold start (`steady`) is the **lower quartile of the calibrations around the cold start and list
rounds**, before the stream. It does both jobs: it scales the budget, and it is the usual a cold start round is held
against (`Report::usual`). The two quartiles score the same; the one around the rounds is taken because it says how fast
the runner was while cold start was timed.

The reference moves from 5.5 to **5.7 ms**, so the gate is as strict as it was. The same 213 jobs replayed, the share that
fail when wisp's cold start is made slower:

| wisp's cold start | as it is | ×1.3 | ×1.5 | ×1.8 | ×2 |
|---|---:|---:|---:|---:|---:|
| ADR-0163 | 2 % (5 jobs, all "too noisy") | 15 % | 69 % | 94 % | 99 % |
| this | **0 %** | 9 % | 68 % | 92 % | 97 % |

"Too noisy to judge" now names the scaled budget and the usual it was judged against; it printed the plain 150 ms.

## Consequences

- None of the 213 jobs fails as it is; the closest has 18 % to spare.
- The gate's blind spot is unchanged: it sees a slowdown of about half in one job, not one of a tenth. On the Xeon 6973P-C
  and 6975P-C, where wisp is quick for the calibration, it takes about 1.8×. ADR-0163 has the same limit there on a job
  without flukes. A slowdown that size still fails on the other machines, on the next runs.

## Edge cases

- Flukes on up to a quarter of the calibrations: skipped (two of the usual eleven). More: the budget is strict for that
  job, as before; the report prints the speed it used.
- Slow spells on up to three quarters of them: the speed stays the quiet one, and the rounds in them are marked.
- Under four calibrations: the fastest. None, or only broken ones: the plain 150 ms, and a miss is never judged clean.
