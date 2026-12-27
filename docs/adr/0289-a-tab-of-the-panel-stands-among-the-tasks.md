# ADR-0289: a tab of the panel stands among the tasks

- Status: accepted
- Date: 2026-12-27
- Source: owner, 2026-12-27: "Review, Preview and Shell as tiles in a second PR"; "A pulled-out tile stays with the task it came
  from"; "say from which task" it was pulled, and a small divider between tiles. Builds on ADR-0285 (tiles) and ADR-0284 (halves).

## Context

With tasks side by side there's one panel, for the task you're in. Two reviews can't be compared, and a shell you watch goes out of
sight when you go to another task.

## Decision

1. **Review, Preview and Shell can be dragged out of the panel onto the page**, under the same setting (`runtime.sideBySide`) and by
   the same rules as a task: the others make room, Esc or letting go elsewhere changes nothing. It stands beside a conversation,
   never in its place. *Put it among the tasks* in a tab's menu does the same. While something is in hand the tiles squeeze when
   they wouldn't fit, so where it lands is always in sight.
2. **It stays with its task.** Its title is the tab's name, then its task as the list says it: its mark and its title. Going to
   another task changes nothing in it.
3. **It isn't in the panel too.** Going to Review by a button, a key or a file goes to where it stands. A panel that was on that
   tab closes; one in two keeps its other half. If the panel is on Review as you come to a task whose Review stands among the
   tasks, it says so, with *Put it back here*: the panel never turns, opens or closes by itself.
4. **A press in it goes to its task first**, then does what it was on. So `app.page` is still the one task you're in, and every
   button of Review works as it does in the panel. The task's conversation needs no place on screen for that.
5. **What it shows is its own.** Each such task keeps its `Panel` (`tiles.outs`) while you're elsewhere: its files, what's folded,
   read or half written. Answers that come late go to it, and it's asked about again as its row changes. Drawing reads `Seen`, a
   task with its panel, so there's one Review, not two. A shell has a `Term` and a room of its own (`tiles.shells`), and goes there
   without starting again.
6. **One page is live at a time**, as before (`app.preview`). The first that shows one keeps it; another says so and has *Show it
   here*.
7. **It goes back** with its ✕, or by its title let go on its task's panel or on the list. A deleted or settled task takes its tabs with
   it, a closed shell too. What was half written there goes back with it. The layout is kept in `window.json` as `<task>#review`, `<task>#shell-2`; an older app leaves those out. The
   tab you were in is kept too, for a task that has only that on screen.
8. **The line between two tiles** is a hairline a little darker than the lines inside one, and wider under the pointer, where it's
   pulled.
9. **⌥⌘ is theirs, ⌘ the list's.** ⌘1–9 still opens a task by its place in the sidebar; ⌥⌘1–9 goes to one of those side by side, left
   to right, then down, and never to the list. ⌥⌘ and an arrow goes to the one on that side, ⌥⌘↵ fills the window with it and back,
   ⌥⌘X puts it away (⌥⌘W is a Mac's *Close All*). Held, each says its number on its bar, as ⌘ does in the list. They work from a shell and
   while you type, and what you type next goes to the one you came to.

## Consequences

- A tab counts as one of the eight.
- Other tabs (Files, Notes, Side, apps) stay in the panel: a side discussion is a task and can stand there as one already.
- Two live pages at once would need a `Preview` and a web view for each; nothing here is in the way of it.
