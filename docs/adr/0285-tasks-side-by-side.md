# ADR-0285: tasks stand side by side

- Status: accepted
- Date: 2026-12-27
- Source: owner, 2026-12-27; look A ("Tiles") of `design/mockups/multiplex/` picked the same day.

## Context

The page shows one task. To follow three agents you go round them with ⌘1–9, and what one says while you're in another is a dot
in the list. "Open beside this one" puts a second conversation in the side panel, at the panel's width, one at a time.

What others do, tried or read on 2026-12-27: editors and tmux split by commands and nest splits in splits; browsers' split views
stop at two or four; boards of agent terminals give each pane its own bar, border and buttons, which is most of what you then see.
What feels right in the good ones is the same: the thing you drag is the thing you have, room opens where it would land, and the
layout is still there tomorrow.

## Decision

1. **`runtime.sideBySide`, off by default.** Off, on a phone and in a task's own window, a task is alone on the page as before.
2. **You drag a task from the list onto the page.** The others make room while you hold it and its place is filled. Near an edge
   (the outer 30 %) it stands beside, over or under that one; in the middle it takes its place. Esc, or letting go elsewhere,
   changes nothing. A tile moves by its title, and goes back to the list when let go over it, or with its ✕. Where you'd land is
   worked out on the layout as it was before you took hold of it, so nothing trembles as the tiles move.
3. **Columns, each with rows.** No splits in splits: every layout can be reached by dragging and none has to be understood. Up to
   eight at a time. When they'd be narrower than 360 pt they keep 380 and slide sideways.
4. **No new bars.** A tile is its title and its conversation, with a hairline between two. The line is dragged for size and
   double-pressed to even them. A double-press on a title gives that task the window; Esc brings the others back.
5. **The one you're in is the page.** `app.page` stays the one task you're in, with its prompt box, panel, find, menus and keys, so
   nothing else in the app has to know. The others are `Seat`s: read, streamed and drawn by the same code as the page's
   conversation, with a one-line box. A press anywhere in one goes to it, and the press still does what it was on.
6. **One panel, at the window's right**, showing the task you're in. Going to another task never opens, closes or sizes it.
   Activity is part of the task: it stands in the tile you're in, under its title and buttons.
7. **Without the mouse:** ⌥⌘ and an arrow goes to the next one, ⌥ and a press in the list or ⌥↵ in search opens one side by side,
   and so does *Open side by side* in a task's menu; *Put it away* is there too.
8. **The layout is the window's**, kept with its size and open task in `window.json`. It isn't synced: a layout made for a wide
   display is wrong on a laptop. A task that's settled, archived or deleted gives its room to the others.

## Where it reaches

The app on macOS, Windows, Linux and in a browser, from the width where the list and a page fit together. It has no command and no
agent tool: it's how one window is arranged, not something a wisp knows. The terminal app has its own multiplexer around it.

## Consequences

- Each tile holds its conversation in memory and hears its events, so eight is the most.
- The rules in 2, 4 and 6 are also those of the panel's tabs, which split the same way. A panel's tab standing among the tasks
  comes next, in its own PR.
- "Open beside this one" is as it was while the setting is off.
