# ADR-0282: dictation shows what may still change, and can be cancelled

- Status: accepted
- Date: 2026-12-27
- Source: owner, 2026-12-27, from the ideas in T3 Code's PR 66767; look B of `design/mockups/dictation-live/` picked the same day.

## Context

The words come live and the last ones are often rewritten (ADR-0220, ADR-0279), but nothing told them from those that stay.
There was no way out either: Esc and the ✕ stopped the microphone and left what was said in the box.

## Decision

1. **The engine says how many words are settled**, counted from the first: those of phrases that are over, and of the open one
   what two readings in a row agree on but for its last two words. After a pause all are. A settled word stays settled until it
   becomes another word. Each `partial` line has it as `settled`, and is sent again when only that changed (not on a call).
2. **`GET /api/voice/:id` passes it on**: `partial` is `{text, settled}`, counted over the tidied words (ADR-0280). A word that is
   still becoming a file's name ("sync dot" of "sync dot rs") isn't settled. The field is optional: an app that reads a wisp
   without it takes every word as settled, and an older app ignores it.
3. **The app mutes the rest**, by colour alone, so no line moves when a word settles.
4. **While you dictate the box's bar is Cancel, the wave and Done**, on every size: with less room Cancel's word goes first, then
   the time, then Done's word. The box keeps its size.
5. **Cancel (also Esc, and Back on a phone) takes out what was dictated and only that**: what you typed before, after or inside
   it stays, and a selection you said over comes back. A line over the box says so for six seconds with *Undo*; ⌘Z in the box does
   the same until you write there.
6. **⌥W's box** has the same bar without Done, as letting the key go is that. Esc there cancels, starts nothing, and keeps the box
   open; pressed again it closes it.

## Consequences

- Esc no longer keeps the words. Done, Enter and Send do.
- Measured with `spikes/voice-bench/words.py` (synthesized voices): of 119 words rewritten on screen 18 had been called settled,
  and about five are muted at a time. The words heard are the same as before.
