# ADR-0232: A timed budget whose clean rounds are split takes another round

- Status: accepted
- Date: 2026-12-24
- Source: main's run on 7dad3349 (a version bump) failed on patch latency. Amends ADR-0092 (when a round is added); the
  budgets, the calibration and the verdicts are unchanged.

## Context

A round's patch p99 is one commit window: 10 tasks stamp twice a second to 4 clients, so a single stalled 100 ms window
is 8 of the round's 800 samples, just what a p99 lets through (ADR-0089). The median of three rounds takes one such
round. That stopped working when a round was left out for a slowed runner:

| job | rounds' p99 (ms, † left out) | verdict |
|---|---|---|
| main, 7dad3349 | 102.4† · 102.7 · 219.5 | miss, at 219.5 |
| #1580, the same server code | 102.7† · 228.6† · 102.6 · 102.8 | pass |

The median of two is the slower one, so one stalled window was the verdict. Nor could a round be added: the stream had
to know its last round before running it, to pin the WAL there.

## Decision

- **Split rounds take another**: when the clean rounds are even in number and the middle two are on either side of the
  budget, one more is run, up to ADR-0092's caps. The next clean round decides.
- **The stream asks after each round**, the third too: every round is pinned since ADR-0231.
- Still split at the cap is a miss.

## Consequences

- Clean rounds that are all over the budget are a miss at once, so a real regression fails as fast as before.
- Every round is kept, shown and judged: it isn't a retry (D-0053).
- A split costs about 12 s for each added round. What stalled those two windows isn't known: they came two minutes
  apart on two machines, and the other rounds on the same server code read 102 to 103 ms.

## Places it reaches (ADR-0040)

PR CI's *server budgets* step and anyone running `spikes/server-budgets` by hand. Nothing users run.

## Edge cases and their tests

`spikes/server-budgets/src/main.rs` `two_clean_rounds_on_either_side_of_the_budget_take_another`: the recorded job asks
for a round; the next one decides either way; both over is a miss with no more rounds; split at the cap is a miss.
