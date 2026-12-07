---
name: wisp-design
description: See and drive the app you're building the way the user does, through wisp. A web app in a live preview (wisp_preview), or a mobile app on an iOS Simulator, Android emulator or Android phone (wisp_device): screenshots, the screen's elements, taps, swipes, typing, dark mode, location, test pushes, permissions, deep links and logs. Use it after a UI change to check it yourself, when the user asks you to try, test or show the app, or to reproduce a bug on a device.
---

# wisp-design: look at the app, then show the user

wisp's Design mode puts the app beside the chat. The user sees what you see, pins what should change, and their
notes come back to you as their next message, with the element they pinned and a screenshot. Two MCP tools drive
it. Both answer in words, and both say so when the user hasn't switched the feature on.

## A web app: `wisp_preview`

- `action: "run"` starts the folder's dev server (or pass `command`). `attach` with `port` shows a server that's
  already running.
- `action: "open"` with `path` and a one-line `note` puts a card on the task. The user clicks it to see the page.
  Use it after a UI change worth seeing.
- `go`, `reload` and `size` (`phone`, `tablet`, `desktop`, `390x844`) change what the preview shows.
- `logs` reads the page's console errors and failed requests. Read them before you call a change done.

## A mobile app: `wisp_device`

A device is an iOS Simulator (`ios:<udid>`), an Android emulator or phone (`android:<serial>`), or an emulator that
isn't running (`avd:<name>`). Leave `device` out to use the one this task shows, or the only one that's on.

1. **Find and show one.** Use `list`, then `show` with `device`. `show` boots the device, starts its stream and
   puts it on the task's Design stage, where the user watches you work.
2. **Look.**
   - `screenshot` saves a PNG. Open the file at the path it gives to see the screen.
   - `ui` lists the screen's elements, one line each: `Button "Sign in" #login at 20,600 350×44`.
   - Prefer `ui` for finding what to touch, and `screenshot` for judging how it looks.
3. **Act.**
   - `tap` with `label` (an element's words or `#id` from `ui`), or with `x`,`y`. Add `ms` for a long press.
   - `swipe` goes from `x`,`y` to `x2`,`y2` (`ms` is its duration). Scroll a list this way.
   - `type` with `value` types into the focused field. Tap the field first.
   - `key` with `value` presses `Enter`, `Backspace`, `Tab`, `Escape` or an arrow.
   - `button` with `value` presses `home`, `back` (Android), `lock`, `volumeUp` or `volumeDown`.
   - Places are in `ui`'s units: points on iOS, pixels on Android. A screenshot is often 2–3× larger; its answer
     gives the scale.
4. **Set the scene.**
   - `appearance`: `light` or `dark`.
   - `rotate`.
   - `location`: `lat,lng`. On Android this works only on an emulator.
   - `push`: a JSON payload, `{"aps":{"alert":{"title":"…","body":"…"}}}`, with `app`. On Android it shows as a
     notification.
   - `permission`: `grant`, `revoke` or `reset`, with `app` and `service` (`camera`, `location`, `photos`, …).
   - `url`: a link or a deep link.
   - `launch` with `app`. `apps` lists the installed apps.
5. **Debug.** `logs` gives the device's recent errors, or one app's log with `app`.

After each step, check the result (`ui` or `screenshot`) before the next one: taps land while the app is still
animating. Never claim a screen looks right without having looked at it.

- `ui` names what's in front, a system dialog included ("isn't responding", a permission prompt). Answer it with a
  `tap` on its button before going on.
- On Android, `ui` can't read a screen that never settles (a blinking caret in a web view). Close the keyboard with
  `key` `Escape`, or use `screenshot`.

## When you're done

Leave the device or page on the stage and tell the user what to look at. They can pin what's still wrong, and
their notes arrive as your next message.
