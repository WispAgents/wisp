# ADR-0283: a plugin has actions, on keys and in Search, and hears of your tasks

- Status: accepted (owner, 2026-12-27: "plugins or extensions can do a lot more stuff and can customize wisp more … we
  should be the vim of ADE")
- Date: 2026-12-27
- Source: [ADR-0048](0048-untrusted-plugin-tier.md) (what an untrusted plugin may do),
  [ADR-0230](0230-ask-wisp-to-change-itself.md), [ADR-0234](0234-plugins-draw-anything.md),
  [ADR-0237](0237-the-prompt-box-is-yours-and-never-sends.md) (nothing sends), [ADR-0218](0218-your-own-keyboard-shortcuts.md)

## Context

A plugin could draw: a page, a section, a card, a button, a scene. It couldn't be *used* without the mouse, nor do anything
unless something of it was on the screen. What makes an editor someone's own is the other half: a command you name, a key
you give it, and code that runs when something happens.

Read in their own docs on 2026-12-27:

| | Commands in the palette | Keys | Told of events | Its code runs |
| --- | --- | --- | --- | --- |
| Paseo (`addAction`, `addKeybinding`, hooks) | yes | yes | yes | trusted, in the app and the daemon |
| Orca (`commands`, `keybindings`, `events`) | yes | yes | yes | `data`, `declarative`, `sandboxed-ui` or `trusted-worker` |
| opencode desktop (`AddCommand` with a keybind) | yes | yes | yes | a window half and a process half |
| Pi (`registerCommand`, `registerShortcut`, `on`) | slash commands | yes | yes | in Pi's process, with your permissions |
| cmux (`cmux.json` commands) | yes | yes | no | shell lines |
| wisp, before this | no | no | a program of its own only | sandboxed, no network |

## Decision

1. **A seventh place, `shell.run`: code that shows nothing.** One entry a plugin, a component module, in the same Worker in
   the same closed frame as a pane, with `actions`, `hears` or both. It needs no trust.
2. **Actions**: `{ id, title, key?, task?, words? }`, 20 at most. Each is a line in Search under the plugin's name; one with
   `task: true` is about a task, in every task's menu and in Search only with a task open. Starting one runs
   `wisp.on('action.<id>', ({ task }) => …)`. The manifest names them, so they're there before any code runs, and the card
   you say yes to lists them with their keys.
3. **Keys are yours.** An action asks for one letter or sign. It has it only while nothing of the app's, and no plugin
   before it, does. Settings, Keys lists every action under *From your plugins*: the key you give one there wins over
   anything, as for the app's own. It waits 0.4 s for a second letter first, since what a plugin does can't be taken back
   and a letter is also how a message begins.
4. **What it hears**: `task.started`, `task.asks`, `task.done`, `task.failed`, by the same reading of a task's change as
   notifications use, with `{ id, title, project, branch, folder }`. It takes `runtime:list`; without it wisp doesn't tell
   the app the plugin listens. Helpers, side discussions and archived tasks say nothing, except when they ask.
5. **What it can do**: `say` (a line under its own name), and, within 5 seconds of an action being started or of an answer
   to `ask`: `ask` (a form of the app's, that says whose it is), `write` (words in the prompt box), `copy`, `go` (ten places
   and panels). With `wisp.call` it has every command its permissions name, as before.
6. **It still never sends**, stops, settles or merges by a press of its own: `go` has none of those. A plugin that does it
   asks for the command's permission, and its card says "Can change your tasks".
7. **Code runs when it's needed**: on its first action, or from the start when it hears. Off, changed or no longer tried, it
   stops at once.

## Edge cases

- Its form can't ask for a secret, its fields' names never stand for the app's own, and one is open at a time. Closed, the
  answer is `null`.
- Two plugins ask for one key: the first by id has it, the other shows *None* in Settings.
- Started before its code is there: the press waits for it (50 at most).
- It breaks: a line says so with its name, and the app goes on.
- What it says loses line breaks and letters that hide or turn text, and is 200 letters at most.
- Tried before it's kept: its actions work, and its calls only read, as a tried page's do.

## Consequences

- Reaches the desktop app, the browser and iPhone. Android has no web view to run a module in, so it lists no actions; the
  TUI and the CLI run a plugin's commands (`wisp user …`), not its modules.
- Each plugin that hears keeps one hidden web view for as long as the app is open. One page for all of them is a later step.
- `plugins.ui` gains `actions` and `hears` (additive); an older app ignores the place.

## Not done

Places that change what the app looks like (a tab beside a task, a line at the foot, a mark on a task's row, something
under an answer), a file of your own like `init.lua`, data a plugin keeps, and saying no to one step of an agent. The first
wait for a mock to be picked.
