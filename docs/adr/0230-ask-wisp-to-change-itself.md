# ADR-0230: ask wisp to change itself

- Status: accepted (owner, 2026-12-23: "user should be able to customize wisp app to whatever he wants", "it should prompt
  bases, user request the change, similar to what we have before", then "build it" on the mock)
- Date: 2026-12-24
- Source: [ADR-0046](0046-plugins-installed-at-runtime.md) (plugins of yours), [ADR-0048](0048-untrusted-plugin-tier.md) (what an
  untrusted one may do), v1's spells

## Context

v1 had spells: you said what wisp should do, an agent wrote it, and you switched it on. v2 kept the plugins and lost the
way in. An agent could write one, but it came in switched off, in Settings, described by its agent; a theme needed the same
trust as a program that reads your files; and three of the four places a plugin may draw in were never drawn.

## Decision

1. **You ask in your own words.** `/wisp …` in the prompt box, *Change wisp* in Search, or the box in Settings, Plugins. Each
   starts a normal task with your words as its whole prompt, marked `ext["wisp.plugins"].kind = "cast"`. How to do it is told
   to the agent by the server (a `runtime.prompt` part), so every client, and every later one, only sets the mark.
2. **It hands back a card.** The agent ends with `{"type":"change","plugin":"user.x"}` and nothing else about it. What the
   card says is read from the plugin's own folder by `plugins.offer` and put in wisp's words: never the agent's.
3. **Try it, then keep it.** *Try it* is this window only: its look is worn and its pages open, and what they ask for goes
   through `plugins.try`, which runs only commands that read, that its manifest asks for, and that `wisp_plugin_data` samples
   too. *Keep it* is `plugins.setEnabled` with the offer's `mark`: refused if the folder changed since the card was
   read. A plugin is read once, whole: what's shown, checked and kept is the same reading. Its manifest and modules are
   copied to `plugins/.kept/<name>` and run from there, after a restart too, so what the agent writes next runs only once you
   keep it. Settings lists the one that was kept or, with nothing kept, the one wisp loaded, with a `mark` its switch
   and *Trust it* hand back: refused if it's another by then. One switched on by a formula, or on since before this, is
   kept too, so no start gives a plugin more than it had. `mark: "folder"` (what `wisp plugin enable` sends) runs the folder itself, for someone writing their own.
   A program of its own runs from its folder, which holds what the program writes: its card says what's written there later
   runs too. What it may ask of wisp is still what was kept. Before it's on, any file in there that changed refuses *Keep it*;
   while it's on, its code does.
   Trust (ADR-0048) moves out of the plugin's folder to the same place, since an agent could write it there. It's trust of what
   was kept: a new version ends it, from the app or a terminal. What was trusted before is brought over once.
   A plugin's folder has its name (`user.x` in `x`): one named otherwise isn't loaded, since it could say it's one you trusted.
   Installing over a plugin leaves the new one off, after a restart too.
4. **A look is values, so it needs no trust.** `contributes.look` sets colours for light and dark, the letters, row height,
   corners, and which places the sidebar shows and in what order. The kernel checks it (`look.rs`): colours are `#rrggbb`, words
   must reach 4.5:1 on every surface, quiet words 3:1 or more, and only places Search still finds can be hidden. `partStyles` stays behind trust.
5. **The other places are drawn.** `shell.side` is a page with a row in the sidebar, `shell.toolbar` a button on a task that
   opens a card. A button is told which task it's on (`wisp.on('task', …)`), and a plugin may open a task or an
   `https` page (`wisp.open`), once, within five seconds of a press in its own UI (typing isn't one). An address can carry what it read, so
   you see it, odd letters written out, and say yes before it opens; a key is never the yes, nor a press that was already on its way. An answer
   block is a template (`contributes.blocks[].view`, a kit descriptor with the block's fields in braces) filled on the server
   when the answer is read: no code runs, it can't be pressed, and it still shows once the plugin is off. A block never takes the name of one of wisp's own.

## Edge cases

- Two looks on at once: each was checked alone, so their colours never mix. Those of the one you turned on last stand for the side they set.
- A plugin may switch parts of wisp off (`disable`); its card says which, and it can't be what tasks, settings, plugins, secrets and updates run on.
- More buttons than a task's header has room for: the others are in the task's menu.
- It breaks while you try it: the card says what's wrong, with *Undo* and *Ask for a fix*.
- A plugin changed on disk while it's on: its card says the kept one is still on; keeping loads the new one. A newer one that's
  broken can be fixed, and the kept one turned off, from the same card.
- Its folder half written, or another plugin's by now (`user.a-b` and `user.a.b` share one): the kept copy runs all the same.
  A program can't: with its folder gone or another's, it's listed as unable to run, so it can be taken out.
- A program that uses files outside its folder: its card names them. A pipe or a device in a folder is never read.
- A look that can't be read: the check refuses it with the pair of colours and their contrast, so the agent fixes it.
- Turned off while its page is open: the page says so. A folder that's gone: the card says so.
- Android has no web view to run a plugin's module in: looks and answer blocks work, a page says where it can be seen.

## Consequences

- Reaches: the desktop app, the browser and iPhone in full; Android as above; agents through the plugin tools they had; the
  CLI and the terminal app through `wisp plugins`. A browser without WebGPU gets the old page, where a change is switched on in
  Settings.
- New commands: `plugins.offer` (read) and `plugins.try` (yours only; agents can't call it).
- `apps/native`'s text styles and corners are read when drawn, not constants, since a look may change them.
