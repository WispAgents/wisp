# ADR-0238: menus on a Mac are wide enough to stay on their screen

- Status: accepted (owner, 2026-12-25: "put the fix in wisp in its own PR and merge it")
- Date: 2026-12-25
- Touches: [ADR-0226](0226-a-native-app-in-rune.md) (the native app),
  [ADR-0229](0229-the-same-app-on-the-phone-and-in-the-browser.md) (`phone`, the crate that holds the app's `unsafe`)

## Context

With wisp against the edge between two displays, a pull request's ⋯ menu opened and was gone at once; the ⋯ of a workflow run
under it stayed. A small app with nothing but Rune did the same, and the positions of its windows (macOS 27.2.1, a 1920-point
display with another to its right) showed why. The menu isn't closed. macOS moves it.

A menu's window is 75 points wider than the menu on each side, for its shadow. AppKit keeps the menu 6 points inside the
screen, so 69 points of that window lie on the next display. About 100 ms after it opens, macOS moves some of them by the other
display's origin, here 1920 points left and 61 down, off every screen:

| Menu | Its window | Over the edge | |
|---|---|---|---|
| 131 | 281 | 24.6 % | moved away |
| 183 | 333 | 20.7 % | moved away |
| 204 | 354 | 19.5 % | stays |
| 220 | 370 | 18.6 % | stays |

The limit looks like a fifth of the window. That is read from these four, not from anything Apple says.

## Decision

1. **Every menu the native app opens on a Mac is at least 220 points wide.** It's set in one place, as AppKit says a menu
   opens (`NSMenuDidBeginTrackingNotification`), before its window is made. So it holds for each ⋯, right-click and text menu,
   and for those still to come.
2. **The call is in `apps/native/mac`**, a crate of its own, as `phone` is: `apps/native` keeps `unsafe_code = "forbid"`.
   Its one dependency is `rune-objc`, from Rune's repository at the app's own rev, in the app's lock file already.

## Alternatives

- **Open to the left of the button.** It works too, but the app doesn't know how wide a menu will be.
- **Menus drawn by the app**, as on Linux: they'd lose what the system's do (type to select, VoiceOver, leaving the window).
- **A wider element or title for each menu:** 57 places to remember.

## Edge cases

| Case | What happens |
|---|---|
| One display, or the window away from the edge | The menu is a little wider than its words, nothing else |
| A menu that is wider already | Left as it is |
| A display above or below | Not covered: a short menu against that edge may still be moved, its height isn't ours to set |
| Windows, Linux, phones, the browser | Unchanged: they don't use AppKit |
