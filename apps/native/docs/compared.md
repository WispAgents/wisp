# The native desktop app, compared with the current one

Read against `docs/v1-features.md` and the browser UI's own commands, 2026-12-22. Each line was tried in the running app
on a scratch wisp with fake agents, unless *Not tried* below says otherwise.

## Works in both

- **Tasks:** start, follow up, queue (change, reorder, drop, send now), answer, stop, rename, pin, unread, settle, for
  later, delete, fork, run again, hand on, compact, start fresh, helpers, side questions, goals and who checks them.
- **The prompt:** agent, model, thinking, account, mode, project, computer, sandbox, files, `@` (tasks, crew, files, My
  Stuff), `/` commands and saved prompts, send later, from an issue, several agents on one job, dictation.
- **Answers:** every block, small apps, steps down to a command's output, search in a task, comments on any words.
- **Beside a task:** Review (changes, pull requests, checks, comments, findings, edit, stage, commit, ship, merge),
  Preview (pointing, sizes, phones, its own window), Shell, Notes, Watch, side discussions, your own apps.
- **Crew:** list, map, record, a member's own page, files, notebook, face, triggers, share, adopt.
- **Scheduled:** triggers (each kind), saved prompts, workflows with a page for how a run went, factories.
- **My Stuff**, its apps, sharing and publishing; Settings, all of them; accounts, connectors, computers, wisp Grid.
- Search, keys, notifications, light and dark, 420 px to full screen, a wisp on another address.

## Different on purpose

- *Settle* takes the place of Done and Archive. The archive is still there for tasks that are in it.
- One sidebar with projects; the state is the mark on each task, and Home sorts by what needs you.
- The crew's map arranges itself; it isn't dragged into place.
- No Ledger mode: there is one view of a task, and Settings has how much of the steps it shows.
- A task waiting for its agent's limit to pass stands under Waiting, not under what needs you.
- What an agent forgot when its conversation was shortened is said under that answer, and whole in Notes.
- On Linux the Preview and My Stuff's apps open in the browser: a web view there needs GTK in the window's process.

## Not here

| What | Why |
|---|---|
| A plugin's own UI (`plugins/*/ui`) | It's TypeScript for the browser; ADR-0226 leaves it open |
| The switch that turns usage statistics off (F-upd-4) | Missed: to build |
| The mark on a task a trigger or recipe started (F-task-13) | Missed: to build |
| Your place in a task after a restart (F-task-17) | Kept in memory only: to build |
| Text size (the browser's own zoom), spelling on a right click | Missed: to build |
| Looking back now, by hand; deleting a grid account | Not found by a reviewer: to check, then build |
| Swipes, camera, share sheet, notifications on a phone | With the phone apps |

## Not tried

Real microphone and speech engine, a real phone or simulator, signing in to a real account, a real GitHub merge.
Pages drawn by a web view (Preview, My Stuff's apps, small apps) were tried in a real window at first; since then only what
stands around them was seen, as pictures taken without a window can't show them. Opening an editor or a terminal, and the
system's own dialog to choose a folder, put windows on the screen and were left out.
