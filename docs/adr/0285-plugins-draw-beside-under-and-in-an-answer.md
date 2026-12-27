# ADR-0285: a plugin has a tab beside a task, words on its row, under its answer and under the prompt box, and draws code blocks

- Status: accepted (owner, 2026-12-27, of the mock in `design/mockups/plugin-places`: "all of it and more, i should be able
  to do whatever i want to wisp with plugins")
- Date: 2026-12-27
- Source: [ADR-0283](0283-plugins-have-actions-and-hear-of-tasks.md) (code that runs by itself),
  [ADR-0048](0048-untrusted-plugin-tier.md) (described, not run, in the app), [ADR-0234](0234-plugins-draw-anything.md)

## Context

ADR-0283 gave a plugin commands, keys and events, and left out every place that changes what the app looks like. Rivals
have some: opencode's desktop has panels, composer pills and code blocks, Orca a status bar, Paseo panels, Pi widgets and a
footer. A web view for each row, answer or code block would cost far more than what it shows.

## Decision

1. **One page of code, many places.** The one `shell.run` entry a plugin has says what it `shows` (`mark`, `under`, `foot`),
   which code blocks it `draws` (by language) and which `steps` (`read`, `edit`, `run`, `search`, `web`, `tool`). All of it
   comes out of the one Worker that already runs, as words and kit descriptors. No place has a web view of its own.
2. **Words**: `wisp.mark(task, { text, tone })` on a task's row (16 letters, two plugins at most), `wisp.under(task, bits)`
   under its last answer, `wisp.foot(bits)` under the prompt box. A bit is `{ text, tone, action }`, 40 letters, six in a
   line; pressed, it starts one of the entry's own actions.
3. **Drawing**: `wisp.draw('explain', ({ text, lang, task }) => tree)` and `wisp.draw('step.run', ({ text, out, task }) => tree)`.
   The app asks once for what's in sight and keeps the answer. Until it comes, and when it's `null`, the app draws it as
   before. `wisp.redraw()` asks again.
4. **Drawing takes `runtime:turns`**: the code is given what an agent wrote or printed. Without it wisp doesn't tell the app
   that the plugin draws.
5. **A tab beside a task** is a new place, `shell.beside`, a component or an HTML page, told which task as a toolbar button's
   card is. It runs only while it's in sight and starts again for another task.

## Edge cases

- An answer that's still being written stays as the app draws it: a block is drawn once the turn has ended.
- A fence nobody closed, and one inside another, are words.
- A step whose output may hold values of a `.env` is never given to a plugin.
- A block of more than 100,000 letters isn't given either.
- A line with no room for all its bits shows the first ones; nothing wraps.
- Off or changed, everything a plugin put there goes at once; its open tab becomes Review.
- What it writes loses line breaks and letters that hide or turn text, as `say` does.

## Consequences

- Reaches the desktop app, the browser and iPhone. Android, the TUI and the CLI can't run a module (ADR-0283).
- `plugins.ui` gains `shows`, `draws` and `steps` (additive). An older app ignores them.
