# ADR-0181: A guest watches one task live through a link on the computer's grid address, and what they send waits as a Request

- Status: accepted (the owner picked B of `design/mockups/guest-links.html`, 2026-12-06: a boxed *Guest · live* header
  button with its popover, and the Requests docked above the composer)
- Date: 2026-12-06
- Source: the owner: "Build live guest links in wisp v2" (the idea from t3code's *Guest links*: share one task with a
  teammate through a link; no account; a live view; what the guest sends waits for the owner; one browser; 24 hours;
  Stop sharing). Builds on ADR-0010 (a computer's tunnel), ADR-0014 (the grid's trust table), ADR-0032/0103 (the share
  redactor), ADR-0129 (public paths counted and capped), ADR-0147 (a URL by token through a computer's tunnel, the
  closest precedent), ADR-0153 (the grid's audit log), ADR-0040 (every place a feature reaches).

## Context

- `wisp.share` makes two kinds of shares, both **snapshots**: a signed `.wisp-task` file, and a grid page
  (`share.create`, `/s/<id>`) of the task as it was when shared. Neither shows a task as it runs, and neither lets the
  reader say anything back.
- The owner's wisp is usually a laptop behind NAT. The one way the internet reaches it is the tunnel it holds open to
  the grid as a *computer* (`<computer>--<handle>.<domain>`). Everything through that tunnel is the computer's person,
  so an unsigned visitor must never ride it except by a door made for them: ADR-0147 made one for webhook calls
  (`/_hook/<token>`, the token's hash kept by the grid, the call forwarded as no one to one route).
- A guest is a stranger with a URL. They must see only that task, redacted as a share is, and must not run anything:
  a stray link pasted in a chat must not let anyone drive the owner's agent.

## Decision

### 1. The link

`https://<computer>--<handle>.<domain>/_guest/wgg_<43 base64url chars>` (256 random bits). Made by wisp on that
computer with its device token: `POST /api/guests {task}` → 201 `{id, url, expiresAt}`; `GET /api/guests` lists the
calling computer's live links (`id`, `task`, the token's last four characters, made, expires, opened); `DELETE
/api/guests/<id>` revokes one. The `task` is wisp's task id, opaque to the grid.

- **24 hours**, fixed: `expiresAt = made + 86 400 000 ms`.
- **One live link per task:** making one revokes the computer's other live links for that `task` in the same
  transaction. At most 20 live per computer, 30 makes a minute per user (429 past either).
- **The token is never kept in clear by the grid**: its table `guest_links` (a migration) keeps the SHA-256 and a
  four-character hint, never the token; no later answer, log line or audit row carries it.

### 2. One browser

The first request that opens a link sets a host-only cookie `wisp_guest` (HttpOnly, Secure, `SameSite=Strict`,
`Path=/_guest/`, no `Domain`, 24 h) holding a second 256-bit secret; the grid stores that secret's SHA-256 as the
link's `bound`. Afterwards a request without that cookie, or with another value, gets 403 and the page *"This link is
already open in another browser. Ask <handle> for a new one."* — another device, another profile, an incognito window
or the same browser after clearing cookies are all "another browser". Binding is a single SQL `UPDATE … WHERE bound IS
NULL`: two first opens at once bind one, the other is refused.

### 3. The guest's door through the tunnel

At `<computer>--<handle>/_guest/<token>[/<rest>]`, before any sign-in, the grid:

1. counts the call against `guest|<client ip>` (120 a minute) and `guest|<link>` (600 a minute) before any lookup or
   hashing; past either, 429;
2. hashes the token and looks it up: unknown, revoked, expired, another computer's, or a disabled person's link is the
   **same** 404 page *"This link has ended."* (no oracle for which);
3. checks the browser (§2);
4. strips every cookie, `authorization`, `origin`, the grid's marks and `x-forwarded-*`, then forwards the request
   through the computer's tunnel marked **`x-wisp-route: guest`** (the edge drops a caller's own `x-wisp-route`). The
   path and method stay; only `GET /_guest/<token>`, `GET /_guest/<token>/events` and `POST /_guest/<token>/send`
   (body ≤ 16 KB) are forwarded, everything else is 404 at the grid;
5. with the computer offline: the page *"<computer> is offline. This page comes back by itself when it's on again."*
   (a `GET` of the page), or 503 `{error}` for the stream and the send. The guest page keeps redialling the stream
   (1, 2, 5, 15, then every 30 s) and says *Reconnecting…* meanwhile.

On wisp's side, `wisp.grid-client` takes a request marked `guest` to the same `/_guest/…` path on the local port with
no mark and no credential (like a hook call: as no one), and drops any `set-cookie` in the answer.

### 4. wisp checks the link again, itself

`wisp.share` keeps the task's link on the task itself, in its ext slot `ext["wisp.share.guest"]` (ADR-0004's one write
path, `runtime.setExt` with compare-and-set): `link` (`id` = the grid's id, `hash` = the token's SHA-256, `madeAt`,
`expiresAt`, `openedAt`, `endedAt`, `ended`: `stopped | replaced | archived | deleted | expired`) and the guest's
`requests` (§6). No new table: the slot syncs to every client with the task row, so the owner's header and Requests
dock update live without a topic of their own, and it goes away with the task. The slot is `wisp.share`'s own sub-slot: `runtime.setExt` now lets a plugin write
`<its id>.<name>` as well as `<its id>` (additive; no plugin id is a dotted prefix of another), since the guest's doors
write on the plugin's own call and `ext["wisp.share"]` is Share…'s link, which it replaces and clears whole. Its three routes are
`OPEN` and `raw` (`/_guest/:token`, `/_guest/:token/events`, `/_guest/:token/send`); each hashes the token and answers
only a link that is live **here**: known, not ended, not expired, its task not archived or deleted, and
`share.guestLinks` on. Anything else is the same 404 *This link has ended*. So a link revoked on wisp while the grid
was unreachable is refused anyway, and a forged `x-wisp-route` on the LAN gains nothing without a live token.

The URL (with its token) is a secret: it lives in `~/.wisp/secrets.json` under `share/guest/<token hash>` (with the task and the grid's id, so a
restart finds every live link and the sweep can end it), so the owner can
copy it again; never in the database, a topic, a log line or telemetry.

### 5. What the guest sees: redacted, live

- The page is a small HTML document served by `wisp.share` (no app bundle, no API: one inline script under a CSP with a
  per-response nonce, `default-src 'none'`, `connect-src 'self'`, `frame-ancestors 'none'`, `Referrer-Policy:
  no-referrer`, `X-Robots-Tag: noindex`), styled from `@wisp/tokens`' values, light and dark by
  `prefers-color-scheme`.
- `/events` is server-sent events: a `view` (title, running or not, the latest 50 turns, the guest's own Requests)
  each time the task changes (`turn.started`, `turn.activity`, `turn.ended`, `session.changed`, a Request decided,
  bursts merged over 150 ms, a finished turn's steps read once), a comment ping every 20 s, and `ended` when the link
  is no longer live. The stream re-checks the link before every push, so Stop sharing closes an open stream at once.
- **Redaction is the share's** (`wisp-share-core::scrub`, ADR-0032/0103, with `runtime.turns`/`runtime.activity`
  masked, ADR-0050): secrets by shape, the owner's secret-looking environment values, the project folder as
  `<project>`, home as `~`, other tasks' titles and crew names out.
- **What a guest sees:** the task's title, whether it is running, each turn's prompt (who sent it: the owner, or
  *Guest*), the agent's answer text, and each step as one line (tool, its short target, ok/failed). **What a guest never
  sees:** tool inputs and outputs in full, diffs and file contents, attachments, other tasks, the task's folder, the
  harness's account, cost, the side panel, notes, the queue's other entries, any other guest's Request, any control.

### 6. A guest's message is a Request

`POST /_guest/<token>/send {text}` (1–4 000 characters after trim, 10 a minute per link, at most 20 waiting per link)
appends a Request to the task's slot (`id`, `link`, `text`, `at`, `state`: `waiting | sent | dismissed`, `decidedAt`)
and runs **nothing**. The owner sees it in the task as a **Request** with **Send** and **Dismiss**:

- **Send** runs it as the owner's own follow-up (`runtime.followUp` on the root call) in the task's current mode,
  agent and model, the prompt prefixed `Guest:` so the turn shows whose words they were. A turn already running means
  it queues, as a follow-up typed then would.
- **Dismiss** drops it. The guest sees each of theirs as *Waiting for <handle>*, *Sent*, or *Dismissed*.
- The link ending dismisses nothing: a waiting Request stays for the owner to Send or Dismiss.

### 7. Ending a link

Any of these ends it at once, on both sides (wisp marks `ended_at` first, then revokes at the grid; a grid that can't
be reached is retried with the next grid call and wisp refuses meanwhile, §4): **Stop sharing**, **making a new link**
for the task (`replaced`), **archiving** the task (`archived`), **deleting** it (`deleted`), the 24 hours passing
(`expired`, no revoke needed), turning `share.guestLinks` off (every link `stopped`), signing out of the grid or taking
the computer off it (every link `stopped`).

### 8. Audit

The grid writes an `audit` row (ADR-0153) for `guest.made`, `guest.revoked`, `guest.bound` (first open) and
`guest.refused` (a second browser), with the link's id and the client address, never the token. wisp keeps its
Requests (who decided, when) and a `guest_link` telemetry event (`made`) with no ids, URL or text.

### 9. Off by default; where it reaches (ADR-0040)

`share.guestLinks` (Settings → General, in the tasks group; off). Off: no action shows, the commands are refused with how to turn it on,
the routes 404.

| Place | How |
|---|---|
| Task page (desktop, browser) | *Share with guest…* in the task's ⋯ menu; while live, a boxed *Guest · live* header button (its own icon and label) opening a popover: the link, Copy link, New link, Stop sharing, opened or not and when it ends; Requests docked above the composer, one line each with Send / Dismiss |
| Phone apps | the same from the task's menu; *Guest · live* is the globe alone in the top bar (its `form="icon"`), the link in a bottom sheet (native); Requests as card rows above the composer |
| CLI | `wisp share guest <task>` (prints the link), `wisp share guest <task> --stop`, `wisp share requests <task>`, `wisp share request send|dismiss <id>` (generated from the commands) |
| MCP | `share_guest`, `share_guestStop`, `share_guestOf`, `share_requestSend`, `share_requestDismiss` |
| TUI | none yet (the TUI has no Share); the CLI covers it |

Commands (`wisp.share`, types in `wisp-share-api::guest`): `share.guest {session}` → `{id, url, madeAt, expiresAt}` (needs the grid: signed in and this computer
on it, else refused saying which one is missing and where to fix it), `share.guestStop {session}`, `share.guestOf
{session}` (read-only: the live link with its URL, opened or not, and the Requests), `share.requestSend {session, id}`,
`share.requestDismiss {session, id}` (a Request is decided once: the slot is marked first, then the follow-up runs; a
follow-up refused puts it back to waiting).

## Threat model

| Threat | Answer |
|---|---|
| Guessing a link | 256-bit token; per-IP and per-link counters at the grid before lookup; the same 404 for every miss |
| A leaked grid database | token and browser secret are SHA-256 only |
| A link forwarded to someone else | bound to the first browser; the second gets 403 and the owner's audit shows it |
| A link that outlives its use | 24 h hard expiry, checked by the grid and by wisp; ended on Stop, new link, archive, delete, switch off, sign-out |
| A guest driving the agent | a Request runs nothing until the owner presses Send |
| A guest reading more than the task | three routes only; output redacted by the share's scrubber; no tool output, diffs or files |
| A guest page attacking the owner's address | its own path, strict CSP, no cookies but its own host-only one, nothing from the owner's session reaches it (the grid strips cookies; wisp sees no credential) |
| Flooding the owner | 10 sends a minute and 20 waiting per link; 16 KB bodies |
| A forged `x-wisp-route: guest` on the LAN | wisp re-checks the token, its own expiry and state |

## Edge cases

| Case | What happens | Test |
|---|---|---|
| Expired link | grid 404 *This link has ended*; wisp 404 too | grid `guest_links_end_after_a_day`; share `an_expired_link_opens_nothing`, `a_link_past_its_day_opens_nothing` |
| Revoked (Stop sharing) with the page open | the stream gets `ended` and closes; reload 404 | share `stop_sharing_and_a_new_link_end_the_old_one_at_once` |
| Revoked on wisp, grid unreachable | wisp 404s; revoke retried | share `a_link_ended_here_is_refused_whatever_the_grid_says` |
| A second browser | 403 *already open in another browser*, audit `guest.refused` | grid `a_link_opens_in_one_browser_only`, grid e2e `a_guest_link_opens_one_task_in_one_browser_through_the_tunnel` |
| Two first opens at once | one binds, the other 403 | grid `two_first_opens_bind_one` |
| The guest sends while a turn runs | a waiting Request; the turn is untouched; Send then queues it | share `a_guest_message_waits_while_a_turn_runs`, `a_guest_watches_redacted_and_their_message_waits_while_a_turn_runs` |
| The owner archives the task | link `archived`, stream `ended`; waiting Requests stay | share `archiving_ends_the_link_and_waiting_requests_stay` |
| The task is deleted | link `deleted`, Requests go with it | share `deleting_the_task_ends_the_link_and_forgets_its_url` |
| A new link | the old one `replaced` and revoked | share `stop_sharing_and_a_new_link_end_the_old_one_at_once`; grid `one_live_link_per_task_and_revoke_once` |
| The computer goes offline | the page/503 from the grid; the guest page says *Reconnecting…* and resumes | grid e2e `a_guest_link_opens_one_task_in_one_browser_through_the_tunnel` (503 and still binds) |
| No grid sign-in / computer not on the grid | `share.guest` refused: *Sign in to wisp Grid…* / *Put this computer on the grid…* | share `sharing_needs_the_switch_and_the_grid` |
| The switch off | commands refused, routes 404, live links stopped | share `the_switch_off_closes_every_door` (the minute's sweep ends them) |
| A token of another computer at this address | the same 404 | grid e2e `a_guest_link_opens_one_task_in_one_browser_through_the_tunnel` |
| A path other than the three | grid 404, wisp 404 | grid e2e `a_guest_link_opens_one_task_in_one_browser_through_the_tunnel`; grid-client `a_guest_reaches_its_three_doors_only_and_as_no_one` |
| An empty or 4 001-char message, an 11th in a minute, a 21st waiting | 400 / 400 / 429 / 429 | share `guest_messages_are_bounded`, `a_link_takes_ten_messages_a_minute` |
| Send on a Request already sent or dismissed | refused, nothing runs twice | share `a_request_is_decided_once` and in `a_guest_watches_redacted_…` |
| Secrets in the transcript | scrubbed as a share is | share `the_guest_sees_the_task_redacted`, `a_guest_watches_redacted_…` |

## Consequences

- A teammate sees a task as it runs, with no account and no open port, and can steer it only through the owner.
- A link needs the owner's computer on the grid (a cloud computer at `<handle>` is not covered yet: the action says so
  there). Signed-out wisp says what to do.
- The guest page is not the app: it is plain HTML from the tokens, so the kit's components don't render there (no
  diffs, blocks or charts); a guest sees text and one line per step.
- The grid stores a row per link for a day; wisp keeps Requests with the task.
