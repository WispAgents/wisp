# ADR-0271: A new task from any app

- Status: accepted
- Date: 2026-12-27
- Source: owner, 2026-12-27: "i want wisp to be available anytime from anywhere and i don't want to go back to the app to
  start a new task". On the window's picture: "attach by default and user can remove it"
- Extends: ADR-0268 (a window of the app's own over the others), ADR-0220 (wisp's own voice), ADR-0040 (meet users where they work)

## Context

A task starts in the app, from a chat channel, in Chrome (ADR-0191) or in a terminal. In an editor, a design tool or a
document you had to leave for wisp, and say there what you were looking at.

## Decision

1. **⌥W opens a small New task box over the app you're in.** It has the keyboard without the other app losing its place: Enter
   starts the task, Esc or the key again closes the box, and you're where you were. Nothing has to be selected.
2. **A picture of the window you were in is attached by itself**, with ✕ to take it off. Only that window is in it, never the
   box. Its + adds the whole screen or a part of it; a picture or files can be pasted.
3. **Held, the key listens.** Letting go starts the task with what you said. It's Dictate's voice, on the computer wisp runs on.
4. **The box has words and files of its own.** What's half written in the app stays, and the app doesn't change page. Closed,
   the box keeps its words for the next time and drops its pictures. A task that's refused puts its words back.
5. **It goes to the project and agent New task has picked.** The box says which, and the project can be changed there.
6. **wisp is in the menu bar**, with how many tasks need you. Pressed, it shows them as Home does, with their answers right there,
   then what's working and a line that opens the box. Pressing a task brings the app to it.
7. **Off by default**: Settings, General, *Start a task from any app* (`runtime.anywhere`). While it's off the app holds no key and
   isn't in the menu bar.

## Where

| | |
|---|---|
| macOS | yes |
| Windows, Linux | not yet: the setting isn't shown |
| iPhone, Android, browser | no: they have the share menu and wisp for Chrome |

## What it asks of the system

- The key is a Carbon hot key: it needs no permission, and the app hears no other key. If another app has it, wisp says so.
- The picture needs Screen Recording. Without it the box opens as usual with no picture, macOS asks once, and the box has a
  button to the page where it's allowed.
- The picture is taken by macOS's `screencapture` into a temporary file, deleted as soon as it's read. Like any attachment it
  goes to the agent's model provider, which is why the box shows it before you press Enter.

## Consequences

- No new dependency or wire message; one setting. The `unsafe` lines are in `apps/native/mac`.
- The app has to be running. On a Mac closing its window leaves it running; quitting it doesn't.
- The text you've selected isn't read: that needs the Accessibility permission, for something the picture already shows.

## Tests

`apps/native/src/anywhere.rs`: its words and files are its own, a late picture of a closed box is dropped, closing keeps the words,
what `screencapture` is
told, that Enter waits for the picture to be up, and how tall the menu bar's window is.

Pictures: `design/mockups/built-anywhere-{box,menu-bar}-{light,dark}.png`, as the app draws them.
