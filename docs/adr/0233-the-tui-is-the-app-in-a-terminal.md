# ADR-0233: the TUI is the app in a terminal

- Status: accepted (owner, 2026-12-24: "Build A, the app in a terminal. Keep every feature the TUI has today")
- Date: 2026-12-24
- Source: `design/mockups/tui-calm/` (three directions on a grid of terminal cells; A was picked),
  `design/mockups/app-calm/`, [ADR-0226](0226-a-native-app-in-rune.md) and
  [ADR-0227](0227-the-desktop-app-is-the-native-one.md)
- Supersedes: "The look" of `docs/v2-tui-design.md` (2026-11-09), and its "Colours from `@wisp/tokens`" for the neutrals and
  the states

## Context

The app became calm: neutral surfaces, one reading column, a colour only where it says how a task stands, and a Home that
opens on what needs you. The TUI still had the look before that: v1's blues, a rule between the panes, a framed box, a mode
pill, a status bar that said the same thing wherever you were, two lines per task under headings in capitals. Someone who
uses both had two wisps to learn.

## Decision

1. **The app's palette, pinned to it.** `Theme::DARK` and `LIGHT` hold the native theme's colours, and a test in
   `plugins/tui/api` reads `apps/native/src/theme.rs` and fails when they differ. `@wisp/tokens` still gives the diffs' bands
   and the syntax. `accent` is ink now, so a plugin's accent is quiet without a change to it. `Theme` gets `sel`, the selected
   row.
2. **Surfaces instead of lines.** The sidebar and the side pane sit on a darker surface; the box, a question and what you said
   sit on a lighter one, with half a line of padding drawn in half blocks (`▄ ▀`). A terminal without them (`$TERM` dumb) gets
   whole lines, and 16 colours keep the terminal's own background.
3. **Home.** The TUI starts on it: how many tasks need you, each question on a card with its answers by number, then what
   works, waits and finished. It has its own keys and is drawn from the list's rows alone, so nothing is loaded for it. `g o`
   opens it (`h`, the obvious letter, is Repo history's, and no letter moves).
4. **The sidebar lists tasks under their project**, a line each, as the app's does; Pinned leads, For later follows, Settled
   and Archived stay folded at the bottom. Your order of the projects (`runtime.projectOrder`) counts. `K` and `J` move a task
   among the ones it's drawn with, or a press could change nothing you see. The agent's name left the row for the box, except
   on a wide list.
5. **The box says what it goes to**: agent, model, computer and how much it may do. Over it is a line on what caps or holds the
   task (first, so a short line never drops it), the goal, the pull request, the helpers and how worn the thread is; under it
   are the keys that work where you are. The status bar is gone and what it said is in one of the three, but for `● live`: a
   wisp that doesn't answer has its own line at the top and a word under the box, and one that does goes without saying.
   `StatusLeft`, `StatusRight` and `TaskHeader` inputs still draw, in the box and on the line over it.
6. **The box writes to what's on the screen.** On Home and on New task it starts a task, whatever the cursor is on, and that
   text is a draft of its own. New task lasts while its box has the focus, so no key acts on a page it covers.
7. **Merging from Home names every pull request.** `ship.merge` merges all of a task's open ones; Home offers it when each is
   ready, and asks with their numbers.
8. **The app's words**: *Settled* for a done task, *For later* for a saved one. `L` saves a task for later: the app could and
   the TUI couldn't.

## What was considered

- **One column with no sidebar** (B). The calmest, and it hides the other tasks, which is what a terminal's width is good for.
- **A work desk** (C): each question answered from the sidebar. Fast, and dense: the list got the attention the task should.
- **The palette in `packages/tokens`**. The web page draws from it and keeps its own look; a second set there for one reader is
  what a test does with less.
- **Moving Repo history off `g h`** so Home could have it. People have that key in their fingers.

## Consequences

- `crates/wisp/src/tui` has three more files: `rail.rs` (sidebar), `home.rs` and `dock.rs` (the box and what's around it).
- `Hit` maps Home's rows, and the sidebar's places are clicked as `§nav:<place>`.
- The tasks' total left the sidebar; Home counts what needs you, works, waits and finished.
- While a task runs the screen is drawn when a spinner turns, ten times a second, not on all 60 frames.
- A plugin's view, input or block needs no change. One that drew on `surface` or `bg2` sits on the new shades.
