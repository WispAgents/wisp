# ADR-0206: A page's websocket over the machine's link: one streamed answer down, ordered requests up

- Status: accepted
- Date: 2026-12-10
- Source: owner, 2026-12-10: "Carry websockets for sandbox pages: write the ADR and build it across the machines link,
  wisp's routes and the grid". Follows ADR-0205 (a port of another computer on this loopback), which carried pages but
  not websockets.

## Context

ADR-0205 opens another computer's page (a sandbox task's dev server, its Preview proxy that Design mode loads) on this
computer's loopback, every request sent over the machine's link. A dev server's live reload (Vite, Next, webpack) is a
websocket, and nothing on that path upgrades: the link (`machines.transport@1`'s `Channel`) carries requests and
streamed answers, wisp's routes (`wisp_kernel::http::Route`) take a whole body and give a `Response`, and the grid's box
proxy passes requests. So a sandbox page loaded, but a change didn't show until Reload, and some dev servers' clients
retried the socket forever.

Adding an upgrade to each layer (a `Channel::connect`, a raw upgrade route kind, the grid's proxy) changes two
contracts every transport implements and every plugin's routes use. What the link already does is enough: a streamed
answer as it comes (server-sent events, which every hop already passes without buffering), and requests in order.

## Decision

1. **There (the computer running the page), wisp.machines:**
   `POST /api/machines/socket/:port` (`machines:call`, JSON `{sid, path, headers}`) opens a TCP connection to
   `127.0.0.1:<port>` (never the wisp's own port), writes the upgrade as the page sent it (seen at `localhost:<port>`,
   nothing of the link: ADR-0205's `page_headers`; a path or header with a line break is refused), and answers a
   stream of server-sent events: `head` (the dev server's status and headers), `data` (base64 bytes), `end`.
   `POST /api/machines/socket/:port/:sid` (octet-stream, up to 256 KB) writes bytes to it, in the order they come;
   `DELETE …/:sid` closes it. At most 64 sockets open per wisp; a socket goes when its stream ends either way.
2. **Here (the forward's listener, ADR-0205):** it serves with upgrades. A `Upgrade: websocket` request opens a socket
   there with a random 128-bit id, waits for the `head`, and answers the browser with the dev server's own handshake
   answer (`101` with its `Sec-WebSocket-Accept`, protocol and extensions); anything else (the dev server refused, an
   older wisp there) is answered as an error and the page's client retries as it would locally. After the 101 the
   bytes are piped, never read: down from the stream, up one request at a time (in order, up to 256 KB each). Either
   side ending ends both and closes the socket there.
3. **The frames are the page's own.** The browser and the dev server speak websocket to each other end to end (the
   key and its answer pass through), so compression, subprotocols, pings and binary frames work unchanged, and a proxy
   in between (the Preview proxy, ADR-0049) pipes them as it already does.
4. **Every transport, no change to the link or the grid:** the grid's and sandboxes' links set no timeout unless asked;
   the grid's box proxy (`edge_reach.rs`) passes a streamed answer as it comes and a request whole; SSH and loopback
   machines are HTTP to the other wisp. So Docker, cloud and grid sandboxes and SSH machines all carry it.

## Edge cases

| Case | What happens | Test |
| --- | --- | --- |
| the handshake as the page sent it, the dev server sees itself at `localhost:<port>` | its key, Host, Origin | `crates/wisp/tests/serve_machine_port.rs` |
| a first frame sent with the 101 | reaches the page after the handshake | same (`hello`) |
| a 700 KB message up | in 256 KB requests, in order, back whole | same |
| a path or header carrying `\r\n` | refused / dropped: nothing slips into the upgrade | `sockets.rs` unit test |
| events split across chunks | read whole | `sockets.rs` unit test |
| a dev server that refuses the upgrade, an older wisp there | the browser hears an error, its client retries | by reading |
| the page closes, the dev server closes, the link goes | both ends close, the socket goes there | by reading; checked in Chrome |
| Vite's live reload in Design mode on another computer's task | an edit shows without Reload | checked in Chrome |

## Consequences

- A sandbox task's Preview, Design mode and Watch update live as the agent edits, as a local task's do.
- A page held open with a socket counts as use of its sandbox (its stream is in flight), as a local tab keeps a dev
  server busy: the sandbox sleeps once the page closes.
- Each message up is one request over the link: fine for live reload and small app sockets, not for a socket that
  streams a lot upward (a big upload over a socket). A link-level stream could replace the requests later without
  changing the routes' contract for pages.
- ADR-0205's "no WebSockets yet" is lifted.
