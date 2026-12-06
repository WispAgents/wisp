# ADR-0178: The phone stays up while a task on the open computer is still to be heard from

- Status: accepted
- Date: 2026-12-06
- Source: phone release QA round 2 (docs/qa/mobile-release-r2.md, R2-02, R2-08): no notification came from a wisp
  Cloud computer while the app was in the background; Android froze the app about 70 s after Home. Extends ADR-0065
  §3.5 (*without the relay*) and supersedes its §3.6's "only while an SSH computer without a push channel is
  connected" for this one case; the rest of ADR-0065 §3 stands.

## Context

ADR-0065 §3 gives phones push through the grid relay. The relay exists (`apps/grid/src/push.rs`), but the Android app
has no FCM client yet: that needs a Firebase project the owner hasn't set up. Until then a cloud computer has no way
to tell a phone in the background anything, and §3.6 ran the foreground service only for SSH computers, so the page
that would post the local notification was frozen. The QA round also found the service saying *Connected to
10.255.255.1* for a host never reached.

## Decision

1. **The notifier says how many tasks are still to be heard from** (`NotifierDeps.onWatching`, additive): a task
   running, asking, or waiting on an approval, not archived (`watched`), on the computer the shell has open.
2. **While that number is above 0, the Android app runs its foreground service** (`WispSsh.watchTasks({title,
   text})`, `Stay.decide`), whatever the computer's kind and whatever *Stay connected* says. The page keeps its event
   stream and posts the finish / ask / approval notification itself (LocalNotifications → `Alerts`), and a tap opens
   that task, as for SSH computers.
3. **Its notification says what it does**: *Watching 1 task on Your cloud wisp* (the page's words, through `t()`).
   The count changes in place, from the background too. **At 0 the service goes**, 3 s later (`STOP_AFTER_MS`) so the
   last notification is out first: an idle computer holds no notification.
4. **It starts only from the foreground** (Android 12+): the task you start, or one already running when you open
   the app. A task started elsewhere while the app is frozen isn't seen until you open it; push will close that gap.
5. **SSH computers keep §3.6** (the *Stay connected* switch), and their notification says *Connecting to* until a
   tunnel is up, *Connected to* after (R2-08).
6. **The first task you start asks for notifications** (`askNotifyOnce`, on the first `runtime.create` this phone
   sends: `onNewTask` over the client's pending commands), with one line saying why, once per install;
   a no, a block in the phone's settings, or Settings → Notifications turned off is kept. Allowed, the notifications
   switch goes on.

When the phone gets FCM (ADR-0065 §3.1–3.4), a computer with push paired no longer needs 2: its push carries the alert.

## Places it reaches (ADR-0040)

The Android app only. The iPhone app has no `watchTasks` (iOS doesn't let an app stay up this way); it waits on push.
Desktop and web are unchanged: `onWatching` is optional.

## Edge cases and their tests

- `mobile/android/.../StayTest.java`: watching wins over SSH and needs no switch
  (`watchedTasksHoldTheAppInThePagesWords`); a grid computer with nothing watched holds nothing; Connecting until a
  tunnel is up (`itSaysConnectingUntilATunnelIsUp`).
- `plugins/shell-home/ui/test/notify.test.ts` (*watched tasks*): the count follows each row and ends at 0, asking and
  approval count, archived doesn't; stopping the notifier with tasks running says 0.
- `mobile/web/test/watch.test.ts`: the words say how many on which computer; the hold goes `STOP_AFTER_MS` after the
  last one and a task starting again meanwhile keeps it; a native side without it changes nothing; the ask is once,
  a no is kept, blocked / unsupported / switched off asks nothing; only a New task sent now counts as a send (not a
  follow-up, not a command an earlier run left pending). Rows arriving with the first sync never ask.
- A computer switch: one `phoneWatch` for the app, so the old computer's delayed stop can't drop the new one's hold.
