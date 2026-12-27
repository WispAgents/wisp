# ADR-0297: A call from any app

- Status: accepted
- Date: 2026-12-27
- Source: owner, 2026-12-27: "let's make it possible to do a call from the menu and from the shortcut". Shown two mocks
  (`design/mockups/call-anywhere`), the owner chose the buttons with the key
- Extends: ADR-0274 (a new task from any app), ADR-0242 (a call with the agent), ADR-0268 (a call's window leaves the app)
- Changes: ADR-0275 §3, while *Start a task from any app* is on: ⌥C is wisp's with no call too

## Context

A task starts from any app; a call started only in wisp, though its window has been over the other apps since ADR-0268.

## Decision

1. **The menu bar's window and ⌥W's box each have a Call button**, while calls are on and you're on none.
2. **⌥C starts a call from any app, without the box**, when you're on none. During a call it hides the call's window and brings
   it back, as before. In front of the call it types its letter.
3. **It calls the agent, in the project and on the computer, that New task has picked**: those the box shows.
4. **You stay in the app you're in.** The call's window comes over it, and wisp's own keeps its page; the call is in Calls. With
   *Keep a call over your other apps* off, wisp comes to the front with it, or nothing would show the call.
5. **From the box, its pictures go on the call** (ADR-0269), so the agent sees what you were looking at. Its words stay in it for the
   next time. ⌥C with the box open does the same as its button. ⌥C alone takes no picture.
6. **A call that couldn't start says why at the bottom of the screen**, as a task does.
7. **No new setting**: it's under *Start a task from any app* (off by default), and it needs calls to be on.

## Where

| | |
|---|---|
| macOS | yes |
| Windows, Linux | not yet, as ADR-0274 |
| iPhone, Android, browser, `wisp tui` | no: there's no app to be over, or no calls |

Rejected: buttons only. A call is meant to be quicker than typing, and would have taken a key and a press.

## Consequences

- While the setting is on and you're on no call, ⌥C no longer types its letter in other apps, and pressed by mistake it opens the
  microphone: the call's window shows it, with End.
- If another app has ⌥C, the buttons don't show it, and work.
- No new dependency, wire message or permission.

## Tests

`apps/native/src/anywhere.rs`: a call takes the picture and leaves the words, and all that's under them fits. `apps/native/src/afloat.rs`:
when the key is held, and that a call that fails says so.

Pictures: `design/mockups/built-anywhere-{box,menu-bar}-{light,dark}.png`, as the app draws them.
