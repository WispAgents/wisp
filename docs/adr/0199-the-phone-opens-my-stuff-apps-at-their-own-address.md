# ADR-0199: The phone opens My Stuff apps at their own address

- Status: proposed
- Date: 2026-12-09
- Source: owner, 2026-12-09: "Why i cannot open apps from my stuff in mobile app" → "Fix it fully … so apps open on
  the phone from any computer", then picked "own address per app (tunnel forward + grid previews)" over one
  sandboxed route under wisp's address.
- With ADR-0065 (the phone apps), ADR-0171 (SSH computers' loopback token), ADR-0122 (the phone's signed media URLs),
  ADR-0064 (pages in a box at their own address).

## Context

`stuff.launch` serves an app on a port of its own on the computer's loopback and answers `http://localhost:<port>/`.
Each app is its own origin: its `localStorage` survives relaunches (the port comes from the item's id), and wisp's API
stays out of its scripts' reach. The phone's My Stuff screen put that URL straight into its full-screen frame. The
phone app's page is its own bundle (`https://localhost`, `capacitor://localhost`), served by no wisp, so `localhost`
was the phone itself and every app showed a blank screen. The browser page avoided this through `appAddress` (the
address as served when the page is on the computer, else a plugin's preview mapping, else "runs at … (copied)"). The
phone path skipped it, and `appAddress` alone wouldn't have helped: the Android app's `https://localhost` reads as
loopback, so it would have kept the same URL.

We looked at one route under wisp's address (`/api/stuff/<id>/app/…`) and rejected it. The apps load root paths
(`/_wisp/pane.js` in every starter). Every app would share one origin, so their storage would collide, and over an SSH
tunnel that origin is the tunnel's port, which can change. Over the tunnel the app's scripts would also be
same-origin with wisp's API, which trusts loopback. Sandboxing them to close that hole takes `localStorage` away too.

## Decision

1. **A transport says where a port opens.** `Transport.pageUrl(port, path)` (`PeerHttp.page`) answers
   `{url, open: 'frame' | 'browser'}`, or rejects with why. A transport without it (the desktop, the web page) is
   unchanged.
2. **SSH computers: the tunnel forwards the app's port too.** The native bridge gains `forward({id, port}) → {port}`
   (Android `Tunnel.forwardPort` over sshj, iPhone `Tunnel.forwardPort` over swift-nio-ssh). It listens on the same
   port on the phone when that's free, so the app keeps its origin and storage from one open to the next. Forwards
   are made on request on the open session, kept for it, and closed when it drops (the next open makes them again).
   The frame loads `http://127.0.0.1:<port>/`. Host is loopback, so the app's server serves it as on the computer.
   An older native side without `forward` answers "Update the wisp app". A machine reached through the computer
   (`via`) answers that its pages open only on it.
3. **Grid computers and boxes: the grid's preview address, in the in-app browser.** `GET /_grid/preview?port=&path=`
   at the computer's or box's own address, with the device's token and `Accept: application/json`, answers
   `{url}`: the same one-time link a browser is redirected to. Computers get that link, the `/_grid/auth` ticket
   sign-in and the preview's own cookie (`Credential::Preview`, host-only) as boxes have had since ADR-0064. The
   phone opens the link with `platform.openInApp` (a Custom Tab, `SFSafariViewController`). A frame inside the app
   can't keep that cookie: it would be a third-party cookie, which WebKit and Android WebViews block.
4. **A computer shows the port of an app you launched.** `wisp.stuff` provides `stuff.apps` (`RunningApps.serves(port)`).
   `wisp.grid-client` lets a preview through to such a port even with *Show local pages in previews* off. Any other
   port still needs that setting.
5. **The phone's fallback:** a plugin's preview mapping for the URL (`appAddress`'s maps, never its "this page is on
   the computer"); else the address is copied and the toast says where it runs, never a blank frame.

## Consequences

- My Stuff apps open on the phone from SSH computers (in the frame, as on the computer) and from grid computers and
  boxes (in the in-app browser, signed in to that address alone). The grid needs a deploy for the JSON link and
  computer preview sign-in. Until then a grid computer's app says the grid can't show its pages yet.
- On an SSH computer the forwarded port is open on the phone's loopback while the session lasts, so other apps on
  the phone can reach it. That is what any local process on the computer can reach already: the app's files and its
  own database, never wisp's API.
- No new dependency and no new kind of state. There's one new service (`stuff.apps`), one additive bridge method and
  one additive grid answer.
- Reaches (ADR-0040): the Android and iPhone apps. The desktop, web page, CLI and agents are unchanged (an agent
  launches an app with `stuff.launch` and reads its URL on the computer).

## Tests

- `apps/grid/tests/computer_preview.rs`: the phone's JSON link at a computer's address, the ticket once and at its own
  address only, the preview cookie (host-only) through the tunnel with `x-wisp-preview` and nothing of the grid's
  sign-in passed on, a post from elsewhere refused, signed out → back for a link. `preview.rs`: a box's link as JSON.
- `plugins/grid-client` `a_my_stuff_app_shows_through_the_grid_with_local_pages_off_adr_0199`.
- Android `TunnelTest.aMyStuffAppsPortIsForwardedOnTheOpenSessionAdr0199`, iPhone
  `TunnelTests.testAMyStuffAppsPortIsForwardedOnTheOpenSession`: refused before the tunnel is up, wisp's own port is
  the tunnel, the app's port forwarded and kept, closed with the session.
- `mobile/web/test/transport.test.ts` `pageUrl: …`: the SSH forward in a frame, the grid's link in the browser, its
  refusal in its words, an older native side or grid.
- `plugins/stuff/ui/test/open-here.test.ts` `the_phone_opens_a_launched_app_…`: never the phone's own localhost.
