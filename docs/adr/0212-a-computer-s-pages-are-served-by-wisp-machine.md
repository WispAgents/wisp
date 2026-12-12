# ADR-0212: A computer's pages are served by wisp.machine, in every plugin set

- Status: accepted
- Date: 2026-12-12
- Source: owner, 2026-12-11: "Merge #1478 when green, then release and deploy the grid so sandbox previews work there".
  Found trying it on a real grid sandbox after 1.0.0-alpha.38: Preview showed "The wisp on Sandbox … is too old"
  although the sandbox ran alpha.38. Supersedes where ADR-0205 §1 and ADR-0206 §1 put the serving routes.

## Context

ADR-0205 and ADR-0206 open another computer's page (a sandbox task's dev server, its Preview proxy) on this computer's
loopback: `machines.forward` here sends each request over the machine's link to `/api/machines/port/:port`, and a
websocket to `/api/machines/socket/:port`, both registered by wisp.machines on the wisp there, under `machines:call`.

A grid box and a grid sandbox run the `box` plugin set (`crates/wisp/src/groups.rs`): everything but wisp.machines,
update, the CLI and the local sandbox providers, with every `machines:*` permission denied (a box never reaches other
computers). So on the one provider most people use, the routes didn't exist and the forward heard 404. The tests ran
the far side as a full wisp (a `loopback` machine), which has wisp.machines.

Serving a page from this computer's own loopback to the wisp that keeps it is about this computer, not about reaching
others: it belongs to wisp.machine (This Mac), which every set runs. Adding wisp.machines to the box set would bring
peers, SSH and sandbox control into every box to serve four routes.

## Decision

1. **There, wisp.machine:** `/api/machine/page/:port[/*]` (every method) and `POST /api/machine/socket/:port`,
   `POST|DELETE /api/machine/socket/:port/:sid`, as ADR-0205 and ADR-0206 describe them (the page sees itself at
   `localhost:<port>`, nothing of the link, never the wisp's own port; `x-page-status`; the socket as server-sent
   events `head`, `data`, `end`; at most 64 sockets).
2. **One permission, `machine:page`:** the user's own link reaches it (`user:full` on a laptop, the grid's bearer as
   the `box` set on a box or sandbox, `box:sandboxes` and `hub:owner` alike); `agent:session` denies it, as it denies
   `machines:call` and `machines:forward`.
3. **The wire is wisp-machine-api's `page` module:** the paths, `x-page-status`, the carried `x-page-*` headers, the hop
   headers, the size limits, `SocketOpen` and `SocketHead`. wisp.machines' forward (the other side) reads them from
   there; the two plugins share no code but that contract.
4. **wisp.machines keeps the forward** (`machines.forward`, its listener, the websocket's pipe) and no longer serves
   pages. A forward to a wisp from before this answers 404, which shows the page "The wisp on … is too old" as before:
   1.0.0-alpha.38's `/api/machines/port` was only ever reachable on full wisps, and those update with this release.

## Consequences

- A grid sandbox's and a grid box's tasks show their app in Preview, Design mode (live reload included) and Watch on
  the computer that keeps them, as every other provider's do.
- `crates/wisp/tests/serve_machine_port.rs` runs the far side as a box (`WISP_BOX=1`, the grid's proxy secret) too.
- Nothing changes in the grid, the `Channel` contract or the UI.
