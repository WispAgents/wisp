# ADR-0182: Design mode: the app beside the chat, review pins, and an agent that drives the preview

- Status: accepted (the owner picked B "Review pins" of `design/mockups/design-mode.html`, 2026-12-06)
- Date: 2026-12-06
- Source: the owner, 2026-12-06: "press a button in the header and you go to task full screen (no side bar tasks),
  the chat goes to the left in smaller width + preview to the right, a button to undock the preview … have all the
  design tools like point, select area etc."; then "make sure the agent has full control of the preview (suggest
  opening it, reload, change url …), how we find the preview url, size selectors and debug tools"; then "apps
  created (that we can publish) can be opened in Design mode from the chat or from My Stuff so the user can update
  them". Extends ADR-0049 (the preview's proxy and Pick element).

## Context

The side panel's Preview (ADR-0049) runs the task's app and shows it in a narrow pane, with Pick element putting one
element's selector in the reply box. Reviewing UI that way is slow: the pane is small, the list of tasks takes room,
one pick is one line of text with no picture, and the agent can't see or steer what the user looks at. Agents that
make UI (and the apps they keep in My Stuff) need a review loop: look at the real page, mark what's wrong in place,
send it as one round, see which marks the agent dealt with.

## Decision

1. **A new UI plugin, `wisp.design`** (`plugins/design/ui`), owns Design mode. It talks to others only through their
   commands and the shell's inputs (ADR-0003): wisp.terminal runs the app and the preview, wisp.runtime takes the
   follow-up, wisp.stuff's commands launch an app. Nothing in the shell or in another plugin names it, except
   wisp.stuff opening its dialog view by id (`design.edit`), as the shell opens `stuff.page`.
2. **The layout is a side view with `focus`.** `ViewDef.focus` (additive) tells the frame that this side view wants
   the room: with a task open in the split layout, the task list hides, the chat keeps a 400 px column (dragged: at
   least 320) and the view takes the rest (`focusPanel`). The stage is `design.stage`; Design in the task's head
   (`shell.task:head`, kit `HeadButton`: a pen nib, with the word Design beside it while the head has room, boxed like
   Ship), ⇧D and ⌘K toggle it. Not on a phone (no room for both).
3. **Undock is `popOut(shell, side)`, exported by `@wisp/shell`** (a function, not a method of the shell, so the
   first screen never loads it; `ShellContext.solo` is additive): the same app at the pane's address with
   `?window=side`, which draws that pane alone (`solo`, kit `SoloPane`, the shell's lazy `SoloApp`). The desktop app makes it a second window
   (`on_new_window`), a browser a popup, one window per pane and task (a named window: Undock again brings it
   forward). The windows talk over a `BroadcastChannel`: the undocked one says it's up (the head's Design shows
   Undocked); Dock in it, or closing it, puts the stage back beside its task in the main window.
4. **Review pins** (pick B). The stage's bar has Pin (an element), Area (a dragged box), Draw (strokes) and Shot (the
   page). Each makes a numbered note. The note is drawn on the page where it was made, kept per task in the plugin's
   persisted store, and shared between windows over a `BroadcastChannel`. A note has its words, where it is
   (selector, tag, text, an area's elements, a drawing's nearest element), its markup and computed styles, the page
   and viewport, and a screenshot when the page can be drawn. Notes go out as one round:
   - with the next message from the reply box (a prompt source's `pending`, now able to send `files`), or
   - alone with Send notes (on the stage, and in a tray over the reply box).

   They go in one `<design-notes>` block, numbered as on the page, with each screenshot as an attachment named
   `design-<n>.png`. Pin states:
   - draft (red)
   - sent (accent): the task's turn count is kept with it
   - done (green): once a later turn has ended. Worked out on display, never written.

   Clear done removes the green ones.
5. **The page's script is `design.js`, served by the preview's proxy** beside pick.js (`/__wisp/design.js`, injected
   in every HTML page it serves). It talks to its parent only (`{wisp:'design'}`), only when asked: tools, pins,
   show, shot, back, forward, reload. It always reports the console (log, info, warn, error), uncaught errors,
   unhandled rejections, failed fetch/XHR requests, and each page shown (SPA navigations too), batched to the
   parent and POSTed to the proxy (`/__wisp/log`). The proxy keeps the last 400 lines per task (a body over 256 KB
   is refused with 413). A screenshot is the page redrawn from its DOM and same-origin stylesheets in an SVG,
   images inlined. It's best effort: a page with more than 6000 elements, or one that fails to draw, sends its note
   without a picture. It never reads a password field's value.
6. **How the preview finds the app** (the owner's question). In order:
   1. A server attached to the task's preview (`terminal.preview.attach {id, port, path, label, stuff}`: a My Stuff
      app, one the agent started, a port typed in the stage).
   2. The task's app, running (wisp.terminal's run).
   3. Else the folder's guessed command (`.wisp/worktree.json`'s run, or the package's dev or start script), started
      at once.
   4. Else the stage asks for a command, or the port of a server already running.

   Every page goes through the task's proxy, so the tools work and the origin stays the same across attaches when
   the port is free.
7. **The agent drives the same preview with `wisp_preview`** (MCP, every harness, labelled "Driving the preview";
   `terminal.agent.preview`). Actions:
   - `status`: what runs, where, the size, the console's errors
   - `open`: a card over the reply box with Open Design, a path and a note; dismissed per ask
   - `go`: a path of the app, or `http://localhost:<port>/…`, which attaches that server
   - `reload`
   - `size`: desktop 1440×900, laptop 1280×800, tablet 768×1024, phone 390×844, full, or `<w>x<h>` with each
     side 200–4000
   - `logs`: errors and failed requests, or `all`
   - `run`: the folder's command or `command`
   - `stop`
   - `attach`: a port

   Only servers on this computer, never another host. The task's row carries the result as
   `ext["wisp.terminal"].preview` (`PreviewState {seq, path, viewport, reload, suggest, attached, label, stuff}`),
   so every window showing the stage follows `seq` (path, size) and `reload`. A size the agent sets applies only
   when it changes, so the user's own pick survives the agent's `go`. `terminal:agent.*` joins the agent's
   capability set. wisp.terminal writes that slot itself (its own `ext` slot, with the root call: the agent's
   capability set never gets `runtime.setExt`), and a write that fails fails the tool call rather than reporting
   an action that no window will follow. The preview state survives a restart of wisp: the first read of a task
   after start re-points the proxy at the attached server if it still answers, and otherwise clears the attach.
8. **My Stuff apps open in Design mode** from their card in an answer (a new shell input `shell.block:stuff`, under
   the `stuff` block, kit `StuffBlockAct`) and from their menu on My Stuff (*Edit in Design mode*). Both open
   `design.edit`, which does three things:
   - It launches the app (`stuff.launch`).
   - It attaches it to the task that made it, with the app's id (`stuff`). If that task is gone, it starts a new one
     on your New task defaults, asked to read the app first.
   - It opens the stage there.

   With `stuff` set, the notes and `wisp_preview status` tell the agent to read the app with `wisp_stuff id=`, save it
   with `wisp_save id=` (a new version), then `wisp_preview action=reload`.
9. **The stage's debug tools**:
   - a URL bar: shows `localhost:<app port><path>`; takes a path, or another local address (attached)
   - back, forward and reload
   - Open in browser (the app's own address, not the proxy's)
   - a size menu (Fit, the presets, Custom…, Rotate): the page keeps its CSS pixels, so its media queries see the
     size; it's scaled down to fit, never up
   - a Console drawer: the page's console with an error badge, Errors only and Clear, and a Server tab with the dev
     server's output (a terminal you can type in)
10. **Off by default** (D-0023): `terminal.design`, *Design mode* in Settings → General (tasks group). Off, there's
    no Design button, shortcut, card or menu item; the script in the preview only reports the console (its tools wait for a stage that never asks), and `wisp_preview`
    answers "Design mode is off on this computer … describe what to look at in words".
11. **The agent's writes, exactly** (this block supersedes ADR-0176's; `serve_mcp_tools` reads the newest one):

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
```

## Edge cases

- **Another computer** (a wisp Grid page, a phone): the proxy's localhost isn't the page's. The stage says to open
  wisp on the computer the task runs on; the head's Design isn't offered on a phone.
- **The page is hostile or huge.** Everything it sends is cut:
  - a note's text 120 characters, markup 1200, styles 600
  - a screenshot over 3 MB is dropped
  - 40 notes per task
  - a console line 2000 characters, 400 lines kept, a report over 256 KB refused

  Pins repaint on DOM changes, never on their own (a MutationObserver that saw its own marks repainted every
  frame).
- **The app stops or restarts elsewhere** (Stop in Preview, the agent's `run`): the stage follows the row's run mark.
  A server attached gives way when the task's own app starts.
- **A send is refused**: notes sent alone go back to drafts with a toast. With the reply box they stay drafts until
  a send takes them (`back` is a no-op). A screenshot that fails to upload leaves its note without a picture (its
  words say no screenshot).
- **The popup is blocked**: Undock says so (allow pop-ups) and the stage stays docked.
- **Two windows on one task**: the notes, their states, Dock and Undock stay in step over `BroadcastChannel`. The
  row's preview state is the server's, the same everywhere.
- **The task that made a My Stuff app is gone**: a new task starts on your defaults (Full auto when none are saved,
  as New task does), told which app to read.
- **Another site frames the app** (the proxy lets any page frame it): `design.js` answers and reports only to a
  parent on this computer (a loopback origin, or the desktop app's), and posts to that origin only; the proxy takes
  console reports only as JSON from its own origin. Nothing another site sends reaches the agent as the page's errors.
- **The agent fixes an error and reloads**: each full page load starts the agent's console again (the stage's keeps
  its lines, as a browser's with Preserve log). A single-page app's moves keep it.
- **The agent sets a size**: only the size changes. The page stays where the user took it; `go`, `open` and an
  attach move it (`PreviewState.go`). `go` to the task's own app lets go of what was attached; stopping the app keeps
  an attached server's proxy.
- **Design mode switched off**: the proxies stop putting `design.js` in the pages (the setting as last read when the
  stage, the Preview panel or the agent asks), `terminal.preview.attach` is refused, and drafts left behind stay
  hidden and go with nothing.
- **Two windows change notes at once**: each sends the pins it set and the ids it dropped, never its whole list, so
  both changes stay. A Send while the notes upload (a double click, the tray and the stage) sends them once: they show
  as sent at once, and go back to drafts if refused.
- **The undocked window reloads**: the main window waits 1.5 s for it to say it's back before it docks the stage;
  a main window that loads anew asks the undocked ones to say so.
- **Notes pile up**: a note's words are saved 300 ms after typing stops (or when the field is left), not per key,
  and a task's notes nobody touched for 30 days go.

## Where it reaches (ADR-0040)

- In wisp: the stage, the head's Design, ⇧D, ⌘K, the tray and card over the reply box, My Stuff's menu, the stuff
  card in answers, and Settings.
- From the harness: `wisp_preview` in every harness's MCP tools. Its notes come back as the user's message, so any
  agent reads them.
- Not CI or chat: nothing to show there.

## Consequences

- wisp.terminal grows a preview state on the task's row and two commands: `terminal.agent.preview` (agent-only) and
  `terminal.preview.attach` (ui-only, My Stuff and the stage). Its proxy serves one more script and takes console
  reports.
- The shell's contract grows, all additive:
  - `ViewDef.focus`
  - `ShellContext.solo`, and `popOut` / `canPopOut` exported by `@wisp/shell`
  - `PendingPrompt` with `files`
  - the `shell.block:stuff` input
  - `BlockContext.stuffActs`
  - the kit's `DesignStage`, `DesignStart`, `HeadButton`, `SoloPane` and `StuffBlockAct`, and the icons design (a pen
    nib), area and undock (Draw uses pen, Dock uses panel)
- The stage's code and stylesheet load on first use (a lazy view, `design-stage.css` imported by it). The plugin's
  entry is its two views, with no strings, and their code is imported from its later part, so their preload lists
  aren't in the first page either. The head button (kit `HeadButton` and `head-button.css`), the tray, the Settings
  row, the stuff card's action, ⇧D and ⌘K come with that later part, after the first screen (ADR-0011). Undock's
  window code is an export (`popOut`) that only the stage loads.
- **The desktop first screen's JS budget goes from 173.0 to 173.5 KB br** (`tools/budgets.ts`,
  FIRST_SCREEN_BUDGETS). The first screen has to carry the two views (a link or the last place opens them at start;
  the shell reads a view once, when it draws it), the focus layout in the frame, the undocked window's switch and one
  shell input: about 0.35–0.4 KB br after the cuts above, with main 0.29 KB under its budget. The chunk hashes in
  the first page's preload list move brotli's result by up to ±0.1 KB from build to build, so a few bytes under the
  old budget would fail at random. The CSS budget is unchanged: the CSS Design mode adds loads with it.
