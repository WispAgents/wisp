# ADR-0165: the phone apps' page transitions follow the platform, through View Transitions

- Status: proposed
- Date: 2026-12-04
- Source: the owner asked for animations on navigation in the mobile app, each navigation thought through, following
  best practices (2026-12-04). Extends ADR-0065 (phone apps are native shells on the kit) and fills in
  `design/mobile.md` §A's *Motion* bullets. Spec: `design/mobile-motion.md`; mock: `design/mockups/mobile-motion.html`.

## Context

The phone apps animate sheets, dialogs and swipe rows, but a page change (list → task, Back, a destination, the next
task) swaps at once. `design/mobile.md` already names M3 *emphasized* page motion and HIG springs, with no numbers and
no code. The platform's `onBack(BackEvent)` seam (predictive Back, edge swipe) is typed but nothing uses it.

## Decision

1. **One kind per navigation**, derived by a pure function of the nav state before and after (`forward`, `back`,
   `step-next`, `step-prev`, `tab`, `none`), in `packages/shell`. Features never pick motion.
2. **The kit draws each kind in the platform's own way** (`design/mobile-motion.md`'s table): M3 shared axis X /
   fade through on Android; UIKit push/pop, a pager step, instant tabs on iOS; a 150 ms cross-fade under reduced
   motion. CSS lives in `packages/ui/src/css/platform/{android,ios}-motion.css`, loaded only once the switch is on, so
   neither the browser's nor the phone's first screen grows.
3. **Through the View Transitions API** with types, feature-detected; without it the page swaps at once. No new
   dependency.
4. **Back by gesture scrubs the Back transition** (paused, `currentTime` from the gesture's progress). The Android
   app sends predictive Back's progress through the existing `wisp-back` event.
5. **Off by default** behind Settings → General → *Animations* (`shell.motion.pages`, a device setting: the
   shell's keys are `shell.*`; D-0023) until the owner turns it on.
6. **The navigation store hands its writes to the transition** (`Navigation.setTransition`, additive): `nav()` answers
   the new state before the write, follow-ups join the waiting transition, and a navigation made during the write lands
   in the same new page, so one tap is one transition.
7. **`tools/check`'s platform-scope rule** accepts the look root's own view-transition pseudo-elements and descendants
   under `:active-view-transition-type()`, still scoped to the look (`:root[data-platform='<look>']`).
8. **Page motion values cite their spec and stay off the first screen** (ADR-0138's budget). Android's 30 dp shift is
   the token `--page-shift`; its 300 ms and emphasized curve are the look's `--dur-medium` and `--ease-emph`. iOS's
   values (33 %, 540 ms, the UIKit curve, the 10 % dim) are declared on the root's view-transition pseudo-elements in
   `ios-motion.css`, which loads only once the switch is on.
9. **Overlays move the same way, behind the same switch.** Menus, dropdowns and popovers open from their anchor
   (M3 scale-Y, HIG spring). Every overlay leaves through a copy: the kit's `leave(el, kind)` clones it (and its
   positioner) into `<body>`, inert, `aria-hidden`, without ids, and the look's motion sheet plays its exit. The real
   overlay unmounts at once, so focus return, dismiss layers and Zag's state machines are unchanged, and nothing waits
   on an animation. A dialog drawn as a sheet leaves as a sheet.

The owner picked shared axis X for Android's list → task (2026-12-04). Back by gesture (decision 4) needs the Android
side to send predictive Back's progress and is built in its own PR.

## Places it reaches (ADR-0040)

The phone apps only. The browser, Home Screen web app, desktop app, TUI and CLI are unchanged.

## Edge cases

- A tap during a transition: the running one skips to its end, the new one starts (View Transitions do this).
- Back while a sheet is open closes the sheet (its own animation), not the page.
- A container transform whose row has scrolled away or been removed falls back to the shared axis.
- Deep link, notification, cold start, URL restore: `none`.
- Two navigations in one frame (an Open on a toast that closes an overlay and opens a task): one transition, the
  outermost kind.
- Animations off in the system (animator scale 0, iOS Reduce Motion): reduced-motion path or none.

- An overlay closed while its copy is still leaving and opened again: the new one draws over the copy, which is
  inert and gone within 700 ms.
- An overlay that is already hidden or has no size (closed by its own unmount at teardown) makes no copy.

## Consequences

- Every page change costs one snapshot of the old page; the tap → frame budget (ADR-0011) is checked with it on.
- iOS before 18 gets no page transitions (no View Transitions in WKWebView).
