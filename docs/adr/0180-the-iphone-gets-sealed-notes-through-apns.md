# ADR-0180: The iPhone gets sealed notes through APNs

- Status: accepted (lead, at the owner's request, 2026-12-06)
- Date: 2026-12-06
- Source: owner, 2026-12-06 (APNs push for the iPhone app). Builds the phone half of ADR-0065 §3 (the relay) for the
  iPhone; the grid half (APNs token key, `push.apns` in grid.json) went live the same day.

## Context

- ADR-0065 §3 designed the phone relay: wisp seals each note to the phone's own X25519 key (HPKE), posts
  `{handle, sealed, collapse}` to the grid's `/api/push/send`, the grid maps the handle to an FCM/APNs token and sends
  ciphertext only. `plugins/push` (`push.pair`, `push.unpair`, the `push` channel) and `apps/grid/src/push.rs`
  (`/api/push/register`, APNs as a `mutable-content` alert whose visible text is *A task needs you*, collapsed per task
  with `apns-collapse-id`) were built; the platform is already in the wire types (`Platform::Ios`).
- No phone did its half: no app made a key, asked for a token, registered or paired. The iPhone's notes came only
  while the app ran (its page posts them; iOS suspends it ~30 s after it goes behind, ADR-0178).

## Decision

1. **The native side gives the page a token and a key, nothing more** (`WispSsh.pushToken`, `Push.swift`): only once
   notifications are allowed (it never asks; the first task started does, `watch.ts`), the hex APNs token
   (`registerForRemoteNotifications`, 15 s or it fails) and the public half of an X25519 key made once and kept in the
   Keychain (`PushSeal.swift`, this device only, readable after first unlock). iOS 17+ (CryptoKit's HPKE); older iOS
   answers `unsupported` and keeps today's while-open notes. The simulator answers without a token: its tokens are
   APNs sandbox ones the production relay can't reach.
2. **The page registers and pairs** (`mobile/web/src/push.ts`): `POST <grid>/api/push/register {platform: 'ios',
   token, handle?}` with the first signed-in wisp Cloud account's device token (the relay takes only a phone's own
   sign-in), keeping its handle when the token refreshes; then `push.pair {handle, publicKey, platform: 'ios',
   device: 'iPhone', relay: <grid>}` on each computer as it comes online, once per run (pairing is idempotent by
   handle). The phone's *Notifications* switch turned off runs `push.unpair` on each computer it paired. A new key or
   handle pairs every computer again. Kept in `localStorage` (`wisp.phone.push`): grid, handle, token, key, and each
   computer's device id; the handle is a capability only for sending ciphertext to this phone.
3. **A Notification Service Extension opens the note** (`mobile/ios/App/Notes`, bundle `dev.trywisp.mobile.notes`,
   iOS 17): it shares the app's Keychain group (`keychain-access-groups: $(AppIdentifierPrefix)dev.trywisp.mobile`,
   the app's own default group, so existing items stay), opens `sealed` for `collapse`, and shows the note's title
   and words, its target in `userInfo`. Anything it can't open shows the relay's fallback.
4. **No double notes:** the app's own notes use the task's bare id as their identifier (`PushSeal.noteId`), which is
   the relay's `apns-collapse-id`, so a pushed note and a local one for the same task replace each other. With the
   app in front a pushed note goes to Notification Center only (`willPresent` → `.list`): the page's toast says it.
5. **A tap opens the task:** the note's target `{task: <bare id>}` reaches the page through WispSsh's `open` event
   (as a local note's does) and boot.ts maps it to the task's key (the row that has it, else the open computer's).
6. **Settings → Notifications** on the iPhone says *On — they arrive even with wisp closed* once a computer is paired,
   else *On — only while wisp is open* (`Platform.pushReady`, additive).

## Consequences

- **Signing:** `aps-environment` (production in Release, development in Debug) and a second target. The App ID
  `dev.trywisp.mobile` needs Push Notifications and its *wisp iOS App Store* profile regenerated; the extension needs its
  own App ID and an App Store profile *wisp iOS Notes App Store*, in the `IOS_NOTES_PROVISIONING_PROFILE` secret.
  ios.yml fails a signed archive with a clear error until that secret exists.
- Android is unchanged: it has no `pushToken` (no FCM yet), so `push.ts` never starts there.
- Not here: answering from the notification (choices, *Reply* → `push.answer`) and FCM for Android.
- Places it reaches (ADR-0040): the iPhone app; every wisp the phone reaches (`push.pair` is ui-only by design).
