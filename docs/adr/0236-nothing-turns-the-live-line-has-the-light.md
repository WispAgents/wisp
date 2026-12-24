# ADR-0236: nothing turns, and the live line has the light

- Status: accepted (owner, 2026-12-24: "too many spinners everywhere, i dont like them", then, from four mocks on the native
  app, "build 1 light on words")
- Date: 2026-12-24
- Supersedes: [ADR-0140](0140-every-loader-is-the-liquid.md) (every loader is the Liquid)
- Touches: [ADR-0226](0226-a-native-app-in-rune.md) (the native app's marks), [ADR-0233](0233-the-tui-is-the-app-in-a-terminal.md)
  (the TUI's)

## Context

One mark for "busy" was the right idea with the wrong result: it was drawn everywhere. The native app called one turning ring
from 48 places, so a few tasks at work put a ring on each of their rows, on the running step, on the line under it and in the
prompt box at once. The web page did the same with the Liquid, and the TUI with a braille spinner. Another shape would have
moved as much.

## Decision

1. **One thing moves in a view: the light on the live line.** The line that says what the agent does now is in the muted ink,
   and a light in ink passes over its words every 2.2 s. Native: `ui::shine`. TUI: `draw::shine`. Web: `kit-shine` on the
   working line's title, which the chat already had.
2. **At work is a still mark: a circle half full, blue.** It stands where another state has its sign (a task's row, a step, a
   helper, a check, a file on its way). It isn't a full dot, which asks you something, nor a hollow one, which waits by
   itself. Native: `ui::at_work`. TUI: `◐`, `~` on a dumb terminal. Web: `AtWork`.
3. **Words beside it are enough.** "Opening the link" or "Setting up" has no mark. Where a mark stood alone, there are words
   now ("Deleting", "Loading", "Finishing").
4. **A pressed button on the web keeps its words or its icon**, dimmed, at the same width. Its `Spinner` still names what goes
   on, and says "Still waiting" after 15 s, for a pointer and a screen reader.
5. **The web's pulsing dots stop too** (list rows, pills, the run board).
6. **What stays:** skeletons (a page's shape before it's there), pull to refresh (the platform's own), and the sandbox's box
   (its own design, the owner's pick).
7. **Reduced motion:** nothing moves. Rune holds a slide at its middle, where the words are in ink.

## Consequences

- An app with tasks at work beside the one you read asks for no frames for them. `apps/native/tests/still.rs` checks it on a
  desktop window with a running task beside, which the ring made impossible.
- The TUI draws for the light only while the task you have open runs, ten times a second as before, and not at all for others.
- `packages/ui/test/at-work.test.tsx` fails a kit style that turns or pulses. In the native app `ring` is gone.
- `qa/parity.mjs` shows the differences from `design/v1-reference/`; they are intended.

## Edge cases

| Case | What happens |
|---|---|
| The live line is longer than its room | Both copies are cut at the same letter: they're the same line in the same box |
| Its words change while the light passes | The light goes on from where it is |
| A dumb terminal (no Unicode) | `~`, and the light in the terminal's own colours |
| The task waits on you | The live line goes; the row's full amber dot says it |
