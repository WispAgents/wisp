# ADR-0224: A side discussion opens beside its task

- Status: proposed
- Date: 2026-12-21
- Source: owner, 2026-12-21: "/side should open the new conversation to the side as it says". Changes where ADR-0123's
  side discussions open; what they may do is unchanged.

## Context

`/side` made a side discussion and opened it as the page (v1 did too), so the task it was about left the screen: the
person lost the answer they wanted to talk over. The side panel only held a task's own panes (Changes, PR, Shell,
Preview) and plugin views.

## Decision

1. **`Side` gains `{ kind: 'task', id }`** (additive): another task's page beside the open one, `?side=task:<key>` in the
   address. It sits beside a task only, never beside itself or Home: asked for there, it opens as the page, and an
   address that says so drops it. It closes when another task opens as the page, and when it is done, archived or deleted.
2. **It is the task's own page** (`TaskView` with `beside`, in the kit's `SideTask`), not a lighter copy: same turns, reply
   box, menus. What there can be one of stays with the main task: the task keys, the reply box plugins fill
   (`prompts.get('reply')`), the head's plugin buttons, and what opens next after Done or Archive.
3. **Its head** has *Open as the page* in the panel button's place, and ✕ closes the panel.
4. **One-pane layouts** (a phone, a window under 900 px) open it as the page, as before.
5. A task's Watch page doesn't open by itself over it, and a finished side discussion on screen makes no toast.

## Consequences

- Two task pages can be mounted at once: code in a task page looks its own page up, never the first in the document.
- The side panel shows one thing: Changes pressed on the main task takes the discussion's place; Back brings it back.
