# ADR-0240: a side discussion is no helper, and the panel takes more tabs

- Status: accepted (owner, 2026-12-25: side discussions "appear as helpers, this is not correct"; then, of three mocks, the
  Side tab, "maybe a plus button to add more tabs: discussions, shells, previews", and "in activity … their own section")
- Date: 2026-12-25
- Touches: [ADR-0123](0123-a-side-discussion-has-its-main-tasks-access-and-proposes-writes-to-its-files.md) (`sideOf`),
  [ADR-0239](0239-a-side-discussion-does-anything-a-task-of-yours-can.md) (a side is your own task),
  [ADR-0224](0224-a-side-discussion-opens-beside-its-task.md) (the Side tab),
  [ADR-0182](0182-design-mode-review-pins-and-an-agent-driven-preview.md) (the preview an agent moves), [ADR-0049](0049-preview-proxy-and-element-picker.md)

## Context

A side discussion (`/side`) has its task as `parent_id`, as a delegate has its lead. The task itself says which it is
(`ext["wisp.runtime"].sideOf`), but clients went by the parent and took a side for a helper: in the count over the
reply box, in Activity, on Home, in the header ("helping …"). Stop asked "Stop it and its helper?" about something it doesn't
stop. The helpers list was also the only way back to a side once its tab was closed.

The panel had one shell and one preview per task, because the wisp names both by the task's id.

## Decision

1. **Clients read `sideOf`, never `parentId` alone.** ADR-0239 put it on the task's row; migration 6 of `wisp.runtime` puts it
   on the rows of the sides there were before. `wisp_view::model::is_side` is the one place a client asks.
2. **The Side tab shows one side discussion, under one line that says which.** The line is a selector: its menu has the
   others, the last first, how each stands, and *New side discussion*. A list over the discussion took too much of the panel
   (owner). The tab is there while the task has one, on a phone too (it no longer opens as the page there; its … does that).
   Settled ones leave the menu. Activity has a *Side discussions* part of its own. One that asks you is still said over the
   reply box; one with an answer you haven't read puts a dot on the panel's button and on the tab.
3. **A + at the end of the tabs** adds a side discussion, a shell or a preview. A discussion goes in the Side tab's menu:
   their titles are sentences, and a tab of each would say the list twice. Shells and previews are tabs (*Shell 2*,
   *Preview 2*), up to nine of a kind, closed by their ×. This window keeps which there are.
4. **A further shell or preview is `<task>~2`, `<task>~3`…** wherever a terminal's id goes (`terminal.shell.start`, `input`,
   `close`, `get`, the event stream, `terminal.preview.attach`). `wisp_terminal_core::more::task` reads the task back. They
   work in the task's folder and go when the task is deleted.
5. **A further preview is yours.** It shows the task's app on a page of its own, or another server by its address. It writes
   nothing on the task's row: the agent sees and moves the first one only.

## Alternatives

- **A field (`nth`) beside the id.** An older wisp on another computer would ignore it: *close Shell 2* would close the first.
  It refuses an id it doesn't know.
- **A line in the chat where you asked, or a count over the reply box** (the other two mocks): the first scrolls away, the
  second is one more thing on a line that has to fold already.

## Where it reaches (ADR-0040)

The native app on every device and in the browser. `wisp tui` no longer counts sides as helpers. `runtime.list` and
`wisp_sessions` rows carry the field for agents and scripts.
