# ADR-0252: How many agents stay running goes by the computer's memory, and one left alone stops

- Status: accepted
- Date: 2026-12-26
- Source: owner, 2026-12-26: "make it a settings in agents to choose, and have recommendation per machine RAM as the default
  and close after 10 minutes (a setting also that can be changed)"
- Changes: [ADR-0183](0183-a-tasks-harness-keeps-running-between-follow-ups.md) §4 (8 parked processes, no time limit)

## Context

A finished task's CLI stays up for its next message (ADR-0183), 8 of them, until newer ones push it out. Eight took 1.3 GB
in the benchmark of 2026-12-26, on any computer, however long ago the tasks ended.

What one saves, in this repository with its MCP servers and hooks (Claude Code 2.1.358, Haiku 5.5, 8 replies each on a busy
M2, medians): a reply ended 0.89 s after its message on the kept process and 1.64 s after it on one started again with
`--resume`; the slowest of those took 7.1 s. One kept process held 210 MB there.

One process can't serve several tasks: it holds one conversation, in one folder, with one task's tools and permissions.

## Decision

1. **`runtime.keepRunningMax`'s default is one per 8 GB of the computer's memory**, rounded up, 8 at most; 3 where the OS
   doesn't say. It is worked out where wisp runs and becomes the setting's declared default, so every frontend and
   `wisp settings` show the number itself. A number the user set stands.
2. **`runtime.keepRunningFor` (minutes, default 10, 0: no limit)**: a parked process that waited that long goes. The next
   message starts a new one on the same conversation.
3. Both are in Settings, Agents, under *Keep agents running between messages*, and both take effect on what is parked: a
   lower number at once, a new time limit within a minute.
4. **A call's agent is neither counted nor stopped by them**: it stays for the length of the call (ADR-0242).
5. A plugin may work out the default of its own setting: `Ctx::default_setting`.

## Consequences

- An 8 GB computer keeps one process, 16 GB two, 24 GB three, 64 GB and more eight, and none ten minutes after the last answer.
- Going back to a task after ten minutes costs its CLI's start again.

## Checks

| What | Test |
|---|---|
| The default by memory | `plugins/runtime/host/src/warm.rs` `the_cap_goes_by_the_computers_memory` |
| A lower number lets the extra ones go, never a call's | same file, `a_lower_cap_trims_and_spares_a_call` |
| Ten minutes unless set; the next message starts a new process | `plugins/runtime/host/tests/warm.rs` `one_that_waited_too_long_goes` |
| 0 is no limit, and a call has none | same file, `zero_minutes_is_no_limit_and_a_call_has_none` |
| A plugin's own default shows, resets to it, and never replaces what the user set | `crates/wisp-kernel/tests/kernel_lifecycle.rs` `a_default_worked_out_where_it_runs` |
