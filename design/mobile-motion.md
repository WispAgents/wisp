# Phone navigation motion

> Written for the older web app, which is gone (ADR-0259): the rules here still hold, the file paths don't. The app is
> `apps/native`.

How every navigation in the phone apps moves, on Android (Material 3) and iOS (HIG). It fills in the one-line
*Motion* bullets of `design/mobile.md` §A (Android, iOS) with numbers, one row per navigation. The live mock is
`design/mockups/mobile-motion.html` (both phones side by side, slow motion, reduced motion, the drag-to-Back handle).
The browser and the Home Screen web app keep v1's motion (Part B of `design/mobile.md`); nothing here reaches them.

## Rules

1. **Motion says where you went.** Deeper goes right/in, Back comes left/out, a sibling (next task) slides the way it
   lies, a peer (a destination) neither: it fades. The same navigation always moves the same way.
2. **The platform's own transition, not ours.** Each row below is what a native app on that platform does, with the
   platform's numbers. Features don't pick motion: the kit draws it from what the navigation *is* (`forward`, `back`,
   `step`, `tab`, `sheet`, `none`).
3. **Within one frame** (ADR-0017): the transition starts on the tap's frame with the new page's skeleton; it never
   waits for data. A tap during a transition ends the running one at its end state and starts the next.
4. **Interruptible Back.** Back by gesture is the Back animation paused and driven by the finger; letting go past
   half (or flicking) plays it on from where it is, before half reverses it.
5. **Nothing animates without an origin.** Cold start, a deep link, a notification tap and a restored URL draw the
   page at once.
6. **Reduced motion** (system setting): every page change is a 150 ms cross-fade. No slide, no scale, no parallax.
   Still a change you can see (Chrome's guidance: reduce, don't remove).
7. **Cheap to draw:** only `transform`, `opacity` and `clip-path` animate (compositor-only); never width, height or
   layout. 0 long tasks during a transition on a 4×-throttled CPU (ADR-0011's tap → frame budget).

## Each navigation

| Navigation | Android (M3) | iOS (HIG) |
|---|---|---|
| **Destination** (Tasks · Crew · Stuff · Computers) | *Fade through*: old page fades out 90 ms (emphasized accelerate), new fades in 210 ms (emphasized decelerate) scaling .92 → 1. The bar's pill indicator slides/fades 200 ms. | **No transition** (UITabBarController swaps at once). Reselecting the current tab pops to its root (animated pop). |
| **List → task** | Pick: **A** *shared axis X* (new page in from +30 dp fading in after 30 %, old out to −30 dp fading out by 35 %, 300 ms emphasized), or **B** *container transform* (the page grows out of the tapped row's box, clip-path from the row to full screen, corner 12 → 0, 450 ms emphasized; the list fades under it). | **Push**: new page in from the right edge (100 % → 0), old page to −33 % under a 10 % black dim, a soft shadow on the new page's left edge. 540 ms, `cubic-bezier(.32,.72,0,1)`. Back button title cross-fades. |
| **Back** (button, system Back) | The same reversed (B: shrinks back into its row, 400 ms; if the row has scrolled away, A's shared axis instead). | **Pop**: the reverse of push. |
| **Back by gesture** | **Predictive Back** (Android 14+): the page scales 1 → .9, shifts up to (width/20 − 8) dp toward the gesture, corners round to 28 dp, the page under it shows; commit: it fades out while shrinking to .88 (200 ms accelerate); cancel: springs back (250 ms decelerate). | **Edge swipe**: the page follows the finger 1:1, the page under it from −33 % and dimmed; release plays the pop on from there (or reverses). |
| **Task → Changes, Terminal, PR, Preview, a file** (side panes as pages on a phone) | Shared axis X forward / back. | Push / pop. |
| **Next / previous task** (swipe, ‹ ›, j/k; replaces, no history) | Shared axis X in the step's direction (next = forward, previous = back). | Both pages slide together a full width (a pager), 400 ms, same curve. During a swipe they follow the finger. |
| **New task** | *Container transform*: the extended FAB grows into the New task page (500 ms, over the list); Back shrinks it into the FAB (300 ms). | **Sheet** (large detent): slides up on a spring; the page behind scales to .92 and rounds its corners (iOS card sheet). |
| **Sheets, pickers, the PR card, task setup** | Bottom sheet up 400 ms emphasized decelerate, down 200 ms emphasized accelerate; the scrim fades with it; drag follows the finger. | Spring up and down (`--spring-smooth`); medium-detent sheets don't scale the page behind. |
| **Dialogs** | Fade + scale .9 → 1, 300 ms decelerate (already in the kit). | Fade + scale 1.1 → 1 (alert), spring. |
| **Menus** | Fade + scale-Y from the anchor, 150 ms. | Context menu grows from its source, spring. |
| **Settings list → a setting's page** | Shared axis X. | Push. |
| **A picture opened from a block** | Container transform from the thumbnail (both platforms, `view-transition-name` on the thumbnail and the viewer's image). | |
| **Cold start, deep link, notification tap, URL restored** | None. | None. |

Durations stretch with the system's animator scale (Android *Animator duration scale*, a slow-animations setting) and
are 0 when the system turns animations off.

## Sources

- M3 transition patterns (container transform, shared axis, fade through; fade through scales 92 % → 100 %; the
  emphasized and standard curves and durations): [material.io: the motion system](https://material.io/design/motion/the-motion-system.html),
  [Material Components Android: Motion](https://github.com/material-components/material-components-android/blob/master/docs/theming/Motion.md),
  [Material Motion codelab](https://developer.android.com/codelabs/material-motion-android).
- Predictive Back (exit scale 100 → 90 %, max shift (w/20 − 8) dp, fade done by 35 % of the commit):
  [Android: predictive Back design](https://developer.android.com/design/ui/mobile/guides/patterns/predictive-back),
  [support animations](https://developer.android.com/guide/navigation/custom-back/support-animations).
- iOS push/pop numbers, the closest published port of UIKit's transition (540 ms, `cubic-bezier(.32,.72,0,1)`, under
  page at −33 %, opacity/dim, edge shadow, swipe-back near-linear):
  [Ionic `ios.transition.ts`](https://github.com/ionic-team/ionic-framework/blob/main/core/src/utils/transition/ios.transition.ts)
  and [ionic-framework#28302](https://github.com/ionic-team/ionic-framework/pull/28302) (UIKit itself uses a spring;
  the curve approximates it). Interrupted push is never cancelled, pop can be:
  [WWDC24 10145](https://developer.apple.com/videos/play/wwdc2024/10145/).
- View Transitions (types for direction, `:active-view-transition-type()`, feature detection, `skipTransition`,
  `hasUAVisualTransition`, reduced motion): [Chrome: same-document view transitions](https://developer.chrome.com/docs/web-platform/view-transitions/same-document),
  [MDN](https://developer.mozilla.org/docs/Web/API/View_Transition_API).
- A Capacitor plugin doing the same with forward/back/root directions, for comparison:
  [@capgo/capacitor-transitions](https://www.jsdelivr.com/package/npm/@capgo/capacitor-transitions).

## How it's built (ADR-0165)

The owner picked **A** (shared axis X) for Android's list → task on 2026-12-04; the container transform is the New
task FAB's and a picture's.

- **The kind:** `packages/shell/src/frame/nav-motion.ts` (pure, `test/nav-motion.test.ts`) reads it from the nav state
  before and after: deeper = `forward`, shallower = `back`, another task at the same depth = `step-next` / `step-prev`
  by the list's order, another destination = `tab`, anything else (overlays, the side sheet, the split layout, a resize)
  = `none`. Features never see it.
- **The write:** `@wisp/client`'s navigation store hands each write of what's open to `setTransition`'s function; until
  the transition captures the old page `nav()` already answers the new state, follow-up navigations join the waiting
  transition and navigations made while it writes land in the same new page (`test/nav-transition.test.ts`).
- **The look:** the kit's `pageTransition(kind, update)` (`packages/ui/src/motion/page-motion.ts`) starts a root view
  transition typed with the kind; `css/platform/android-motion.css` and `ios-motion.css` draw it: Android from
  the token `--page-shift` (30 dp) with the look's `--dur-medium` and `--ease-emph`, iOS from `--page-shift`, `--page-dur`,
  `--page-ease` and `--page-dim` declared in its motion sheet (they'd cost the first screen as tokens). Without View Transition types (iOS before 18) the page swaps
  at once. The sheets load only once the switch is on.
- **Overlays** (menus, dropdowns, popovers, sheets, dialogs, the context menu, tooltips): they open the platform's way
  from where they're anchored (Zag's `--transform-origin`): Android scales Y from .8 over `--dur-medium` emphasized
  decelerate, iOS grows from .6 on `--spring-snappy`. They leave the way they came. The overlay is unmounted (or hidden)
  at once, so its focus, layers and dismiss stay exactly as before, and `leave()` (`packages/ui/src/motion/leave.ts`)
  lays an inert, id-free copy where it was, which plays the look's exit and is removed on `animationend` (700 ms at
  most). Android: a sheet goes down 200 ms emphasized accelerate, a dialog and the scrim fade, a menu or list shrinks
  to .9 and fades. iOS: a sheet goes down on the page curve, an alert and the scrim fade, a menu, list, popover or
  context menu shrinks to .8 and fades. A dialog the look draws as a sheet (the iPhone's confirms) leaves as a sheet.
  The scrim's copy always sits under the surface's. Under reduced motion nothing animates out.
- **Switch:** Settings → General → *Animations* (`shell.motion.pages`, this device, off by default: D-0023), shown only
  in the phone apps; it turns on page transitions and overlay motion together.
- **Back by gesture** (rule 4): `packages/shell/src/frame/back-gesture.ts` (`test/back-gesture.test.ts`) takes the
  platform's Back events (wired by `back-gesture-wire.ts`, which the shell loads with `import()` in a phone look only). When a gesture starts and its Back is a page's (`navMotion` says `back`: a task to its list),
  the kit's `scrubBack(edge, update)` (`packages/ui/src/motion/back-scrub.ts`) starts a root view transition typed
  `back-from-left` / `back-from-right` with the Back navigation as its update, pauses its animations and sets their time
  from the gesture's progress. Android drives the first 70 % (the page shrinks to .9, moves (width/20 − 8) dp toward the
  finger, rounds to `--radius-xl`, the list still under it); letting go plays the rest in at most 200 ms (it fades out
  shrinking to .88). The iPhone's pop follows the finger 1:1, linear, and finishes in at most 250 ms. A cancel plays it
  back in at most 250 ms, `restore`s what was open (history as it was) under the old page's picture, then lifts it. The
  release is the app's Back itself (`boot.ts back()`): the gesture holds Back (`nav.holdBack`) while it runs, so the
  release finishes it instead of going Back twice. Any other Back (an overlay, New task, nothing to go back to) isn't
  scrubbed. Under reduced motion the gesture scrubs a cross-fade.
  - **Android:** `MainActivity`'s `OnBackPressedCallback` sends `handleOnBackStarted` / `Progressed` / `Cancelled` to
    the page as `wisp-back` events (only while the bundle takes Back); letting go is `handleOnBackPressed`, as for the
    button. Predictive Back is on by default from targetSdk 36.
  - **iPhone:** the app's web view has no edge swipe, so the kit's `bindEdgeBack` stands in: a touch starting in the
    24 px left edge zone (the one every other gesture leaves to the system) that moves right is Back; past half the
    width or a flick commits. The shell sends it on as the same `wisp-back` events, and `boot.ts` goes Back on its
    commit. The touch is followed on the element it started on: Back takes that page out of the document, and a
    detached element's touches no longer reach the window.
- **New task** (Android's container transform): the FAB keeps its box on `<body>` when tapped (`rememberOrigin`,
  `packages/ui/src/motion/origin.ts`: `data-grow-from` and the insets `--k-from-t/r/b/l`, only while motion is on).
  The page grows out of it: `clip-path` from the FAB's box and `--radius-lg` to the screen, from the FAB's
  `--primary-container`, over `--dur-long` emphasized, its content showing from 30 %. A CSS animation on the page as it
  mounts, not a view transition: the prompt takes focus in the tap, so the keyboard opens (a view transition's update
  runs a frame later). The stack shows one page, so `Frame` leaves a copy of the list as it was under it (`leave(frame,
  'under')`, z-index −1, held as long as the grow) for it to grow over. Closing to the list (×, Back), `Frame` leaves
  the page inside a bare copy of the frame (`leave(main, 'new-task', frame)`: the look's rules still reach it), and it
  shrinks back into the FAB over `--dur-medium`, its content gone by 30 %. iPhone: New task's sheet slides back down
  on the page curve. Sending a task from it is the task's page transition. Reduced motion: no grow, no shrink.
- **A picture** (both looks): opening an image or video block's picture, or a prompt's attached picture, runs a root
  view transition typed `zoom-in` (`zoomOpen`, `packages/ui/src/motion/zoom.ts`): the thumbnail (`data-zooming`) and
  the viewer's image share `view-transition-name: media-zoom`, so the picture travels from its place to full screen
  while the page cross-fades. Closing (`zoom-out`) lands it back on the thumbnail of the picture on screen (the viewer
  may have been swiped to another). Android: `--dur-medium` emphasized; iPhone: `--dur-long` on the page curve.
- **The navigation bar** (Android): the selected destination's indicator grows out from its centre (`clip-path` from
  40 % wide, `--dur-medium` emphasized decelerate), as M3's does.
