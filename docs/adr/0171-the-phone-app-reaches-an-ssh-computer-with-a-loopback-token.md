# ADR-0171: The phone app reaches an SSH computer with a loopback token

- Status: proposed
- Date: 2026-12-05
- Source: found while recording the Play foreground-service video (2026-12-05): over SSH the Android app connected,
  its tunnel was up, and the computer still showed Offline. Extends ADR-0008 (who is asking) and ADR-0065 (the
  phone apps).

## Context

The phone apps' page is their own: `https://localhost` on Android, `capacitor://localhost` on the iPhone. For an SSH
computer the app opens a tunnel and syncs with `http://127.0.0.1:<port>` from that page (`mobile/web/src/transport.ts`),
so every request is cross-origin. The tunnel listens on the phone on a port it picked (another computer may hold the
one it wanted), so Host may not be wisp's port either. The app was built for this (`Tunnel.java`): it reads a `token`
from `server.json` over SSH and sends it as `Authorization: Bearer`, because any app on the phone can reach the
forwarded port.

The v2 server never had that half. `server.json` carried no token, the edge read no Bearer, sent no CORS headers, and
refused the app's POSTs on Origin (and any request on Host when the tunnel's port differed). So the app over SSH never
synced: no tasks, no alerts, Offline. Only cloud computers (the grid's device token) worked.

## Decision

1. **A loopback token.** `auth::loopback_token(master)` = HMAC(master, `loopback`), like the session and connector
   tokens: new each boot, and it tells nothing of the master. `server.json` carries it as `token`, and is now written
   0600 (the user's alone, as `secrets.json` is). The app reads it each time it connects, so a restarted wisp is fine.
2. **It speaks for the user.** `Authorization: Bearer <loopback token>` resolves to the user set, as the local page
   does (`auth::resolve`). Never through the grid's proxy: there a bearer is the grid's own or a webhook sender's, and
   the proxy already said who is asking. Any other bearer is ignored, as before (an open route's webhook may carry
   one).
3. **It stands in for Host and Origin.** With a valid token, `guard::check` skips both: DNS rebinding and cross-site
   writes are what they defend against, and neither can send a token it can't read.
4. **CORS for the apps' origins only, and only with the token** (`wisp-api::phone`). A preflight (OPTIONS with
   `Access-Control-Request-Method`) from `https://localhost`, `capacitor://localhost` or `http://localhost` is
   answered 204 with the methods and headers the app sends (it carries no token; the request after it must). An
   answer gets `Access-Control-Allow-Origin: <that origin>` only when its request carried a valid token. Without one
   nothing changes: another page on `localhost` (a dev server's) still can't read wisp.

## Consequences

- SSH computers work on the phone: list Online, tasks, replies, alerts in the background (ADR-0065's promise).
- Anyone who can read the user's `~/.wisp/server.json` can act as the user, which is already true of anyone who can
  run commands as them. The file was 0644 before; now 0600.
- No new dependency, no new kind of state: one derived token and one pure module.
- Reaches: the Android and iPhone apps (no app change: they already send it); the CLI, desktop and web page are
  unchanged (they don't send a bearer).

## Tests

- `crates/wisp-api/tests/phone_ssh.rs` `the_phone_reads_and_writes_with_the_loopback_token_and_nothing_else_does`: the
  token in a 0600 server.json; a preflight for the app's origin and none for another; a GET and a POST through another
  Host from `https://localhost` with the token, both readable; without it 403 or no CORS; a wrong token 403.
- `phone.rs` unit tests: only this boot's token, never through the proxy, never the master itself; preflights for the
  apps' origins only. `guard.rs`: the token stands in for Host and Origin.
