# ADR-0211: A task in a window of its own (Undock)

- Status: proposed
- Date: 2026-12-12
- Source: owner, 2026-12-12: "let's implement undock, which will open a task in a separate window". Extends
  ADR-0182's window of its own (a side pane, `?window=side`) to a whole task.

## Context

ADR-0182 gave Design mode's stage a window of its own: the same app at the pane's address with `?window=side`, which
the desktop app makes a second Tauri window (`main.rs` `on_new_window`) and a browser a popup. People watching several
agents want the same for a task: one task on a second screen while the main window goes on with the list.

## Decision

1. **The address.** A task's own window is the app at the task's address with `?window=task` (`taskWindowUrl`): the
   task, and the side pane beside it if that task was the one open (its Changes or Shell go with it). Opened by
   `window.open` under the name `wisp-task-<key>`, so Undock again brings that window forward rather than a second one.
   The desktop app makes it a Tauri window like any wisp popup (no Rust change); a phone opens no windows
   (`canPopOut`).
2. **What it draws.** The ordinary frame (`App.tsx`), with no crew rail, the task list always hidden and none of the
   list's head (its fold button would do nothing): the task's head, chat, composer, side panes, dialogs and ⌘K work as
   in the main window, and the head's ✕ closes the window. It is a popup with the system's title bar, so the Mac app's
   traffic-light room isn't kept. The shell says so with the additive `ShellContext.taskWindow`.
3. **It stays itself.** Navigation writes addresses from the place only, so the web entry keeps `?window=` on every
   address it pushes (`keepWindowFlag`): a reload is the same window. Such a window never saves its place as the one
   `/` comes back to (`ClientOptions.savePlace: false`, additive): the main window reopens where it was.
4. **Where it's offered.** Three ways in, one act (`frame/task-window.ts`), desktop and browser, never a phone:
   - *Open in › New window* in a task's menus (the row's right-click and the open task's More, one extension,
     `shell.row.window`);
   - **⇧W** on the open task, else the row picked with J/K (added to `BUILT_IN_KEYS`); in a task's own window ⇧W docks;
   - **dragging a list row out of the window**: the kit's `withDragOut` rides on the row's own drag (`reorderable`)
     instead of a second one. A drop inside the window stays the list's (a reorder, or nothing), so sorting is
     untouched; only a drag that ends past the window's edge with nothing taking it (`dropEffect` `none`) opens the
     window (`endedOutside`: the page point past the edge, or Firefox's 0,0 with the screen point past it). Rows that
     don't reorder (Done, a sub-row, a section of one) become draggable for this alone.

   Undocking the task open in the main window sends the main
   window Home, so it isn't shown twice. In the task's own window that entry is *Open in › Main window*
   (`shell.row.dock`): a `BroadcastChannel` (`wisp.task.dock`) tells the main window to open the task, and the window
   closes.

## Consequences

- Both windows are full clients of the same origin: they share IndexedDB, drafts and the sync, so a reply typed in one
  shows in the other. Closing the task window loses nothing.
- Reaches: the desktop app and the browser. The phone apps and the TUI have no windows; an agent or the CLI has
  nothing to undock (the task's page address, `wisp open`, already opens it anywhere). Marked UI-only.
- A browser opens a popup only within a user gesture: a drag that lasts longer than the browser allows (Chrome: about
  5 s from the press) is refused, and says so ("allow pop-ups for wisp"); the desktop app makes its own windows.
  Escape pressed while the pointer is outside the window ends the drag the same way as a drop there, and undocks.
- The main window doesn't track which tasks are undocked (Design mode's `dock.ts` does, for its stage): a task can be
  open in both windows, which is harmless.
