# ADR-0191: wisp for Chrome: point at any page and start a task

- Status: proposed
- Date: 2026-12-07
- Source: owner, 2026-12-06/07: "a wisp Chrome extension, similar to Design mode: a new way to start tasks; point,
  select and create a task from there easily". Mocks in `design/mockups/chrome-extension.html`; the owner picked
  **A · Point & ask**, "and make sure the composer looks the same as we have in wisp". Extends ADR-0008 (who is asking),
  ADR-0171 (a token that stands in for Origin) and ADR-0028 (user capability sets with an API key).

## Context

Design mode (ADR-0180, #1379) lets you point at an element of the app a task runs and send it to the agent. Most of
what you want changed is somewhere else first: your staging site, production, a bug in a page you're on, a design
you like. Getting it into wisp today is a screenshot, a copy of the URL, a hunt for the selector, a switch of window
and a paste. The extension makes that one gesture in the browser you already use (ADR-0040: meet users where they
work).

A page in Chrome can't talk to wisp: `guard::check` refuses any write whose Origin isn't wisp's own, and it must keep
refusing every web page. An extension's pages and service worker have their own origin
(`chrome-extension://<id>`), can reach `http://127.0.0.1` with host permissions, and are out of any web page's reach.

## Decision

### 1. The extension (`apps/chrome`, Manifest V3, TypeScript + Solid)

- **The way in:** the toolbar icon (a popup: *Point*, *Area*, *Page*, whether this browser is connected and the code
  while it asks, *Open wisp*, wisp's address), the shortcut ⌥⇧W (Alt+Shift+W), and the page's context menu (*Point at
  something for wisp*; on a selection, *Ask wisp about "…"*, which opens the composer with the text as the pick). Nothing runs on a page until one of these is used (`activeTab` + `scripting`; no content script on
  every site, no `<all_urls>`).
- **Pointing:** an overlay in a closed shadow root: the element under the pointer outlined with its selector and size,
  a small toolbar (Point · Area · Page, *Click to pick · Shift adds more · Esc*). A pick is the element's tag, text,
  selector, HTML (no scripts, handlers, form values or inline images) and computed styles, cut as Design mode's
  `pick.ts` cuts them (one pick well under 2,000
  characters), plus a screenshot (`captureVisibleTab`, cropped to the pick in the service worker with
  `OffscreenCanvas`).
- **The composer is wisp's own.** It is an extension page (`compose.html`, a web-accessible resource) in an iframe the
  overlay places beside the pick. It renders `@wisp/ui`'s real `Launcher` (New task's box) with the kit's CSS and
  tokens, light and dark from the system: the picks as chips over the prompt, the project selector (the palette's
  list, as ⌘P's), the harness pill (the kit's `HarnessPicker`: harness, model, thinking) and mode, Start. The frame's
  page is the whole window and see-through (`data-surface="clear"`: the page's colour scheme, a transparent body), so
  the box sits by the pick (the kit's `Float`) and its pickers open as they do in wisp. The overlay itself is drawn
  over someone else's page, so its few rules live in its shadow root, with the kit's values: the one UI here that
  isn't the kit's. The page can't read, style or script it (another origin); the overlay and the iframe talk only
  through the extension's messaging, never `window.postMessage`.
- **After Start:** a card in the page's corner follows the task (its title, harness · project · what it's doing,
  *Open in wisp*, *Reload when done*). *Open in wisp* opens `<wisp>/task/<id>`.
- **Which wisp:** `http://127.0.0.1:4477` unless the popup's address field says another (a non-local one asks Chrome
  for that host first). A grid computer later.
- **Chrome's API is typed by hand** (`apps/chrome/src/chrome.ts`, only what the extension calls): no `@types/chrome`
  dependency.

### 2. Pairing: the person at wisp says yes, no key is pasted

- `POST /api/browser/pair` `{ name }` and `GET /api/browser/pair/:id` are open routes (`http::OPEN`) that check their
  own caller: the Origin must be an extension's (`chrome-extension://`, `moz-extension://`), and Chrome won't let a web
  page send that Origin. Refused while `browser.enabled` is off. At most 3 requests wait at once; one waits 10 minutes.
- A request is a row on `plugin:wisp.browser:pairs`. wisp shows it at the top of the task list and in
  Settings → Chrome: *Chrome wants to start tasks · code 4821 · Allow / Deny*. The extension shows the same code.
- **Allow** makes the browser's key (32 random bytes, hex) and keeps it in `secrets.json` as `browser.<id>`, never in
  the database. The extension polls `GET …/pair/:id` with the request's own secret (given only to the requester) and
  gets the key once.
- Each browser speaks with its own capability set, `custom:browser-<id>` (ADR-0028's `define_capability` and
  `define_capability_key`, which `kernel:caps` already gives a plugin: no private API). It allows `browser:compose`,
  `browser:start`, `browser:task`, `browser:revoke` (itself only: *Disconnect* in Chrome; another browser's id is
  refused) and `stuff:save` (the screenshot's upload), nothing else: no reading tasks, files, settings or secrets.
  **Remove** in Settings (or `browser.revoke`) drops the set, the key and the row.
- `browser.allow` and `browser.deny` are `ui-only`: only the person at the screen lets a browser in, never an agent.

### 3. The edge: an API key stands in for Origin, for an extension

A request carrying a valid `x-wisp-key` whose Origin is an extension's skips the Host and Origin checks, as
ADR-0171's loopback token does: what they defend against (DNS rebinding, cross-site writes) can't send a key it can't
read. Any other Origin with a key is checked as before; never through the grid's proxy. Chrome sends no CORS
preflight for an extension with host permissions, so no CORS headers are added.

### 4. The plugin `wisp.browser` (`plugins/browser/{api,core,host,ui}`)

- `browser.enabled` (off by default): Settings → Chrome holds the switch, how to install, the browsers paired (last
  used, Remove) and the requests waiting.
- `browser.compose { url }` (read): what the composer needs in one call: the projects (`runtime.folders`), the
  harnesses that can run (`runtime.agents`), the default harness and mode, and the project this page belongs to with
  why.
- `browser.start { url, title, picks, prompt, cwd, agent, mode, model, attachments }`: the prompt as the user wrote it,
  then each pick as a line the agent reads (where, what, selector, HTML, styles), then `runtime.create` with the
  screenshots as attachments. It remembers the page's origin → project for next time.
- `browser.task { id, wait }` (read): the task's title, state and what it's doing; with `wait`, it answers when that
  changes or after 25 s (one request open per card, not a poll loop).
- `browser.pairs` (read), `browser.revoke { id }`.
- **Which project:** a `github.com/<owner>/<repo>` page → the project whose `origin` remote is that repo; otherwise the project last used on
  this origin (`localhost:<port>` included: a dev server's page goes where you sent it last time); otherwise your only
  project; otherwise none, and the selector asks. (A task's preview port isn't kept on the server, so mapping ports to
  tasks was dropped for site memory.) Pure, in `wisp-browser-core`, with its reason.

### 5. Reaches (ADR-0040)

- wisp's UI: Settings → Chrome, the pairing card. The phone and the TUI show the pairing card's words in Notifications
  only through the existing ask path later; pairing is a desktop act.
- Agents (MCP): `browser.pairs`, `browser.compose` (which project a URL belongs to), `browser.start` (an agent can
  start a task from a page someone sent it, with its picks) and `browser.task`, in `agent:session`'s set. Never
  `browser.allow`, `browser.deny` (ui-only) or `browser.revoke`: letting browsers in or out is the person's.
- **The agent's writes, exactly** (this block supersedes ADR-0190's and adds `browser.start`, which runs as the agent's own task does: its mode or lower; `serve_mcp_tools` reads the newest one):

```agent-writes
connectors.call
crew.agent.kit
crew.ask
crew.assign
crew.checkin
crew.export
crew.reply
crew.wake
crew.wakeMentions
devices.agent
git.checkout
git.clone
git.commit
git.restoreTurn
git.revert
git.stage
goal.check
goal.drop
goal.pause
goal.resume
goal.set
history.resumeRequest
later.add
later.agent.schedule
later.cancel
later.cancelPlan
later.done
later.edit
later.editPlan
later.park
later.plan
later.tick
machines.bring
machines.carry
machines.dropCopies
machines.route
machines.send
machines.uncarry
mcp.rpc
runtime.agent.message
runtime.agent.tag
runtime.agent.task
runtime.agent.watch
runtime.answer
runtime.appState
runtime.approval
runtime.archive
runtime.ask
runtime.btw
runtime.btw.drop
runtime.card
runtime.compact
runtime.create
runtime.delegate
runtime.followUp
runtime.forLater
runtime.fork
runtime.held
runtime.markRead
runtime.moveStuck
runtime.note
runtime.pin
runtime.probe
runtime.projectRun
runtime.queue.cancel
runtime.queue.edit
runtime.queue.merge
runtime.queue.order
runtime.queue.sendNow
runtime.queue.text
runtime.quick
runtime.quickCancel
runtime.release
runtime.rename
runtime.rerun
runtime.restoreSession
runtime.reveal
runtime.setAgent
runtime.setLean
runtime.setMode
runtime.setState
runtime.settle
runtime.setup.ask
runtime.stop
runtime.terminal
runtime.unask
sandbox.bring
sandbox.dismiss
sandbox.drop
sandbox.launch
sandbox.own
sandbox.place
sandbox.retry
sandbox.seed
sandbox.start
secrets.ask
ship.agent.pr
ship.agent.run
stuff.addStarter
stuff.agent.save
stuff.launch
stuff.receive
stuff.remove
stuff.removeUpload
stuff.resetData
stuff.restore
stuff.reveal
stuff.save
stuff.stop
stuff.update
terminal.agent.preview
threads.fresh
threads.notesUpdate
workflows.edit
workflows.run
workflows.stop
browser.start
```

- The extension itself is the new place: Chrome. Firefox (`moz-extension://`) later from the same code.

## Consequences

- One gesture from any page to a running task, with the element, its HTML and styles, and a screenshot.
- A web page can't start a task: it can't send an extension Origin, can't read the key, and can't reach the composer.
- A paired browser can start tasks (which run code as the user) and nothing else; removing it in Settings stops it
  at once. Starting a task is the user's power, so the key is a secret as `server.json`'s token is.
- New: one plugin, one app (`apps/chrome`), no new dependency in Rust; the extension's build uses the workspace's Vite
  and Solid. Publishing to the Chrome Web Store needs a developer account (one-time US$5); until then it loads
  unpacked from `apps/chrome/dist`.

## Edge cases (each with a test)

- A pair request from a web page's Origin, from no Origin, while the switch is off, or a fourth at once: refused.
- The key is handed out once, only with the request's secret; a denied or expired request gives none.
- A revoked browser's next call: 403. A browser revoking another: refused. Restarting wisp keeps paired browsers working (sets and keys loaded at start).
- A key with a web page's Origin: refused on Origin as before; through the proxy: no bypass.
- The browser's set can't read a task's transcript, settings or secrets (`runtime.get`, `settings.get`: 403).
- Picks are cut to size whatever the page sends; a page that changes its DOM under the pick still gives a pick.
- The prompt with no text but a pick still starts (the pick says what); with no pick and no text Start is off.
