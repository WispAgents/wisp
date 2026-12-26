# ADR-0244: A page an agent serves opens wherever you are, and a computer shows its pages by default

- Status: accepted
- Date: 2026-12-25
- Source: owner, 2026-12-25: "When an agent create a server or something in a machine and i am connecting to it through
  the grid can we tunnel it", then "route every localhost page through the grid on phone, browser and desktop, and turn
  local pages on by default for computers on my grid. Private to me." With ADR-0049 (Preview's proxy), ADR-0064 (a box's
  pages), ADR-0182 (Design mode), ADR-0199 (My Stuff's apps on the phone), ADR-0205, ADR-0206 and ADR-0212 (another
  computer's page on this loopback). Changes ADR-0010's "off unless turned on" for local pages.

## Context

The grid already gives a page on a computer or a box an address of its own (`p<port>--<computer>--<handle>`), and My
Stuff's apps open there from a phone. Everything else in the app still said `http://localhost:<port>`: Preview, an
answer's `preview` block, Watch, Activity's servers and plain links. On the computer itself that's right, and a task on
another machine goes through `machines.forward`; from a phone or a browser it was the device in your hand. The setting
that lets pages through was off, so even the right address answered 403. And a computer's tunnel carried requests only:
no websocket, so no live reload.

## Decision

1. **One way in** (`apps/native/src/door.rs`, `App::way_to`): every page a task's computer serves is opened by it. A task
   on another machine first gets a port of the computer the app is on (`machines.forward`). If the app isn't on that
   computer either, the port goes through My Stuff's door (ADR-0199): SSH's own forward, or the grid's address. So a
   sandbox behind your computer opens on your phone, both steps in a row.
2. **Shown where it can be.** The browser app now has Preview, live `preview` blocks and Watch in place, Point included:
   the page is in a frame at the grid's address, which signs itself in. On an iPhone a web view keeps no sign-in for a
   page inside another, so there the page is shown as itself, without Point and Console. Android and Linux open it in
   the browser, as before.
3. **`grid-client.previews` is on by default**, for computers you put on your grid. One turned off stays off, and says
   so in the page's place.
4. **Websockets go through a computer's tunnel** as one HTTP/2 request marked `x-wisp-upgrade`: its body is what the
   browser says, its answer what the server says, and the answer carries the mark back once the server agreed. Pages
   only, never wisp's own socket. A computer on an older wisp answers without it: 502, and the page works without live
   reload, as before.
5. **A page is asked as from its own computer:** Host `localhost:<port>`, its own grid address as Origin or Referer said
   as that too, its own cookies passed on, a redirect to itself kept at the address it's read at.

## Who can open one

Only you: the grid checks that you own the computer on every request, by your device or by the page address's own
sign-in, which comes from a one-time link. Nothing is public, and there's no public link in this decision. On by default
means any server on `localhost` of a computer on your grid can be reached by your grid account, so:

- wisp's own port is never a page (404): asked there, wisp would take the request for one from its own computer;
- another site can't post to a page (as before), nor open its websocket: that is a GET, and the page's cookie goes with
  it, so its Origin is now checked;
- a foreign Origin is never rewritten: a dev server that checks it still refuses;
- Design mode's script answers the page around it only at that computer's own address, same scheme and port.

## Edge cases

| Case | What happens | Test |
| --- | --- | --- |
| Nothing set | the page opens | `crates/wisp/tests/serve_grid.rs` |
| Turned off | 403, a page in words for a browser, JSON for the rest | same |
| wisp's own port | 404 | same, `computer.rs` `preview_gate_tests` |
| Live reload, both ways | echoed through the grid and the tunnel; the server sees its own origin | `serve_grid.rs` |
| Another site opens the websocket with your cookie | 403 | same, `apps/grid/tests/computer_preview.rs` |
| `…grid.example.evil.test` as Origin | passed on as it is | `plugins/grid-client/core` |
| A server redirects to `http://localhost:5173/login` | `/login`, at the address it's read at; other hosts and ports untouched | same |
| A web link with `localhost` in its query | an ordinary link | `apps/native/src/door.rs` |
| A `localhost` link pressed in the browser app | the app takes the press before the browser follows it (`frame.rs` `own_pages_pressed`); the link reads and copies as written | seen in Chrome |
| The phone's link is good once | asked for again on Reload; the task's row changing asks for none | by inspection (`find_page`) |

## Consequences

- The grid and the computer both need this version for live reload; pages alone need only the app and the setting.
- No new table, command or permission. `p<port>--sb-…` (a sandbox straight at the grid) stays closed: it opens through
  the computer that keeps it.
