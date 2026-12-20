# ADR-0223: A new task is named as it starts

- Status: proposed
- Date: 2026-12-20
- Source: owner, 2026-12-20: "we should use the same thing that regenerate title do to generate title as soon as possible".

## Context

A new task bore its prompt's first line until its first answer named it (`land::topic_title`), which can take many
minutes: the list was full of cut-off prompts while agents worked. Regenerate title (ADR-0201) already writes a good
name from the asks alone.

## Decision

1. **`runtime.create` starts the same run as `runtime.retitle`** (same prompt, cleaning, harness and model, plan mode,
   lean, temp folder, cheapest-harness fallback) beside the first turn, with the prompt as its only ask. Nothing waits
   on it: the prompt's first line shows until the name is in.
2. **The written name stays** (`titleAuto` off): the first answer's topic doesn't change it again.
3. **It never overwrites a name.** It is applied under the task's lock, only while the title is still the one the task
   was made with and `titleAuto` holds. A Rename, or a first answer that came sooner, wins.
4. **When it can't be written** (signed out, at a limit, no usable answer), the first answer's topic names the task as
   before.
5. **Not for** a task given a title, a subagent (`parentId`) or Compare's runs (one ask, one name).
6. **`runtime.nameTasks`** (bool, on by default; Settings → General) turns it off. On by default because the owner
   asked for it as the behaviour, not as an integration (D-0023).

A starting turn saved the copy of the task it had read before its folder was made ready, over any title set meanwhile
(a Rename too). It now keeps the stored title and `titleAuto`, as it did the queue and the pin.

## Where it reaches (ADR-0040)

Every way a task is created goes through `runtime.create` (app, phone, `wisp` CLI, TUI, MCP `wisp_launch`, channels),
on every harness. The title syncs to every client as a rename does.

## Consequences

- One more short harness run per new task, on the task's own account and model.
- Tests: `plugins/runtime/host/tests/name_new.rs`. The test host answers `runtime.nameTasks` off unless a test sets
  it, and the fake agent fails a naming run at once without recording it, so serve tests see the topic name as before.
