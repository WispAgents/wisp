# Phone app release QA, round 5: final check (2026-12-06)

Review only. No product code changed. Build: `fix/mobile-release-r1` at `9b23dba9`. The installed APK dated from
08:08:15, and the commit is from 08:14, so I rebuilt it (`cd mobile && npm run build`, which also ran Vite for `www/`)
and ran `adb install -r` at 08:17:34. The bundle contains `virtual-fling` and `sheetFirstFocus`.

- **Device:** emulator-5554 (wisptest, Android 16, 1080×2424, 420 dpi), signed in to wisp Cloud as `m0xoo`.
- **Desktop:** the `apps/web` mock peer (`npx vite --port 5186`) in Playwright WebKit. The scratch `npm run dev` home
  (:4810/:5185) came up, but it had no tasks, and neither the CLI nor `/api/cmd` would take its token (see *Not
  tested*).
- **iOS look:** `mobile/web` preview on :5197 in WebKit.
- **Host load:** 4.4 to 11.3.
- **Working files:** `/tmp/r5qa/`.

## Verdict

**Yes, with known issues.** There are no blockers and no majors.

- R4-02, R4-05 and R4-07 are fixed.
- R4-01 is fixed on the JavaScript side. A blank of about 0.5 s at the start of a fling remains. It lines up with
  native style, layout and raster time, which is the accepted SwiftShader item. Confirm it on a real phone.
- R4-04 is fixed except in one case: the light-theme Add member sheet. That case is minor.
- R3-09 counts are consistent.
- R4-03 (no live steps) did not happen this round: steps and text streamed live.

Nothing must change before release. Fix these when convenient, in this order:

1. **R5-01 (minor):** in light theme, the Add member sheet still shows a white lower half for about 0.5 s when the
   keyboard closes.
2. **R5-02 (minor, pre-existing):** a turn footer can show an empty chip, with only a ›.
3. **R5-03 and R5-04 (polish):** wording after a stop, and a toast for the page on screen.

## Re-check

| ID | Status | Evidence |
|---|---|---|
| R4-01 Fling blanks the list | **fixed (JS); a short native blank remains** | See *R4-01 numbers* below the table. Screenshot: `r5-01-fling-frames.png`. |
| R4-02 Add member opens keyboard-first | **fixed** | See *R4-02 numbers* below the table. |
| R4-04 White band on keyboard close | **fixed except the light crew sheet** | Composer, light: the band is `fdfdfd`, the same as the page, so it can't be seen. Crew sheet, dark: the band is `0f0f0f` against a `0a0a0a` scrim, so it can't be seen. **Crew sheet, light: the band is `fdfdfd` against an `ababab` scrim for 8 frames at 15 fps (about 0.53 s).** See R5-01. |
| R4-05 Notification says "Ready for review" | **fixed** | Follow-up, then Home: *Watching 1 task* appeared within 3 s. At about 40 s: **wisp: R5QA stream test: run the shell command sleep 20, then write R5…** / **R5QA pong received.** (the answer). Tapping it opened the task with no toast. `r5-05-notification-answer.png` |
| R4-07 Small things | **fixed** | The chip reads *All projects 12/14* untruncated. The task title keeps a gap before the ⋮ (*R5QA stream test: run the shell… ⋮*). The Tasks ⋮ *Select* icon is an empty list of boxes. *Machines* in Add computer stays (accepted). |
| R3-09 Step counts | **consistent** | See *R3-09 trace* below the table. |
| R4-03 Live steps on the cloud | **not seen this round** | Steps and text appeared while the turn was running (both follow-ups). The first 31–37 s showed *0 actions*. That is the cloud box's slow harness start, which is accepted. |

**R4-01 numbers** (Mac list, 325 tasks, 3 flings with `adb input swipe … 60`):

- **Long tasks:** 164, 67, 115, 62, 70, 199 ms; then 159, 70, 137, 159, 69, 69, 142 ms; then 135, 80, 128, 125, 99,
  155 ms. **The maximum is 199 ms. In round 4 it was 537 ms, and the sum was about 1.7 s per fling.**
- **CPU profile of one fling:**
  - `rowWidth` and the forced layouts in `onScroll` are gone.
  - JS is about 150 ms in total (row building in `TaskList`).
  - 874 ms is `(program)` (native style, layout and paint) and 142 ms is GC.
- **Frames** at 8 fps (classified by the list area's darkest pixel: rows, placeholders, or blank):

  ```
  RRRRRRRRBBBBPPPBRRRR…
  RRRRRRRRBBBBBPPBRRRR…
  RRRRRRRRPPPBPPBRPRRR…
  ```

  That is 4–5 blank frames (about 0.5–0.6 s) and about 1 s without real rows. In round 4 it was about 1 s blank and
  0.8 s partly drawn.
- A rAF gap of 515–598 ms at the start of the fling lines up with the blank.

**R4-02 numbers** (CDP event log, 5 opens):

| Event | Time after the tap |
|---|---|
| Dialog in the DOM | 52–105 ms |
| First frame, sheet sliding in from below | 73–157 ms |
| Name field focused | 542–665 ms, after the slide |
| Keyboard up | 1.5–1.8 s (emulator IME) |

- In the recording, the sheet appears at its top with no scroll jump and no snap.
- The first Back closes only the keyboard. The second closes the sheet.

**R3-09 trace:**

- **Turn 0:**
  - While running it showed *Ran 1 command · Wait 20 seconds · 1 action*, then *Ran 2 commands · 2 actions*.
  - At the end it showed *Ran 2 commands* (Wait 20 seconds, Write hello to R5QA.txt). The footer said *Ran 2
    commands*.
- **Turn 2:**
  - It showed *Wait 60 seconds* (blocked), then *Ran 1 command, used 2 tools* (Wait 60 seconds in the background,
    ToolSearch, Monitor).
  - The status said *4 actions*, which is the 4 rows.
  - *Waiting on 2 background tasks* is correct: the sleep and the Monitor.
- **Desktop mock:** *Read 1 file, used 1 tool · 2 actions*.

## New findings

### R5-01 · minor · android, light theme · Add member: the lower half goes white for about 0.5 s when the keyboard closes

- **Steps:** light theme → Crew → **+** (Add member). Wait for the keyboard, then press Back.
- **Expected:** the strip the keyboard leaves takes the scrim's tint, as it does in dark theme.
- **Actual:**
  - For 8 frames at 15 fps the area below the sheet is `#fdfdfd`, while the scrim above it is `#ababab`.
  - In dark theme the same strip is `#0f0f0f` against a `#0a0a0a` scrim, so it can't be seen.
  - The composer case is fine, because the page itself is `#fdfdfd`.
- **Screenshot:** `r5-02-crew-keyboard-close-white.png` (frames 20–27).
- **Area:** `mobile/android/.../Bars.java`. The WebView is now see-through (`webViewBackground()`), but the decor
  colour behind it is still the page colour while a sheet's scrim is up. The comment there says *a scrim's tint while
  a sheet or dialog is up*, but in light theme that isn't what happens. Set the decor (window background) to the
  scrim-tinted colour while an overlay is open.

### R5-02 · minor (pre-existing) · android and ios looks · An empty "›" chip in a turn's footer

- **Steps:** cloud task *R3QA name choice*. Look at its first turn (the ask_user question turn): `1m 43s $0.25 [ › ] 579
  tokens`.
- **Actual:**
  - The chip `tb-acts` holds one act: `tb-n` = *Activity*, `tb-w` = `""` (no title).
  - On the phone, `tb-n` is `display:none` and only `tb-w` shows. So the chip is a bare chevron (37 px wide).
  - Tapping it opens the activity.
- **Screenshot:** `r5-03-empty-activity-chip.png`.
- **Area:** `packages/ui/src/app/TurnView.tsx:275`, and `android.css:1671` / `ios.css:1653`. When `a().title` is
  empty, fall back to `a().text`, or give the act a title where it is built.

### R5-03 · polish · both · A stopped turn says "Background work finished, wrapping up"

- **Steps:** follow-up *Run sleep 90 as a background command and wait for it*. Stop it 38 s in.
- **Actual:**
  - After *Stopped · Partly done*, the last step row reads *Background work finished, wrapping up*. The background
    sleep was killed, not finished.
  - A finished turn shows the same row. There it is correct.
- **Screenshot:** `r5-04-stopped-wait-line.png`.
- **Area:** `packages/shell/src/frame/transcript-group.ts`, where the harness wait lines are handled. On a stopped
  turn, drop or reword the final wait line.

### R5-04 · polish · android · Crew toasts for what's already on screen, and "is ready" after a stop

- **Join toast:**
  - Steps: add a member, then open them.
  - Actual: about 1.5 s after the add, *Rfiveqa joined your crew · Open* showed while I was already on Rfiveqa's page.
    This is the R3-06 class.
- **"is ready" toast:**
  - Steps: stop a crew member's check-in job.
  - Actual: the toast read *Rfiveqa · Check-in is ready · Open*, though the job was stopped.
- **Area:** `plugins/shell-home/ui/src/notify.ts` (the toast for the task on screen, and the finish wording for a
  stopped run), and the crew join toast.

Also seen, not filed:

- The crew member page shows a classic scrollbar thumb beside the tab strip. That comes from the emulator's fine
  pointer (`any-pointer: fine`).
- The hardware Enter key in Add computer's Address field doesn't submit. The IME shows a Next key.

## Passed (measured)

- **Cold start** (`am start -W` after `force-stop`): TotalTime **1037 / 1060 / 1113 ms** (load about 11). It lands on
  Computers.
- **Hot resume:** **160 / 242 / 266 ms**, and 181 ms once more later.
- **Idle CPU** (cloud list at rest, light): **0 / 3 / 0** ticks per 10 s (load 4.4).

**First-time journey on the cloud** (timed, Computers → *Your cloud wisp*):

- **Tasks list:** about 1 s after the tap.
- **New task:** the composer was focused 25 ms after the tap, with the keyboard up.
- **Send:** the task page showed *working · 0 s* within 1 s.
- **Turn 0:**
  - Steps streamed live from 39 s.
  - The answer *done…* rendered at 1m 4s.
  - The chip read *1 file +1 −0*.
  - The server's turn agrees: `nEvents` 7, the same text.
- **Follow-up 1 with Home:** see R4-05 above. The notice came, and tapping it opened the task with no toast.
- **Follow-up 3 and Stop:**
  - The Stop dialog opened at once (focus goes to the dialog).
  - After confirming, *Stopped · Partly done* showed in **≤ 0.8 s**.
  - An earlier Stop raced the turn's own end. The turn ended *ok* with no error.
- **Diff:** the *1 file +1 −0* chip opened the Changes sheet with *Reading the changes…* at 1 s, and the diff at 3 s.
  The tabs and the header fit.
- **Back:** the first Back closed the sheet, the second went to the list, and the activity stayed resumed.

**Crew (cloud crew, empty to start):**

- Add member → *Rfiveqa* → *Add to crew*: the row was there in ≤ 0.4 s.
- Member page → ⋮ → *Remove from crew* → confirm: back to *No crew yet*.

**My Stuff:** the empty state renders.

**Settings:**

- Avatar → Settings, then General, Chat, Notifications, Agents and Connectors.
- Each page opened, had no sideways scroll, and Back returned to Settings. Back from Settings went to Tasks.

**SSH:**

- Add `r5qa@10.0.2.2` → *Offline · Needs your password*. Tapping it opens *Sign in to 10.0.2.2* with **the Password
  field focused at once and the keyboard up** (a dialog, not a sheet, so it isn't delayed).
- A wrong password gave *Signing in…*, then *Wrong password* about 4 s later.
- *Remove from this phone* removed it.

**Dark and landscape:**

- The dark list, the dark task page and the dark crew sheet looked right.
- In landscape (870×336 css), the rail had a single **+**, the task page laid out, and there was no sideways scroll.

**Desktop** (WebKit, `apps/web` mock with 63 tasks and turns, 1440 and 390, light and dark):

- **VirtualList:**
  - No `--k-vl-row`, and no `virtual-phone` or `virtual-fling` chunk was requested (the desktop path is unchanged).
  - At 6 scroll positions, 3/3 probe lines hit painted rows every time.
  - A 60-frame fast scroll had a largest rAF gap of 28–33 ms, and rows were drawn at the end.
- **First focus:**
  - New task focuses its textarea at once (1440).
  - The Settings dialog focuses inside the dialog (`H2 General`).
  - `sheetFirstFocus` is gated on `data-platform=android|ios`, so the browser is unaffected.
- **Transcript:** the running tasks show *Read 1 file, used 1 tool · 2 actions*, which is consistent.
- **Layout:** no sideways scroll at either width, and no page errors.
  - The only failed request was the mock's `localhost:4593/__mock/app` preview frame, which is noise from the mock.

**iOS look** (preview, WebKit 390×844, light and dark): All computers → Tasks list → a task page. No sideways scroll and
no page errors. Text-only check: the screenshots are dark.

## Not tested, and why

- **Desktop with the real Rust server and real tasks:** the scratch home had no tasks, and seeding failed.
  - `wisp adopt` and `wisp ls` with `WISP_HOME`/`WISP_PORT` answered *wisp is running for /tmp/r5qa/wisp-home but
    does not answer*.
  - `POST /api/cmd` with `server.json`'s token returned *bad token*.
  - I used the `apps/web` mock (the same UI bundle) instead. The CLI message may be a dev-tooling bug worth a look:
    `crates/wisp/src/client.rs` `connect`.
- **The fling on a real phone (R4-01).** The remaining about 0.5 s blank should be confirmed there, without SwiftShader
  and without a fine pointer.
- **The Mac list's idle CPU with a Working row (R3-02):** not re-measured, to keep *Your cloud wisp* Current.
- **A fresh sign-in or device code, Scan the code, and a successful SSH connect:** the emulator must stay signed in;
  there's no camera and no known password.
- **The ask_user question turn:** accepted known issue.
- **Native iOS:** no Xcode.

## State left behind

- **Emulator:**
  - The debug APK built from `9b23dba9`, installed at 08:17.
  - Signed in as `m0xoo`, with ***Your cloud wisp* Current**. It was Mac-Current at the start (the fixer's run);
    opening the cloud computer switched it.
  - Light theme, portrait (`user_rotation 0`; I set `accelerometer_rotation` to 0, as it was).
  - adb forward `tcp:9233` removed.
- **Cloud box:**
  - Task *R5QA stream test…* (`01a24a3b26de…`): wrote `R5QA.txt` (`hello`) in its worktree, not committed. It has 4
    turns, and the last one was stopped.
  - Crew member *Rfiveqa*: removed. Its *Rfiveqa · Check-in* job was stopped, and it stays as a task (the remove
    dialog says jobs stay).
- **Test SSH computer** `r5qa@10.0.2.2`: removed. One failed password attempt hit the Mac's sshd for the nonexistent
  user `r5qa`.
- **Servers:** the dev wisp on :4810, Vite on :5185, the web mock on :5186 and the preview on :5197 were all stopped.
  :4800, :5190 and :4477 were not touched. `/tmp/r5qa/` (scratch home, videos, frames, scripts) is left in /tmp.
- **Screenshots** are in `docs/qa/mobile-release/r5-*.png`. Like earlier rounds, they are not for git.
