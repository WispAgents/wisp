# ADR-0231: Write amplification is the median of the stream's rounds

- Status: accepted
- Date: 2026-12-24
- Source: CI on #1580, a change to docs only, read 44.0× over the 44× budget. Amends ADR-0089 and ADR-0092 (which round
  measures it); the budget (44×, ADR-0088) is unchanged.

## Context

Write amplification was measured once a job, on the stream's last round. The other budgets of the job are medians. What a
round writes depends on how the steps of ten agents fall into the shared 100 ms commits (ADR-0083): a step that just
misses one opens another, with its own copy of the same pages. Jobs on the same server code:

| job | commits in the stream | frames | read |
|---|---:|---:|---:|
| main, 51490017315 | 117 | 1099 | 38.6× |
| main, 51497728116 | not looked at | | 40.8× |
| #1579, 51490199039 | 134 | 1199 | 41.7× |
| main, 51476083218 | not looked at | | 41.9× |
| #1580, 51497800499 | 136 | 1265 | 44.0× |

The usual reading is 41×, so one draw in several can miss the budget with nothing changed.

## Decision

- **Every round of the stream is measured**: its WAL is pinned, and the bench waits for the store to be quiet before it.
- **The gate is the median round**, the slower of the middle two when they are even. Each round also takes its share of
  the database file's growth, which is read once, at the end.
- A round that kept nothing is a miss, as before: never left out of the median.

## Consequences

- A change that writes more moves every round, so it still fails. One unlucky round no longer does.
- The job takes about 6 s more (the waits), and prints every round's reading.
- Rejected: a higher budget (it would hide a real 3×), and running the job again (a retry, D-0053).
