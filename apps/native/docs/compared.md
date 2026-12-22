# The native desktop app, compared with the current one

Read against `docs/v1-features.md` and the browser UI's own commands, 2026-12-22. Each line was tried in the running app
on a scratch wisp with fake agents, unless *Not tried* below says otherwise.

## Works in both

- **Tasks:** start, follow up, queue (change, reorder, drop, send now), answer, stop, rename, pin, unread, settle, for
  later, delete, fork, run again, hand on, compact, start fresh, helpers, side questions, goals and who checks them.
- **The prompt:** agent, model, thinking, account, mode, project, computer, sandbox, files, `@` (tasks, crew, files, My
  Stuff), `/` commands and saved prompts, send later, from an issue, several agents on one job, dictation.
- **Answers:** every block, videos played in their place, small apps, steps down to a command's output, search in a task, comments on any words.
- **Beside a task:** Review (changes, pull requests, checks, comments, findings, edit, stage, commit, ship, merge),
  Changes one above the other or side by side, with or without changes in spaces, and pictures before beside now;
  Preview (pointing, sizes, phones, its own window), Shell, Notes, Watch, side discussions, your own apps.
- **The editor:** completion, problems, go to where it's declared, uses, rename, what a name is, and find or replace across
  files. Tried with a stand-in language server, not yet with a real one.
- **Crew:** list, map, record, a member's own page, files, notebook, face, triggers, share, adopt.
- **Scheduled:** triggers (each kind), saved prompts, workflows with a page for how a run went, factories. A task's prompt can be kept as a recipe.
- **My Stuff**, its apps, sharing and publishing; Settings, all of them; accounts, connectors, computers, wisp Grid.
- A trigger's or recipe's mark on the tasks it started, your place in a task after a restart, text size, spelling, and the
  switch that turns usage statistics off (Settings → Privacy).
- Search, keys, notifications, light and dark, 420 px to full screen, a wisp on another address.

## Different on purpose

- *Settle* takes the place of Done and Archive. The archive is still there for tasks that are in it.
- One sidebar with projects; the state is the mark on each task, and Home sorts by what needs you.
- The crew's map arranges itself; it isn't dragged into place.
- No Ledger mode: there is one view of a task, and Settings has how much of the steps it shows.
- A task waiting for its agent's limit to pass stands under Waiting, not under what needs you.
- What an agent forgot when its conversation was shortened is said under that answer, and whole in Notes.
- On Linux the Preview and My Stuff's apps open in the browser: a web view there needs GTK in the window's process.

## Every feature, counted

`docs/v1-features.md` was read row by row against this app's code on 2026-12-22 (332 rows; read, not each one pressed).
77 are the server's, another client's, or replaced on purpose. Of the 255 that belong here, 227 were here; 21 of the
other 28 were then added, each with a test or a picture. What's left is below, first.

## Not here

| What | Why |
|---|---|
| Installers and `curl install --app` (F-desk-2, F-desk-3) | They come with a release; `bundle.sh` makes the app for the computer it's built on |
| A preview or a small app live inside an answer (F-page-6, F-page-31) | One press opens it beside the task: a web page per answer would cost the feed its speed |
| The crew's rail of faces and its filter (F-crew-4), a card on a face (F-crew-5) | The design has one Crew line with the faces at work; pointing at one says what it does |
| The handwritten logo in the window (F-look-4) | The design has none; it's the app's icon |
| A plugin's own screens beyond its settings page (`plugins/*/ui`) | It's TypeScript for the browser; ADR-0226 leaves it open. A plugin's settings sit under it, drawn with the app's own controls, and a theme you trusted colours the app |
| Swipes, camera, share sheet, notifications on a phone | With the phone apps |

## Not tried

Real microphone and speech engine, a real phone or simulator, signing in to a real account, a real GitHub merge.
Pages drawn by a web view (Preview, My Stuff's apps, small apps) were tried in a real window at first; since then only what
stands around them was seen, as pictures taken without a window can't show them. Opening an editor or a terminal, and the
system's own dialog to choose a folder, put windows on the screen and were left out.

## Every command

The browser UI names 352 of wisp's commands. This app sends 325 of them by the same name. The other 27:

- ten are labels or an agent's own tools, and two (`later.park`, `runtime.setAgent`) are written there but never sent;
- twelve are done here another way: `runtime.held` for `runtime.release`, `history.save` for `history.track`,
  `grid-client.accountRemove` for `grid-client.signout`, `grid-client.fetch` for `share.peek`, the shell for
  `runtime.exec`, the system's own *Show in its folder* for `runtime.reveal`, the synced rows for `threads.health`,
  `threads.notes`, `accounts.list`, `worktrees.status` and `terminal.shell.info`, and `runtime.setExt` switched a task
  to a layout this app doesn't have;
- three are left out on purpose: placing people by hand on the crew's chart (`crew.layout`, `crew.set_layout`; the chart
  arranges itself by who hands work to whom), and signing up for the phone apps' early access.

## Read aloud

`tests/aloud.rs` draws every page, light and dark, at a desktop's and a phone's size, and runs Rune's WCAG 2.2 AA audit
over it (names, roles, sizes, contrast). It has to find nothing.

## Pressed through, end to end

2026-12-22, on a scratch wisp with fake agents: each of these done with the app's own controls, then looked up on the
server.

- Recipes: make one with a blank, run it, change it, run it on a schedule, run now, off and on, would it have started,
  delete; a task's prompt kept as one. Triggers: all ten kinds made and deleted.
- Workflows: run with inputs, the steps as they go, how it went, stop, run again, change with an agent, keep a run or a
  starter, delete. Factories: start one, approve the spec, on to the review, stop.
- Tasks: start, one held before it starts, follow up, queue, rename, pin, fork, compact, notes, goal set and dropped,
  for later, run again, side question, settle, bring back, delete.
- Crew, My Stuff, connectors, secrets, memory, search, and all 66 switches in Settings (four ask for their token first).
