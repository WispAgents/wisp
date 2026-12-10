# ADR-0205: Another computer's page opens on this one's loopback: `machines.forward`, over the machine's own link

- Status: accepted
- Date: 2026-12-10
- Source: owner, 2026-12-10: "check how sandbox work with previews and design mode user should feel like the task is
  run locally and can see it", then "it should just work for all providers not only grid". With ADR-0049 (Preview's
  proxy, a per-task localhost port), ADR-0064 (a box's pages at the grid's preview address; sandboxes' stay off),
  ADR-0182 (Design mode's stage), ADR-0192 (sandbox providers are pluggable).

## Context

A sandbox task (any provider: wisp Grid, Docker, a cloud account) and a machine's task run on another computer. Its
app listens on *that* computer's `localhost`, and so does the Preview proxy that Design mode loads (ADR-0049). The app
in the user's window treated every task's `localhost:<port>` as this computer's: the frame showed nothing, or worse,
whatever the user had running locally on the same port. ADR-0064's grid address (`p<port>--<handle>`) fits a grid box
the window is on, not a sandbox (it stays off there) and not other providers.

Every computer wisp keeps is already reached over one link, the machines plugin's `Channel` (`machines.transport@1`):
the sandbox providers, SSH and loopback machines all give one. It carries HTTP requests to the other wisp's `/api`.

## Decision

1. **There (the computer running the page):** wisp.machines registers `/api/machines/port/:port[/*]` (every method,
   `machines:call`, bodies up to 64 MB). It passes the request to `127.0.0.1:<port>` as the page's own: `Host` and a
   loopback `Origin`/`Referer` become `localhost:<port>`, wisp's own headers (`authorization`, `x-wisp-*`,
   `x-forwarded-*`) are dropped, redirects are not followed and a `Location` on that port comes back as a path. The
   page's `content-type`, `origin` and `referer` travel as `x-page-*` (wisp's API takes JSON or octet-stream only), and
   the answer always comes back 200 with the real status in `x-page-status` (the channel client would follow or refuse
   others). wisp's own port is refused; nothing listening answers a small page, 502.
2. **Here (the wisp keeping it):** `machines.forward {id, port} → {port}` opens a listener on `127.0.0.1:0` the first
   time and gives the same one for as long as this wisp runs (scoped: switching the plugin off closes it). It takes only
   a loopback `Host` (403 otherwise, so another site can't reach it by DNS rebinding) and sends each request over the
   machine's channel, non-passive (it wakes a sleeping sandbox). The command is `ui-only` and denied to agents
   (`agent:session`): an agent's page is on its own computer already.
3. **The UI:** wisp.machines adds a `previewAddresses` entry: another computer's task's `localhost:<port>` loads at
   `localhost:<forward>`. `@wisp/shell` gains `pageAddress(shell, home, task)`, the plugins' mappings composed: another
   computer's task never falls back to this computer's localhost, and a forward on this wisp's loopback asked from a
   window elsewhere (a grid box's page) is mapped again as this wisp's own page (ADR-0064's address). Preview's frame,
   Design mode's stage (frame, `postMessage` origin, console addresses, Open in browser) use it for another computer's
   task, and so do the Watch pane's url (`wisp_watch`) and an answer's `preview` block (blank until the forward opens,
   never this computer's same port); this wisp's own tasks load as before. The address bar keeps showing the app's own
   `localhost:<port>`.
4. **The rest of the task page:** `/api/peer/<machine>/api/*` (round 18's proxy) carried only the sync protocol
   (`/events`, `/cmd`), so on any sandbox task Preview's app output (`/sessions/:id/run`), the Shell tab
   (`/sessions/:id/shell`), an answer's files and uploads answered 404 (found on a real grid sandbox). It now forwards
   the peer's whole API, every method, streams as they come, with a file's name, caching and range headers both ways;
   same permission (`machines:call`), same wake for a sleeping box.

## Edge cases

| Case | What happens | Test |
| --- | --- | --- |
| path, query, Host, Origin, cookies, a form POST | arrive as the page sent them, as its own | `crates/wisp/tests/serve_machine_port.rs` |
| a redirect to the same port | relative `Location`, followed by the browser | same |
| a foreign `Host` on the forward | 403 | same, and checked by hand |
| the other wisp's own port | refused (client error) | same |
| nothing listening there | 502 page "Nothing answers on port N there yet." | same |
| the forward still opening | no frame (never this computer's localhost) | `packages/shell/test/page-address.test.ts` |
| a window that isn't on loopback | the forward mapped again as this wisp's page, else nothing | same |
| loopback port parsing, path/query/hash kept | | `plugins/machines/ui/test/page.test.ts` |
| the other wisp predates the route (404, no `x-page-status`) | a page in words: update wisp there, then reload | checked on a grid sandbox (alpha.35) |
| an answer's preview block before the forward opens | `about:blank`, then the page | `page-address.test.ts` (`blockPreview`) |
| a task's run output, shell, files through `/api/peer` | the peer's own answer, streams as they come | `serve_machine_port.rs`, Shell and Preview checked in Chrome |

## Not in this decision

- **WebSockets** (a dev server's hot reload) aren't carried: the channel has no upgrade. The page loads and works;
  Reload shows a change. A later ADR may add a socket hop.
- The other wisp must have this route: a sandbox on an older wisp shows "update wisp there" until its image updates.

## Consequences

- A sandbox task's Preview and Design mode look and behave as a local task's, for every provider and SSH machines.
- New permission `machines:forward` (denied to agents) in `crates/wisp-kernel/capabilities.json`.
- Supersedes ADR-0064's "sandboxes' previews stay off" for this path only: the grid's `p<port>--` address stays off for
  sandboxes.
