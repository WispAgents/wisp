# ADR-0279: dictation hears a phrase over its pauses

- Status: accepted. Changes ADR-0220 §2 (a 0.45 s pause no longer makes a segment's words final).
- Date: 2026-12-27
- Source: owner, 2026-12-27, from the ideas in T3 Code's PR 66767: "context across pauses".

## Context

ADR-0220 decoded the audio between two pauses of 0.45 s alone and kept its words. People pause that long in the middle
of a sentence. The words after the pause were heard without those before it, and every pause became a full stop:
"Send the report to Alice, sorry, to Bob" came out as "Send the report to ellis. Sorry, tobob".

T3 Code decodes six seconds of settled audio again as context and joins the two readings by each word's time. Moonshine
gives us no word times, so a reading can't be joined in the middle; audio can only be parted where nobody speaks.

## Decision

1. A phrase goes on over its pauses, and is decoded whole each time, until it is 6 s long (`PHRASE`).
2. A longer one is parted at its **widest** pause: the words before it are decoded once more and kept, the rest goes on.
3. 1.5 s of quiet (`OVER`) ends a phrase however short, so silence never piles up in front of the model.
4. The VAD still closes a segment at 0.45 s, and no segment is longer than 15 s: that bounds a decode.

It is the same on calls, whose turns go through the same code.

## Measured

`spikes/voice-bench/words.py`, synthesized voices (four), real-time pace, four sessions at a time:

| Phrase | Words wrong, sentences with pauses | Full stops too many | Words wrong, plain |
| --- | --- | --- | --- |
| ends at a pause (before) | 3.6% | 28 | 2.3% |
| 4 s | 3.6% | 27 | 1.9% |
| **6 s** | **1.4%** | **18** | 1.9% |
| 8 s | 1.4% | 20 | 1.9% |

The plain clips differ by one word between runs.

`drive.py`, one clip at a time, mean of 3 runs, each final word on screen for good:

| Clip | Before | 6 s |
| --- | --- | --- |
| no pause | 2060 ms | 2062 ms |
| four pauses | 4736 ms | 4665 ms |
| a name corrected after a pause | 1903 ms | 2220 ms |

First words (about 250 to 350 ms) and stop to final (0 ms) didn't change.

## Consequences

- Words on screen before a short pause can still change after it, up to 6 s back. That is the point: a later word
  corrects an earlier one.
- The open phrase is longer, so each decode is slower and there are fewer updates while speaking after a pause (every
  300 ms, from 230 ms, in the clip with four pauses).
- A pause can still end in a full stop: Moonshine hears some pauses as one.
