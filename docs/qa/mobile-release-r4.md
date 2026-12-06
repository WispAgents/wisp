# Phone app release QA, round 4 (2026-12-06)

Review only. No product code changed. Build: `fix/mobile-release-r1` at `cd0d24ec`. The APK on the emulator was
installed at 06:37:58, before `d4becc65` (06:38) and `cd0d24ec` (06:49), so I rebuilt it (`cd mobile && npm run build`,
`www/` rebuilt by Vite in the same run) and ran `adb install -r` at 07:05. Device: emulator-5554 (avd wisptest,
Android 16, 1080×2424, 420 dpi), signed in to wisp Cloud as `m0xoo`. iOS look: `mobile/web` preview on :5197 in
Playwright WebKit (390×844, light and dark). Desktop: `npm run dev -- --port 4810 --vite-port 5185 --home
/tmp/r4qa/wisp-home --no-watch` (scratch home). Host load (`uptime`) was 4.4–8.5. Screenshots:
`docs/qa/mobile-release/r4-*.png`. Working files (videos, frames, scripts): `/tmp/r4qa/`.

## Verdict

**Not release-ready yet.** No blockers. Of the round-3 findings, R3-01, -03 (the sheet-open jump), -05, -06, -07 and -11
are fixed. R3-02 is much better. **R3-04 is not fixed.** One new regression on the crew sheet.

Fix these first, in this order:

1. **R4-01 (major): fling on a long list still blanks it.** On the Mac's list (≈325 tasks) the list area is fully
   empty for about 1 s, then half-painted for about 0.6 s. During the fling the main thread runs 99–537 ms long tasks.
   They come from forced layouts in `VirtualList` (the profile names the functions below).
2. **R4-02 (major, regression): Add member opens in three steps.** First the keyboard comes up over the undimmed
   page with no sheet. About 0.5 s later the sheet appears **scrolled down to Start from / Task panel**. About 0.7 s
   after that it snaps to the top. R2-10 is back.
3. **R4-03 (major, check the server first): a running cloud turn shows no steps.** The follow-up turn read *Claude
   Code is working 33s · 0 actions* with no step rows. On the server the agent had already run its command and
   finished speaking in 4.5 s (`stats.ms` 4520). The steps appeared only when I pressed Stop. This may be the cloud
   box's build (alpha.28). Check it against a current server before you call it a phone bug.

Everything else is minor or polish.

## Re-check of R3 and R1-25

| ID | Status | Evidence |
|---|---|---|
| R3-01 Back from a Settings sub-page | **fixed** | Avatar → Settings → Notifications → Back lands on Settings, then Back lands on Tasks. The app stays resumed (`topResumedActivity` is still MainActivity). Avatar → Automations → Back → Tasks. `r4-10-settings-back.png` |
| R3-02 Pulsing dots burn CPU | **mostly fixed** | Both dots now run `steps(5, jump-none)`. On the Mac list with *Mobile app release QA* Working on screen: **185 / 128 / 191** ticks per 10 s (load 7.5), was 548–607. With every animation paused: 94 / 43 / 87 (load 6.0; the live row still updates). The cloud list at rest: 2 / 0 / 2. Still ≈2× the paused cost: check on a real phone. |
| R3-03 Sheet/dialog jump and white band | **partly** | The **open jump is gone**. Recorded at 10 fps: the Stop dialog and the task ⋮ sheet fade in with the header in place, and the status bar and nav dim. **The white band on keyboard close is still there:** for 1–3 frames (100–300 ms) the composer floats mid-screen with white below it, on Back-to-close-keyboard and on Send (`r4-03-keyboard-close-white.png`). Add member: Back to close the keyboard leaves the lower half of the screen white (`r4-03b-crew-keyboard-close-white.png`). The task ⋮ sheet open shows the status bar dimmed for one frame, undimmed for two, then dimmed again (a flicker). |
| R3-04 Fling blank | **not fixed** | See R4-01. About 1 s fully blank and 0.6 s partial (was 1.5 s). |
| R3-05 Changes sheet clipped | **fixed** | The tabs start at x = 8 (*Changes 1*, PR, Shell, Preview, Thread), *Open file…* fits, and the file header is one row: `A R4QA.txt ✎ ⋮ +1`. `r4-09-changes-sheet-fits.png` |
| R3-06 Toast for the task on screen | **fixed** | I tapped the finished notification. The task opened and no *is ready · Open* toast showed (screenshots at 0.6 s and 3 s). |
| R3-07 Unreachable SSH | **fixed** | `me@10.255.255.1`: Add at 07:17:41, *Connecting* until 07:17:56, **Offline by 07:18:01 (≈17 s, was 85 s)**. The row is one line: *Offline · Can't be reached from t…*. Tapping it → Tasks shows *Opening 10.255.255.…* over the cloud tasks, then a toast *Couldn't reach 10.255.255.1* and the title goes back. *Show tasks from* lists it with *Offline*. Note: at 07:18:52 it went back to *Connecting* by itself (a background retry about 50 s later). `r4-08-unreachable-offline.png` |
| R3-08 Add member sheet | **partly** | The colour row now reads *the list's very light tint while you're on their page* (no "rail"). With the keyboard up there is still no handle and no rounded top, and the page shows above the sheet. Opening it is worse: R4-02. |
| R3-09 Step counts | **still open (details below)** | See *R3-09 details*. |
| R3-10 Words and headers | **mostly fixed** | The avatar menu says **wisp Cloud**. The avatar aria-label is *You, Automations, Usage and Settings*. The notification title uses the project (*wisp: R4QA stream test…*, not *wisp-2*). There is no second **+** on the landscape Computers rail. Computer rows are one line at 360 and 412 dp (`r4-07-rows-360.png`). In All computers the Mac's rows name the Mac (cloud rows name no computer, since cloud is Current). Crew's title is larger but still two lines (*Crew / Your cloud wisp*), unlike Tasks. Left over: the notification body still says *Ready for review* (R4-05). The Tasks ⋮ *Select* icon is still a **ticked** checkbox. |
| R3-11 Lone ⋮ on an older answer | **fixed** | After a follow-up, the earlier answer's footer reads `1m 26s $0.32 [Ran 3 commands >] 183 t… ⋮`, with the ⋮ at the end of the line. |
| R1-25 Truncation | **partly** | At 412 dp the Mac's title reads *Mokhless-MacBook-P… ▾*. At 360 dp the task title reads *R4QA stream test: run the …⋮* at 250 ms and *…run the shell …⋮* at 2 s: the ellipsis touches the ⋮ and the text re-truncates after paint (`r4-06-title-touches-menu-360.png`). |

### R3-09 details (for the fixer)

Task `01a249f9dd9d7af49b8f973a1c5d24d6` on the cloud box (project wisp-2, Claude Code 2.1.337, Full auto).

- **Turn 0.** Prompt: *R4QA stream test: run the shell command sleep 40, then write R4QA.txt containing hello, then
  reply done*. Started 07:10:47.5 and ended 07:12:13.8.
  - Status line over time: 0 s *0 actions*, 4 s *0 actions*, 14 s *0 actions*, 38 s *0 actions*. No step rows until
    then.
  - At 44 s: steps *Wait 40 seconds* (red: the foreground sleep was blocked), *Ran 1 command, used 1 tool*, and status
    *Using ToolSearch 44s 3 actions*.
  - At 69 s: *Ran 1 command, used 2 tools*, then *Used 1 tool*, and status *Waiting on 2 background tasks 1m 9s*. Only
    one background command was running.
  - Final: *Ran 1 command, used 2 tools* and *Ran 1 command, used 3 tools* (the step that read *Used 1 tool* while
    running became *Ran 1 command, used 3 tools*). The footer reads *Ran 3 commands*.
- **Turn 1** (follow-up *run sleep 90 as a background command and wait for it, then reply ok*). Started 07:14:36.7
  and stopped 07:15:18.7.
  - Status: *0 s 0 actions*, *4 s 0 actions*, *20 s 0 actions*, *33 s 0 actions*, with **no step rows and no text**.
  - After Stop: *Ran 1 command*, the text *The 90-second sleep is running…*, and *Used 2 tools*. The footer reads *Ran
    1 command* (`r4-11-stopped-steps.png`).
  - The server's turn stats say the model ran for 4.5 s, so the steps existed long before the phone showed them
    (R4-03).

## New findings

### R4-01 · major · android (all phones; worse with a fine pointer) · A fling on a long list blanks it for about 1 s

- **Steps:** Tasks → *Show tasks from* → Mokhless-MacBook-Pro (Working 1, Scheduled 1, Done 323). Run
  `adb shell input swipe 540 1900 540 400 60`. Record with `screenrecord` and look at 8 fps.
- **Expected:** rows are painted the whole way through the fling.
- **Actual:**
  - Frames 10–17 (about 1 s): only the header, the *All projects* chip, the FAB and the nav. The list is empty.
  - Frames 18–24 (about 0.8 s): partly painted, with gaps of one to a few rows.
  - A rAF monitor in the page never saw an empty frame, because the main thread wasn't running frames. The
    compositor scrolled into rows that didn't exist yet.
  - `PerformanceObserver('longtask')` recorded 299, 438, 537, 227, 134 and 99 ms, with rAF gaps of 216–465 ms (load
    5.9).
- **CPU profile of one fling** (`Profiler`, 200 µs sampling, `mobile/www/assets/VirtualList-BiVCQ85U.js`):
  - **271–374 ms self** in `rowWidth()` (`for (const el of rows) … return el.offsetWidth`), called from the
    ResizeObserver callback `measure()`. That's a forced layout per RO pass. It runs because `overlayScrollbars()`
    returns false on this device: `(pointer: coarse)` is true but `(any-pointer: fine)` is **also true** (the
    emulator has a mouse). On a phone with a stylus or a mouse, and on a tablet with a keyboard and trackpad, the same
    happens.
  - **224 ms inclusive** in the scroll handler (`onScroll`: reads `scrollTop`, `clientHeight`, `scrollHeight` right
    after rows were inserted, which is another forced layout).
  - **165 ms** building rows (`S`: row component plus `TaskList` children).
  - 931 ms of `(program)`: native style, layout and paint.
- **Screenshot:** `r4-04-fling-blank.png` (a strip of 46 frames at 8 fps; the blank frames are row 1, col 10 through
  row 2, col 5).
- **Area:** `packages/ui/src/layout/VirtualList.tsx`:
  - `useMeasured` / `rowWidth`: don't read `offsetWidth` inside the RO pass. Use the entry's `borderBoxSize`
    `inlineSize`, or the list box's own RO entry.
  - The `onScroll` reads: cache `clientHeight` from the box RO, and read `scrollHeight` only near the tail.
  - Render a lead window large enough for a fling's distance (`virtual-math.ts` `lead`).
  - Also confirm on a real phone. Without the fine pointer the `rowWidth` cost disappears, but the scroll-handler
    layouts stay.

### R4-02 · major (regression of R2-10) · android · Add member opens keyboard-first, then scrolled to the middle, then snaps to the top

- **Steps:** Crew (empty) → **Add member**. Record at 10 fps. Close it (Back, Back) and open it again: it's the same
  every time. It's worse than the first open in this run.
- **Expected:** the sheet slides up at its top (avatar and Name field), with the keyboard.
- **Actual** (third open, `r4-01-crew-sheet-open-sequence.png` frames 17 / 23 / 28):
  1. About 0.5 s after the tap the keyboard is up over the **undimmed Crew page with no sheet**. The *Add member*
     button shows no pressed state in between.
  2. Then the sheet shows, **scrolled to its lower half** (*Start from* cards, *Task panel* colours, *Next: Their
     job* / *Add to crew*), for about 0.7 s.
  3. Then it jumps to the top: the avatar, *Their name, like Ada*, and the Who/Their job/When/Where & how tabs.
  - The first open in a run took about 0.9 s from tap to the first visible change. That breaks the 100 ms feedback
    rule (`design/feedback.md`).
- **Area:**
  - `plugins/crew/ui/src/editor-load.ts` and `CrewPhone.tsx` (new in `d4becc65`: *Add member opens drawn*).
  - The Name field's `autofocus` / `focus()` runs before the sheet has laid out, so the browser scrolls the sheet body
    to keep the caret in view, then the sheet resets its scroll.
  - Focus after the sheet's open transition, with `preventScroll: true`, and show the sheet (or the button's pending
    state) in the tap's frame.

### R4-03 · major (confirm on a current server) · android · A running cloud turn shows "0 actions" and no steps until it ends

- **Steps:** on Your cloud wisp, send a follow-up to any task that runs a background command and waits (see *R3-09
  details*, turn 1). Watch the task page.
- **Expected:** the step rows and the agent's text stream in as they happen, as on the Mac.
- **Actual:**
  - For 33 s: *Claude Code is working · N s · 0 actions*, with nothing under the bubble.
  - The turn's server stats say the model finished in 4.5 s, with one command and two tools run.
  - After Stop, every step and the text appeared at once.
  - Turn 0 behaved the same for its first 38 s.
  - This is the main thing a user watches on the phone.
- **Screenshot:** `r4-11-stopped-steps.png` (what appeared only after Stop).
- **Area:** first find out whether the cloud box (alpha.28) sends live `turn` events for a running turn (`events_tail`
  shows only `turn.ended` / `task.finished`). If it does, look at the phone's task-page subscription to a remote
  computer's live turn (`packages/shell/src/frame/TaskTurn.tsx`, the run-steps rows, and the sync topic for the
  open task).

### R4-04 · minor · android · Keyboard close leaves a white band for 100–400 ms (rest of R3-03)

- **Steps:**
  - Type a follow-up, then press Back to close the keyboard, or tap Send.
  - Crew → Add member → Back (keyboard closes).
- **Actual:**
  - The composer floats where the keyboard's top was, with white below, for 1–3 frames. Then the page lays out.
  - On the crew sheet, the whole lower half is white for about 0.4 s.
- **Screenshots:** `r4-03-keyboard-close-white.png` (frames 10 / 11 / 12), `r4-03b-crew-keyboard-close-white.png`.
- **Area:** `mobile/web/src/keyboard.ts`: the keyboard inset is dropped when the IME *finishes* hiding, while the
  WebView already has its full height. Paint the page background behind the inset area (the window background is
  white), or follow the IME animation (`WindowInsetsAnimation`).

### R4-05 · minor · both · The finished notification still says "Ready for review", not the answer

- **Steps:** send a task to the cloud, press Home, and wait for it to finish.
- **Actual:**
  - *Watching 1 task on Your cloud wisp* appeared within 5 s of Home.
  - At about 20 s: **wisp: R4QA stream test: run the shell command sleep 40, then write R4…** / **Ready for review**.
  - The title is fixed (it names the project).
- **Cause:** the server's `turn.finished` summary has `preview: ""`, even though the answer is *done — The harness
  wouldn't let…*. The list row shows *Claude Code* for the same reason. The 3 s `PREVIEW_WAIT_MS` wait in
  `plugins/shell-home/ui/src/notify.ts` never gets a preview.
- **Fix:** either fall back to the turn's text (the first line of `presentation` / `text`) in the notifier, or check
  that a current server fills `preview` for markdown-only answers. The cloud box runs alpha.28.
- **Screenshot:** `r4-05-notification-ready-for-review.png`.

### R4-06 · polish · android (emulator, check on device) · A stale "Keep and copy" row stays painted above the task ⋮ sheet

- **Steps:** on a running task open the task ⋮ sheet.
- **Actual:**
  - A copy of the sheet's *Keep and copy* row is painted over the scrim at y ≈ 290 dp, and it stayed for 2 s or more.
  - The DOM has one *Keep and copy*, at its right place.
  - A CDP `Page.captureScreenshot` shows a clean sheet. So it's a compositor tile left over from the sheet's
    slide-in, probably the emulator's software renderer.
- **Screenshot:** `r4-02-stale-sheet-row.png`.
- **Area:** only if it shows on a real phone: the sheet's transform animation in `packages/ui/src/controls/Sheet` /
  `android.css` (`will-change`, a layer that doesn't get invalidated).

### R4-07 · polish · android · Small things still visible

- The *All projects* chip truncates to **All proj… 12** at 360 dp, and to *All proje… 6* at 390 in the preview,
  with half the row free (`r4-06-title-touches-menu-360.png`, left).
- The task title touches the ⋮ and re-truncates after paint (R1-25 above).
- The Tasks ⋮ *Select* item still uses a ticked-checkbox icon.
- Add computer says *open Settings → Machines → Add to your phone*. That matches the desktop's words, but the rest of
  the phone says *Computers*.
- The task ⋮ sheet: the status bar is dimmed for one frame, then undimmed for two, then dimmed (flicker on open).

## Passed (measured)

- **Cold start** (`am start -W` after `force-stop`): TotalTime **1178 / 1046 / 1052 ms** (load 5.2). It lands on
  Computers (MOB-04).
- **Hot resume** (Home → `am start`): **240 / 181 / 143 ms** (load 5.2 → 8.5). No black frame.
- **Idle CPU, ticks per 10 s:**

  | Screen | Ticks per 10 s | Load |
  |---|---|---|
  | Cloud list, nothing running | 2 / 0 / 2 | 4.4 |
  | Mac list, Working row on screen | 185 / 128 / 191 | 7.5 |
  | Same, animations paused | 94 / 43 / 87 | — |
  | All computers, Working row off screen | 13 / 15 / 13 | — |

- **First-time journey (cloud):**
  - New task opened with the keyboard.
  - Send → task page with *working* in ≤300 ms.
  - The stream finished, the answer rendered, and the ⋮ on the latest answer lists *Copy, Agent notes, Restore to
    before this turn, Fork from this turn, Copy turn as Markdown*.
  - **Long-press on the answer** lists *Copy, Comment…, Agent notes, Restore…, Fork…, Copy turn as Markdown, Good
    result, Bad result* (`r4-12-answer-longpress.png`).
  - Follow-up bubble and *working* ≤200 ms after Send.
  - The Stop dialog opened with no jump; *Stopped · Partly done* ≤2 s after confirming.
  - The *1 file +1 −0* chip opened the Changes sheet with the diff in ≤3 s.
  - Back closed only the sheet, then went back to the list.
- **Back everywhere:** the task ⋮ sheet, the answer menu, the long-press menu, the Changes sheet, the Add computer
  keyboard, the Add member keyboard then sheet, *Show tasks from*, the Tasks ⋮ menu, and the Settings sub-page →
  Settings → Tasks.
- **Notifications:** watching notice within 5 s of Home, finished notification at ~20 s with the project in the title,
  tap opens the task with **no toast**. Toasts (*Added 10.255.255.1*, *Couldn't reach 10.255.255.1*) sit above the
  nav and FAB without covering them.
- **SSH:** test computer added, Offline in ~17 s, Remove confirm + removal work.
- **Landscape:** Computers uses the rail with a single **+**.
- **iOS look and Android look, preview (WebKit 390×844, light and dark):**
  - The first screen (Computers), the Tasks list and a task page render with no sideways scroll and no page errors.
  - The iOS turn ⋯ menu lists *Copy, Agent notes, Restore, Fork, Copy turn as Markdown*.
- **Desktop (dev wisp, scratch home, WebKit):**
  - 1440 light and dark: the home screen, the avatar menu, the Settings dialog (General, then Notifications).
  - 390 light and dark: the home screen, the Settings list page, and the Notifications sub-page with ←.
  - No sideways scroll and no page or console errors.

## Not tested, and why

- **The desktop turn menu, VirtualList with real rows, the Changes panel and toasts:** the scratch home has no tasks.
  `cd0d24ec` scopes the row-height variable to touch screens, so it should be unchanged on desktop, but I didn't see
  it with rows.
- **A real phone:** R3-02 CPU, R4-01 without a fine pointer, R4-06.
- **A fresh sign-in, the device code and the first-send permission ask:** the emulator must stay signed in.
- **A successful SSH connect and Scan the code:** no account with a known password, and no camera.
- **A question / ask_user turn (R2-03):** known and accepted; not re-run.
- **Native iOS:** no Xcode.

## State left behind

- **Emulator:**
  - The debug APK built from `cd0d24ec` and installed at 07:05.
  - Signed in as `m0xoo`, with *Your cloud wisp* Current and shown in Tasks. It was on *All computers* when I started;
    I switched to the Mac, then to the cloud.
  - Portrait (`user_rotation 0`), density reset to 420.
  - adb forward `tcp:9233` removed.
- **Test SSH computer** `me@10.255.255.1`: removed.
- **Cloud box task** *R4QA stream test…* (wisp-2, `01a249f9…`): wrote `R4QA.txt` (`hello`) in its worktree, not
  committed. Its follow-up (`sleep 90`) was **stopped**.
- **Servers:** the dev wisp on :4810, Vite on :5185 and the preview on :5197 were all stopped. `/tmp/r4qa/` (scratch
  home, videos, frames, scripts) is left in /tmp. :4800, :5190 and :4477 were not touched.
