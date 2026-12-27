# ADR-0287: an init.js of your own, commands in the prompt box, and data a plugin keeps

- Status: accepted (owner, 2026-12-27: "all of it and more, i should be able to do whatever i want to wisp with plugins"; wisp
  should be "the vim of ADE")
- Date: 2026-12-27
- Touches: [ADR-0283](0283-plugins-have-actions-and-hear-of-tasks.md) (`shell.run`, its actions),
  [ADR-0286](0286-plugins-draw-beside-under-and-in-an-answer.md) (what it draws),
  [ADR-0237](0237-a-plugin-may-have-a-button-in-the-prompt-box-and-its-fields.md) (nothing is sent for you)

## Context

A plugin could start things and draw, but forgot everything when the app closed, had no `/command`, and needed a folder with a
manifest for one line of code. Vim and Neovim users change their editor in one file they own; no other agent app has that.

## Decision

1. **`wisp.keep(name, value)` and `wisp.kept(name)`** (commands `plugins.keep`, `plugins.kept`, permission `plugins:kept`): JSON of the
   plugin's own in the wisp's store (`plugins_kept`), so every device has it. Whose it is comes from the caller, never from the
   arguments: no plugin, agent or person reads another's through them. 100 KB under a name, 200 names. Uninstalling clears it;
   installing a newer one doesn't. While a plugin is tried it has kept nothing, and can't.
2. **An action may have a `slash`**: `/standup` in the prompt box, in the list with its plugin's name. The words after it come as `text`.
   wisp's own commands come first, then plugins', then your recipes. A message with a file is sent as it is.
3. **`"adds": true`** on a `shell.run` entry lets its code add actions as it runs, `wisp.action({ id, title, key, slash, task, words }, fn)`:
   30 at most, held to the rules a manifest's are, gone when it's off. The card says so, as nobody can read them in advance.
4. **`<home>/init.js` is a plugin made from one file**, `user.init`. `wisp plugin init`, *Load your init.js* in Search, or `plugins.init`
   writes a starter when there's none, then its manifest: `adds`, everything it can hear and show, and the code blocks and steps
   its `wisp.draw` calls name. It reads your tasks and keeps its data; anything more is a line of its own,
   `// may: runtime:create`. It runs in the same fence as any plugin: no files, no network.
5. **It's loaded when you say so**, not when the file changes: half a file saved doesn't take your keys away. What was loaded last is
   what runs after a restart. One whose manifest is refused leaves the one that runs.

## Where it reaches

The app on macOS, Windows, Linux, iPhone and in a browser, as `shell.run` does; Android's app runs no plugin code yet. `wisp plugin init`
from any terminal. Agents: `wisp_plugin_schema` explains all of it, so *Change wisp* can write it.

## Alternatives

- **Run init.js outside the fence**, with files and the network, as Neovim does: it would be the one way into the app for whatever writes
  to that file. A program of its own (`exec`) is there for that, and asks.
- **Data in the window's own file**: lost on the other devices.
- **Keys of init.js before wisp's own**: Settings, Keys already frees any key, and shows who has it.
