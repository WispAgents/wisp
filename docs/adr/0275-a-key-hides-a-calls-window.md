# ADR-0275: A key hides a call's window and brings it back

- Status: accepted
- Date: 2026-12-27
- Source: owner, 2026-12-27: "the floating call window should be able to be hidden, but i dont know how we will give the user the
  posibility to bring it back". Shown three mocks, the owner chose the key
- Extends: ADR-0268 §4 (✕ hides it), ADR-0274 (a key that reaches the app from any other)

## Context

✕ on a call's window hid it for the rest of the call. The way back was a button in the window inside wisp, so from your editor
you had to leave for wisp to find it.

## Decision

1. **⌥C hides the call's window, and again brings it back** where it was, from any app and without leaving it. ✕ still hides it, and
   ⌥C brings that back too. The call goes on.
2. **Hidden, a line at the bottom of the screen says so for 4 seconds**: "Call hidden. ⌥C brings it back". It takes no click and no
   keyboard. After that nothing of the call is on the screen.
3. **The key is wisp's only while a call is away from you**: its window is out, or you hid it. ⌥C types a letter on many
   keyboards, so it does that again with the call in front of you, with no call, and with *Keep a call over your other apps* off.
4. **If another app has the key**, the line says the call goes on inside wisp, where the button that puts it back still is.

## Where

| | |
|---|---|
| macOS | yes |
| Windows, Linux on X11 | no key yet: ✕ and the button inside wisp, and the line says that's where the call is |
| Linux on Wayland, iPhone, Android, browser | no window on the desktop to hide |

Rejected: a tab at the edge of the screen (always in sight, which is what hiding is meant to end), and the call in the menu bar
(only on a Mac, and lost behind the notch when the bar is full).

## Consequences

- A helper's question while the window is hidden isn't on the screen.
- `wisp-mac`'s hot key now holds more than one key, told apart by its id. No new dependency, setting or wire message.

## Tests

`apps/native/src/afloat.rs`: when the key is held, that hiding says so and bringing back stops it, and that both wordings fit.

Pictures: `design/mockups/built-call-hide-{light,dark}.png`, as the app draws them.
