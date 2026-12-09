# ADR-0199: Free up space lists its folders as they go

- Status: proposed
- Date: 2026-12-09
- Source: owner, 2026-12-09: "The free up space section need some work after use click delete it should show up loading
  and how many folders to go etc." The owner picked option C of three mocks (progress in the row, one strip for the
  section, the row expanding into its folder list). Builds on ADR-0144 (This computer's Space tab).

## Context

This computer → Space → Free up space lists the folders wisp can give back in groups (merged or closed PRs, Done
tasks, finished crew jobs, folders no task knows). **Remove** sent the group's ids to `worktrees.clean` and the row
vanished at once (an optimistic patch) with a toast. The removal runs in the background, one folder after another, and
a group of big worktrees takes a minute: nothing said it was still going or how far it got, and the disk bar only grew
at the end. The worktrees plugin already kept `cleaning: {done, total}` for Settings → Worktrees, but only on its own
topic, it didn't say which folder, it didn't publish between folders, and a second Remove while one ran left `total`
behind (*Cleaning up: 8 of 3*).

## Decision

1. **The clean-up names its jobs.** `wisp-worktrees-api::Progress` gains `now` (the job being removed), `finished`
   (the jobs whose folder went) and `kept` (the ones that stayed: in use again, a full clone, a failed removal), each
   by the key Clean up was given (a task id, a leftover's name). Additive, `serde(default)`. Each job publishes twice
   (started, ended), and a clean asked for while one runs adds its jobs to the running `total`.
2. **A new event, `worktrees.cleaning(Option<Progress>)`**, is emitted by the worktrees publish loop whenever the
   progress changed (start, each step, end as `None`). `worktrees.cleaned` stays as it was (the end, with its record).
3. **This computer copies it into its snapshot**: `wisp.machine` keeps the last progress and republishes the last
   view with it on each event (no new sample: no `ps`); the snapshot row gains a `cleaning` column (migration 4).
4. **Each group lists its folders**: the merged, done, crew and leftover groups gain `folders: [{id, title, bytes}]`,
   biggest first (the build group already had them).
5. **The row stays and expands.** `worktrees.clean` from Free up space is `optimistic: 'none'`: the click puts the group
   in a local list at once (the row says *Removing … · Starting…* with a spinner the same frame), and it is drawn from
   that copy until it ends, even after a fresh sample no longer lists it. Its folders are sent biggest first, the
   order they're shown, so the list ticks off top to bottom. The kit gains `UsageRow.working` (a spinner before the
   title) and children, and `UsageSteps` (a row's parts as they go: done struck through with a tick, now with a
   spinner, waiting, stayed), at most six lines with *+ n more*. When the group ends (all its folders went or
   stayed, the clean-up it was in is over, or the next sample no longer lists it) the row says *Freed 2.0 GB · 8
   folders* (and how many stayed) for 3 s, then leaves. A refusal or nothing queued puts the row back as it was.

## Where it reaches (ADR-0040)

The progress is the worktrees plugin's: Settings → Worktrees' *Cleaning up: n of m* reads the same `cleaning`, and
`worktrees.view` (the MCP tool and CLI) answers it with the new fields. The event reaches any plugin.

## Consequences

- A clean-up writes the snapshot row twice per folder while it runs (the row minus its history column), on top of
  the 10 s samples: a few dozen small writes for a large group, none when nothing is being removed.
- Free up space no longer drops the row optimistically, so "Every action answers within one frame" is met by the
  local copy and its spinner, not by a patch of the store.
