# What the older app does, and where the native one does it

The native app (`apps/native`, ADR-0226 and ADR-0229) replaces the web page inside the desktop window, on the phone and in
the browser. This is the check that nothing was lost on the way (2026-12-24).

The older app is gone since (ADR-0253); this stays as the record of what it did.

**How it was checked.** Every command, topic and setting the older UI names (474 of them, in `packages/shell`,
`packages/client` and `plugins/*/ui`) was looked for in `apps/native` and `crates/wisp-view`. About 40 weren't there by
that name. Each was read in the code: most are the same thing under another name (a held turn is `runtime.held`, not
`runtime.release`) or only the name of a part of the page. What was really missing was then built. The list below is by what
you do, not by name.

| What you do | Where it is in the native app |
| --- | --- |
| Start a task: agent, model, effort, mode, project, worktree, more folders, another computer | New task: under and over the box |
| Goal, helpers, several agents at once, two ways, a time, an issue, a recipe, a formula file | The + menu |
| Files, pictures, the camera, dictation, `@` names, `/` commands | The box, the + menu, dropping on the window |
| Compare what several agents or two ways made, and keep one | The page that puts them side by side |
| Follow up now or queued, change, reorder, merge or drop what's queued | The box and the list over it |
| Answer questions, allow or refuse, a held turn (start, skip, without its plugins) | In the conversation |
| Read an answer: every block, its steps quiet or detailed, a report at the end (for all or for one task) | The conversation, the task's menu, Settings › Answers |
| Changes, comments on lines, a file, find and replace, terminal, preview and its notes | The panel beside a task |
| Notes, how worn a conversation is, a fresh one, what a shortened one kept | Notes, in the panel |
| Context, cost, CPU, memory and disk of a task | Resources, in the panel |
| Commit, pull request, checks, merge, conflicts, runs, wisp fixing CI | The header, the line over the box, Settings › Pull requests |
| Settle, for later, pin, rename, fork, run again, compact, archive, delete, own window | The task's menu |
| Search tasks (title, project, `#topic`, agent, what was said), pages, settings, files | Search |
| Crew: members, what they know (or drop their `.md` files), what wakes them, who hands to whom, record, share | Crew |
| Schedules, triggers, recipes, workflows, factories, what's coming up | Automations |
| My Stuff: apps, files, films, publish, share | My Stuff |
| Agents, accounts, keys, limits, connectors, secrets, plugins, memory, setup file, sandboxes, worktrees, messages | Settings |
| Computers: add, pair, carry a task there and back, wisp Cloud, SSH from a phone | Settings › Computers and wisp Grid |

## Done another way, on purpose

| In the older app | In the native one |
| --- | --- |
| The crew map is arranged by hand | It arranges itself from who hands work to whom, so it's right after every change |
| "Wait" on a held turn | Leaving it is waiting; the button did nothing else |
| Reload the page | Nothing to reload: it's a program |
| Ask for early access to the phone app | Goes once the apps are in the stores |
| Show a file of another computer in its folder | Only this computer's files: a folder can't open on a screen you aren't at |

## Not on every device

A plugin's own page isn't on Android. Voice, the camera and notifications use what the device has. A browser without WebGPU gets a
short page that says what it needs (ADR-0253).
