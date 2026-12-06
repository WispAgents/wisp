# Phone app release QA, round 3 (2026-12-06)

Review only. No product code changed. Build: `fix/mobile-release-r1` at `ee8b0847`. The APK on the emulator was
installed at 04:53, before `5245508d` (04:59) was committed, so I rebuilt it (`cd mobile && npm run build`) and ran
`adb install -r` at 05:08. Device: emulator-5554 (avd wisptest, Android 16, 1080×2424, 420 dpi), signed in to wisp
Cloud as `m0xoo`. iOS look: `mobile/web` preview on :5197 in Playwright WebKit (390×844 and 375×667, light and dark).
Desktop: `npm run dev -- --port 4810 --vite-port 5185 --home /tmp/r3qa/wisp-home`. Another session's dev wisp already
held `~/.wisp-dev` on :4800, so I used a scratch home. Host load (`uptime`) was 4–12, and each timing below gives the
load it ran at. Screenshots: `docs/qa/mobile-release/r3-*.png`.

## Verdict

**Not release-ready yet, but close.** There are no blockers. Every R2 major is fixed or partly fixed, except R2-03,
which is known and accepted. The whole first-time journey works from the phone: new task, streaming, question,
follow-up, Stop, diff, background notification, SSH password and unreachable host, *Show tasks from*, All computers,
Crew, My Stuff, Settings, and dark and landscape.

What still breaks the "smooth and not buggy" first impression, in order:

1. **R3-03 (major):** every sheet and dialog opens with a one-frame jump. The page moves up by a header's height
   and a white band flashes at the bottom. A white block also shows where the keyboard was in the password dialog
   and under the Add member sheet. This is new since `5245508d` (status bar dimming, and the nav hiding under
   dialogs).
2. **R3-04 (major):** a fast fling on a long list (All computers, about 670 tasks) leaves the list **completely blank
   for about 1.5 s**. R2-17 is not fixed: round 2 saw half the list blank, this round all of it.
3. **R3-01 (minor):** Back from a Settings sub-page skips Settings and goes to Tasks. The next Back leaves the app.
4. **R3-02 (minor, needs a real-device check):** idle CPU is still 55–60% while a task is *Working* on screen, from two
   `kit-pulse` dots. With them paused it's about 12%. The emulator renders in software, so this costs more there than
   it will on a phone.

Fix R3-03 and R3-04 first. The rest is minor or polish.

## Re-check of R2 and the R1 leftovers

| ID | Status | Evidence |
|---|---|---|
| R2-01 Back does two things | **fixed** | Back closed only the thing that was open, every time: the Tasks ⋮ menu, the answer's ⋮ menu, the task ⋮ sheet, the Changes side sheet, the SSH password dialog, the Add member sheet, and the Show tasks from sheet. Then it went back one page. There is a new Back bug in Settings (R3-01). |
| R2-02 No notification from the cloud in the background | **fixed** | Sent *R3QA background test*, then Home at 05:14:05. *Watching 1 task on Your cloud wisp* was posted by 05:14:22 (not yet at +3 s). *wisp-2: R3QA background test… / Ready for review* came at 05:14:42. Tapping it opened that task. The watching notice went away once nothing was running. The first-send permission ask was not seen because permission was already granted. |
| R2-03 Question times out | known (accepted) | It timed out again at 1m43s, **this time with the app in front** on the task page, so it isn't only when the app is in the background. The agent ended *Blocked* and offered Finch/Wren chips. Tapping Wren sent a follow-up that wrote the file. |
| R2-04 Tasks follow an unreachable computer | **fixed** | After tapping `10.255.255.1`, Tasks and Crew stayed on *Your cloud wisp*. The title read *Opening 10.255.255.…* for a few seconds and then went back with no message (R3-07). |
| R2-05 Show tasks from: "No tasks" | **fixed** | The Mac's list painted in ≤0.9 s (Working 1, Scheduled 1, Done 323). *All computers* merges every computer's tasks (Needs you 11, Working 1, Scheduled 1, Done 328). Rows don't say which computer they're from (R3-10). |
| R2-06 Sprites burn CPU | **partly** | The crew sprites no longer run all the time. The cloud list at rest: 0 ticks per 10 s and 0 running animations. The Mac list with a Working task: 548 / 556 / 607 ticks per 10 s (load 9.6–11.8) from `kit-pulse` on the row dot and the PR chip dot. Paused over CDP: 119 / 130 (R3-02). |
| R2-07 Add member sheet breaks after the keyboard closes | **mostly fixed** | It keeps its shape and handle after the keyboard closes. The bottom is white for about 0.4 s while the keyboard slides away (R3-03). While the keyboard is up there is no handle or rounded top (R3-08). |
| R2-08 Offline SSH retried in a loop | **fixed** | In 150 s of logcat there were no `WispSsh.connect` retries for the two offline computers. The notice read *Connecting to 10.255.255.1* only while connecting, and went away at Offline. |
| R2-09 File tap does nothing | **fixed** | Tapping `r3qa-name.txt` in Files opened the Changes sheet with the diff. There is no *Open in editor*. |
| R2-10 Crew sheet opens scrolled with a gap | **mostly fixed** | It opens at the top and the actions sit above the keyboard. The body below the tabs is empty for about 1 s, and the actions appear last. |
| R2-11 iOS Add computer on SE | **fixed** | At 375×667, *Add* is in view below iOS-style rows. At 390×844 there is space under it. |
| R2-12 SSH password dialog | **fixed** | The field is focused with the keyboard up. It says *Signing in…* at once, and *Wrong password. Try again.* came **3.3 s** after Sign in. No bottom bar rides on the keyboard. A white block shows while the keyboard closes (R3-03). The field isn't refocused after the error. |
| R2-13 Changes panel is the desktop panel | **partly** | The commit field and button are full width, and Stage/Viewed are gone. The tab strip starts at x = −10 px so *Changes* is clipped, *Open file…* is cut off, and the file header has an empty second row with only ✎ and ⋮ (R3-05). |
| R2-14 Comment bubble | fixed (not seen) | No floating bubble on the answer or the diff. I didn't tap a diff line. |
| R2-15 Cloud tile in the SSH group | **fixed** | *Add a wisp Cloud account* sits under *wisp Cloud*. |
| R2-16 Turn menu repeats the icons | **fixed** | The latest answer's ⋮ shows only *Copy*. |
| R2-17 Fling flashes blank | **not fixed, worse** | The whole list is blank for about 1.5 s after a fling (R3-04). |
| R2-18 Words and icons | **mostly fixed** | *My Stuff* is now the tab and the title, the avatar row reads *Your computers, keys and links*, steps read *Ran 1 command*, the timer counts whole seconds (0s, 4s), and Settings shows a cloud icon. Left over: *wisp Grid* against *wisp Cloud*, the avatar aria-label says *Machines*, and *0 actions* shows next to *Used 2 tools* (R3-10). |
| R2-19 Status bar not dimmed | **fixed** | It dims under sheets and dialogs. The cost is the jump in R3-03. |
| R2-20 Google button tonal | **fixed** | It is outlined, in both looks, light and dark. |
| R2-21 Focus ring after Settings | **fixed** | After Back from Settings, `:focus-visible` is false on the avatar. |
| R1-07 iOS Add computer | **fixed** | As R2-11. The iOS sheet still has no *Scan the code* (Android does). Confirm whether that's on purpose. |
| R1-09 Tapping an unreachable computer switches Tasks | **fixed** | As R2-04. |
| R1-16 Sheet breaks after the keyboard | **mostly fixed** | As R2-07. Add computer keeps its shape after the keyboard closes. |
| R1-20 Status bar under scrims | **fixed** | As R2-19. |
| R1-21 Add crew sheet | **mostly fixed** | As R2-07 and R2-10, plus R3-08. |
| R1-25 Truncation | **partly** | The task header title touches the ⋮ in the first frame (*pref…⋮*) and moves left about 1 s later. At 412 dp the Tasks title still reads *Mokhless-MacBook-P…*. |

## New findings

### R3-01 · minor · android · Back from a Settings sub-page skips Settings, and the next Back leaves the app

- **Steps:** Tasks → avatar → Settings → Notifications → Back → Back.
- **Expected:** the first Back goes to the Settings list and the second to Tasks.
- **Actual:**
  - The first Back lands on Tasks. The URL stays `/` the whole time, and `history.length` doesn't change between
    Settings and Notifications.
  - The second Back runs `moveTaskToBack` (logcat), so the app leaves for the home screen. I reproduced it twice.
- **Screenshot:** `r3-01-settings-back-skips.png`.
- **Area:** the Settings overlay's sub-page navigation in `packages/shell` (phone Settings pages): opening a sub-page
  doesn't push its own Back layer or history entry.

### R3-02 · minor (check on a real device) · both · A Working row's pulsing dots keep the app at ~55% CPU while idle

- **Steps:** *Show tasks from* → the Mac (it has one Working task with a PR chip). Leave it alone.
- **Actual:**
  - 548 / 556 / 607 ticks per 10 s (load 9.6–11.8).
  - `document.getAnimations()` shows two running `kit-pulse` animations: `list.row.mark card.dot` and
    `tone-chip-dot`.
  - With both paused: 119 / 130 ticks per 10 s.
  - The cloud list with nothing running: 0 ticks.
  - Watching a running task is the main use, so this cost is paid most of the time. The emulator composites in
    software, so measure on a real phone (Perfetto) before deciding.
- **Screenshot:** `r3-02-idle-pulse-list.png`.
- **Area:**
  - `packages/ui/src/css/shell-list.css:19` (`[data-kit='dot'][data-live]`), `ship.css:75` and `motion.css:10`.
  - Options: `steps()` timing or a slower pulse, pause after N seconds or under `prefers-reduced-motion`, or pause
    while the app is in the background, as the sprites now do.

### R3-03 · major · android · Every sheet and dialog opens with a one-frame jump and a white band

- **Steps:** on a running task tap **Stop**, or open the task ⋮ sheet, or Crew → *Add member*. Record with
  `adb shell screenrecord` and look at frames at 10 fps.
- **Actual:**
  - For about 100 ms the page moves up by roughly the header's height: the back arrow and title are gone and the
    content shifts up about 53 dp. A white band shows above the gesture bar, the half-faded dialog sits over it,
    and then everything snaps back. It happened every time on Stop, on the task ⋮ sheet, and on Add member.
  - Related white blocks:
    - SSH dialog → Sign in: the keyboard area turns white while the keyboard closes (`r3-03b-signing-white-band.png`).
    - Add member sheet: Back to close the keyboard leaves a white band for about 0.4 s.
    - Send on a follow-up: the composer floats mid-screen with white below for one frame.
- **Screenshots:** `r3-03-dialog-open-jump.png` (frame 11 of the Stop recording), `r3-03b-signing-white-band.png`.
- **Area:** new since `5245508d`:
  - `Bars.java` `apply(…, keep)` and `mobile/web/src/bars.ts`, which repaint the status and nav bars when the scrim
    shows. A window insets or `fitsSystemWindows` relayout is likely.
  - `packages/ui/src/controls/Dialog.tsx` and `mobile/web/src/keyboard.ts`, which hide the nav under a dialog while
    the keyboard is up.

### R3-04 · major · android · A fling on a long list leaves it blank for about 1.5 s

- **Steps:** *All computers* (about 670 tasks), then `adb shell input swipe 540 1900 540 400 60`.
- **Actual:**
  - From the 7th frame at 8 fps, for about 12 frames (about 1.5 s), the list area is **completely empty**. Only
    the header, the FAB and the nav show. Then rows from the Done group paint.
  - Load 4.7–8.4.
  - Round 2 saw the lower half blank. The *VirtualList renders ahead of a fling* change didn't help this case.
- **Screenshot:** `r3-04-fling-blank.png` (a strip of 24 frames).
- **Area:** `packages/ui/src/layout/VirtualList.tsx` and `virtual-math.ts` (lead window). Possibly the scroll position
  outruns the rendered window, and the window is recomputed only on `scrollend` or after a long task. Also check
  `content-visibility` on rows.

### R3-05 · polish · android · The Changes sheet's tab strip is clipped, with an empty controls row

- **Steps:** tap the changed file in a task's Files card.
- **Actual:**
  - `side.head` has `margin-left: -10px`. Its tablist runs −10…412 px on a 412 px screen, so *Changes* loses its
    first letter.
  - *Open file…* is cut off.
  - Under the file name there is a second row with only a ✎ and a ⋮, and +1 at the far right.
- **Screenshot:** `r3-05-changes-tabs-clipped.png`.
- **Area:** `packages/ui/src/css/platform/android.css:1794` (`[data-part~='phone.side.sheet'] [data-part~='side.head']`
  `margin-left: calc(var(--space-5) * -1)`) and the diff file header in `changes.css` / `diff.css`.

### R3-06 · polish · android · Opening a task from its notification also shows "… is ready · Open" for that task

- **Steps:** finish a task in the background, then tap its notification.
- **Actual:** the task opens, and a toast at the bottom says *R3QA background test… is ready · Open*. That's the
  task already on screen. MOB-09 says no toast while the task is on screen.
- **Screenshot:** `r3-06-toast-on-open-task.png`.
- **Area:** the finished-task toast in the shell (notify path). Skip it when the opened task is the one finishing,
  or drop it when the open came from a notification.

### R3-07 · minor · android · An unreachable SSH computer says "Connecting" for about 85 s, and tapping it switches the title silently

- **Steps:** Computers → + → `me@10.255.255.1` → Add. Then tap the row and open Tasks.
- **Actual:**
  - The row reads *Connecting · Over SSH* from 05:17:35 until about 05:19:00, then *Offline · Can't be reached from
    this phone*. That's about 85 s with no sign of progress.
  - Tapping the Offline row starts *Connecting* again.
  - Tasks then titles itself **Opening 10.255.255.…** over the cloud computer's tasks, then goes back to *Your cloud
    wisp* with no message.
  - *Show tasks from* lists both offline SSH computers with no status.
- **Screenshots:** `r3-07-unreachable-connecting.png`, `r3-07b-opening-unreachable.png`.
- **Area:**
  - `WispSsh` connect timeout (Android `TunnelService` / sshj connect timeout, about 15 s is enough to say Offline).
  - The *Opening …* title in `packages/shell/src/frame/run-on.ts`: on failure say *Couldn't reach 10.255.255.1*.
  - The picker: show Offline and grey the row out.

### R3-08 · polish · android · Add member sheet with the keyboard up: no handle, the page shows above it, and words from the desktop

- **Steps:** Crew → *Add member* (the keyboard comes up on Name).
- **Actual:**
  - The sheet has no handle or rounded top, and the page's empty-state icon peeks above it.
  - The body under the tabs is blank for about 1 s on open.
  - The colour row says *the list's very light tint while they're picked on the rail*. A phone has no rail.
- **Screenshot:** `r3-08-crew-sheet-keyboard.png`.
- **Area:** `packages/ui/src/crew/Editor.tsx` in the phone Sheet with keyboard inset, and the crew-editor i18n.

### R3-09 · polish · both · Step labels truncate at half width, and the counts disagree

- **Steps:** a task that asks a question.
- **Actual:**
  - The rows read *Waiting for your …* (red) and *Asked you: Which name do you pref…* with half the line free.
  - The status reads *Used 2 tools* and then *Used 1 tool* for the same turn, and *3 actions* while waiting.
    Earlier it showed *0 actions* next to *Used 2 tools*.
- **Screenshot:** `r3-09-step-labels-truncated.png`.
- **Area:** run-steps rows in `packages/shell/src/frame/TaskTurn.tsx` and `rows-view.ts`.

### R3-10 · polish · both · Words and headers that still don't match

- **Wrapping row subtitles:** Computers' row subtitles wrap to two lines: *Offline · Needs your password / once*,
  *Can't be reached from / this phone*, and at 360–375 wide *Online · Current · Cloud / computer*
  (`r3-10-subtitles-wrap.png`; design/layout.md).
- **wisp Grid vs wisp Cloud:** the avatar menu says **wisp Grid** while Computers, the sign-in and the notice say
  **wisp Cloud**.
- **Avatar aria-label:** *m0xoo · Machines, Automations and Settings* still says *Machines*.
- **Notification wording:**
  - The title uses the folder *wisp-2:* while New task shows the project as *wisp*.
  - The body says *Ready for review*, not the answer's preview as MOB-09 says.
- **Tasks ⋮ menu:** its only item, *Select*, has a ✓ icon, so it reads as a selected state.
- **Headers differ across tabs:**
  - Tasks: a large title that is the computer name.
  - Crew: a small two-line *Crew / Your cloud wisp*.
  - My Stuff: a large title with no computer.
  - Computers: a large title.
- **Landscape rail:** on Computers it shows a rail **+** (new task) as well as the header's **+** (add computer).
- **All computers:** rows don't say which computer each task is on.

### R3-11 · polish · both · An older answer's action row turns into a lone ⋮ on an empty line

Once a follow-up is sent, the previous answer's icon row becomes a single ⋮ on its own line between the turns
(`r3-11-lone-turn-menu.png`).

## Passed (measured)

- **Cold start** (`am start -W`, after force-stop): TotalTime **1049 / 932 / 997 ms** (load 4.2–4.9). It lands on
  Computers (MOB-04).
- **Hot resume:** **243 / 139 / 155 ms** (load 6.5). No black frame.
- **Taps:**
  - New task opened with the keyboard by 120 ms.
  - Send → task page in ≤300 ms.
  - The answer bubble showed ≤150 ms after tapping a question chip.
  - The follow-up bubble and *working* showed ≤200 ms after Send.
  - The Stop confirm was up in 250 ms (with the R3-03 jump). *Stopped · Partly done* came ≤1.5 s after confirming.
- **Diff:** the file tap opened the sheet with content by 3 s.
- **Mac list (about 660 tasks):** painted ≤0.9 s from *Show tasks from*. *All computers* merged both lists.
- **SSH:** wrong password in **3.3 s** (was 28–34 s). The password field is focused on open. The test computers'
  Remove confirm and toast work.
- **Background:** the watching notice, the finished notification in about 37 s, the tap opening the task, and the
  notice clearing all work as described under R2-02.
- **Dark theme and landscape:** the list, the task page, Computers and the password dialog are fine. Landscape uses a
  nav rail with no overflow.
- **First screen (preview):** Android and iOS looks, light and dark, at 390. No sideways scroll and no page errors. The
  iOS sign-in sheet in dark shows the code large (*WISP-7Q4K*).
- **Desktop regression (dev wisp on a scratch home, WebKit):**
  - At 1440 light and dark: the home screen, the avatar menu (*Machines*, unchanged on desktop), the Settings
    dialog (*Chat apps*), and Esc closing the menu with focus back on the avatar.
  - At 390 light and dark: the home screen, My Stuff, and the avatar sheet.
  - No sideways scroll and no page errors anywhere. Nothing regressed on the screens I could reach.

## Not tested, and why

- **A fresh sign-in, the device code on Android, the Custom Tab (R1-12, R1-14):** the emulator must stay signed in.
  The iOS preview's code sheet was checked instead.
- **The first-send notification permission ask:** permission was already granted in round 2. The prompt can't be
  reset without `pm clear`.
- **A successful SSH connect and Scan the code:** no account with a known password, and no camera.
- **The SSH hold surviving an app restart:** not exercised.
- **Desktop Changes panel, toast placement and VirtualList lead with real tasks:** the scratch home has no tasks and no
  fake harness was set up. Only the empty states and settings were checked.
- **Native iOS:** no Xcode. iOS was checked only as the iOS look in the WebKit preview.
- **R1-10** (a toast from another computer while New task is open): never came up with New task open.

## State left behind

- **Emulator:**
  - The debug APK rebuilt from `ee8b0847` and installed at 05:08.
  - Still signed in as `m0xoo`, with *Your cloud wisp* Current and shown in Tasks.
  - Light theme, portrait (`user_rotation 0`, auto-rotate off as before).
  - The adb forward `tcp:9233` was removed.
- **Test SSH computers** `r3qa@10.0.2.2` and `me@10.255.255.1`: removed.
- **Tasks created on the cloud box** (project wisp-2):
  - *R3QA name choice*: two turns; wrote `r3qa-name.txt` (*Wren*) in its worktree, not committed.
  - *R3QA background test: reply with the word pong*: plus a follow-up `sleep 90`, which was **stopped**.
- **Servers:**
  - The vite preview on :5197 was stopped.
  - The dev wisp on :4810 and its Vite on :5185 were stopped.
  - The scratch home `/tmp/r3qa/wisp-home` was left in /tmp.
  - The other session's :4800 was not touched.
