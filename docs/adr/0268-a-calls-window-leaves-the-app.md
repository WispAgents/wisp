# ADR-0268: A call's window leaves the app

- Status: accepted
- Date: 2026-12-27
- Source: owner, 2026-12-27: the call window that pops up should "go out of the app itself and show up on the desktop", so it's
  still there in another app, "and of course the user can remove it and keep the call going"
- Changes: ADR-0251 §5, on a computer: the window is no longer "always inside the app"

## Context

A call goes on while you do something else, and that's mostly in another app: the editor, the browser. The call's window
(ADR-0251 §5) stayed inside wisp's, so there you had no Mute, no End, and nothing said a helper was waiting for you.

## Decision

1. **On a computer the call has one small window, on the desktop.** It comes when the call isn't in front of you: you're on
   another page of the app, or the app's window hasn't been the one you're in for 0.4 s (so a menu or Spotlight doesn't
   bring it). It goes when you're back at the call. There are never two: the window inside the app shows only when this one
   doesn't.
2. **It's over your other apps and never takes you out of them.** It opens without the keyboard, and pressing Mute in it
   leaves you in your editor. On a Mac it's on every Space, and over an app that fills the screen. It isn't in the
   taskbar.
3. **It's the same call**: a second window of the same process on the same state (Rune's `SharedWindowSpec`), so there's nothing to keep
   in step. It has what the window in the app has: what the call is about, how long it's been, where it stands, Mute, End and
   the way back, which brings the app to the front. Pulled taller it shows what's said and what's on the call. A helper's
   question makes the low one taller until it's answered.
4. **✕ hides it and the call goes on.** Hidden, it doesn't come back during that call. The window inside the app takes its place, with a button
   that puts it back on the desktop. The next call starts with it again. End is the only thing in it that ends the call.
5. **It's where you left it**, for as long as the app runs. The first time it's in the top right corner of the display your
   pointer is on.
6. **On, with a switch**: Settings, Calls, *Keep a call over your other apps* (`call.desktop`). Off: the window stays inside the app, as it was.

## Where

| | |
|---|---|
| macOS, Windows, Linux on X11 | yes |
| Linux on Wayland | no: an app can't ask to stay over others, or say where it goes. The window stays inside the app |
| iPhone, Android, browser | no: the bar or the window in the page, as before |
| `wisp tui` | has no calls |

Rejected: a window only when you leave the app, with the one in the app kept for its other pages. The same thing would jump
between two places each time you switch.

## Consequences

- No new dependency, wire message or stored state; one setting.
- While you share your screen, the window is on it, as any other.
- Before a wisp that knows `call.desktop`, the setting reads as on.

## Tests

`apps/native/src/afloat.rs`: when it comes, that closing it keeps the call, that only you put it away, and its buttons at every size.
The app's own check drives the real window, unseen (`WISP_NATIVE_QA_HIDDEN`), with the words `call …`, `leave`, `return`, `sink` and `lift`. Pictures: `design/mockups/call-desktop-{light,dark}.png`.
